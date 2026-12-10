//! Report environments include unopened workspace files. Discovery never runs
//! providers; live execution resolves each selected file once per run.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::collection::Collection;
use crate::environment::{Environment, looks_like_env, parse_vars, parse_vars_pending};
use crate::i18n::{Strings, fill};

type Values = HashMap<String, String>;

#[derive(Clone, Default)]
pub struct Environments {
    loaded: HashMap<String, Values>,
    files: HashMap<String, Vec<PathBuf>>,
    unresolved: HashMap<String, Vec<String>>,
    cache: Arc<Mutex<HashMap<String, Result<Values, String>>>>,
    /// Only the interactive front-ends use a named base. The CLI's explicit
    /// `-e` selection must retain precedence over the report header.
    pub base_name: Option<String>,
}

impl From<HashMap<String, Values>> for Environments {
    fn from(loaded: HashMap<String, Values>) -> Self {
        Self {
            loaded,
            ..Self::default()
        }
    }
}

impl FromIterator<(String, Values)> for Environments {
    fn from_iter<T: IntoIterator<Item = (String, Values)>>(iter: T) -> Self {
        HashMap::from_iter(iter).into()
    }
}

impl Environments {
    pub fn discover(collections: &[Collection], loaded: &[Environment]) -> Self {
        let mut scope: Self = loaded
            .iter()
            .map(|env| (env.name.clone(), super::context::flatten_env(env)))
            .collect();
        for env in loaded {
            let keys: Vec<_> = env
                .vars
                .iter()
                .filter(|v| !v.resolved || v.loading)
                .map(|v| v.key.clone())
                .collect();
            if !keys.is_empty() {
                scope.unresolved.insert(env.name.clone(), keys);
            }
        }
        for col in collections {
            for path in col.workspace_env_files() {
                // A renamed/edited loaded copy remains authoritative; don't
                // expose its older disk contents under the original name.
                if loaded
                    .iter()
                    .any(|env| crate::environment::is_same_source(env, Some(&path), None))
                {
                    continue;
                }
                let name = crate::env_panel::file_display_name(&path);
                if scope.loaded.contains_key(&name) {
                    continue;
                }
                let paths = scope.files.entry(name).or_default();
                if !paths.iter().any(|p| super::context::paths_equal(p, &path)) {
                    paths.push(path);
                }
            }
        }
        scope
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = self
            .loaded
            .keys()
            .chain(self.files.keys())
            .cloned()
            .collect();
        names.sort();
        names.dedup();
        names
    }

    pub fn contains(&self, name: &str) -> bool {
        self.loaded.contains_key(name) || self.files.contains_key(name)
    }

    pub fn resolve(&self, name: &str, offline: bool, s: &Strings) -> Result<Values, String> {
        self.resolve_with(name, offline, s, |name, text| parse_vars(name.into(), text))
    }

    fn resolve_with(
        &self,
        name: &str,
        offline: bool,
        s: &Strings,
        parse: impl FnOnce(&str, &str) -> Environment,
    ) -> Result<Values, String> {
        if let Some(values) = self.loaded.get(name) {
            if !offline && let Some(keys) = self.unresolved.get(name) {
                return Err(fill(
                    s.report_environment_unresolved,
                    &[name, &keys.join(", ")],
                ));
            }
            return Ok(values.clone());
        }
        let Some(paths) = self.files.get(name) else {
            return Err(fill(s.report_environment_missing, &[name]));
        };
        if paths.len() != 1 {
            let paths = paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>();
            return Err(fill(
                s.report_environment_ambiguous,
                &[name, &paths.join(", ")],
            ));
        }
        // Parallel ENVS iterations can select the same file. Hold the lock
        // through resolution so they share one provider call (including failure).
        let mut cache = self.cache.lock().unwrap();
        if !offline && let Some(result) = cache.get(name) {
            return result.clone();
        }
        let result = (|| {
            let path = &paths[0];
            let text = std::fs::read_to_string(path).map_err(|error| {
                fill(
                    s.report_environment_unreadable,
                    &[name, &path.display().to_string(), &error.to_string()],
                )
            })?;
            if !looks_like_env(&text) {
                return Err(fill(
                    s.report_environment_unreadable,
                    &[name, &path.display().to_string(), s.file_not_environment],
                ));
            }
            let env = if offline {
                parse_vars_pending(name.into(), &text).0
            } else {
                parse(name, &text)
            };
            if !offline {
                let keys: Vec<_> = env
                    .vars
                    .iter()
                    .filter(|v| !v.resolved || v.loading)
                    .map(|v| v.key.as_str())
                    .collect();
                if !keys.is_empty() {
                    return Err(fill(
                        s.report_environment_unresolved,
                        &[name, &keys.join(", ")],
                    ));
                }
            }
            Ok(super::context::flatten_env(&env))
        })();
        if !offline {
            cache.insert(name.into(), result.clone());
        }
        result
    }
}

/// Names for pickers and highlighting, without copying loaded values or
/// reading any unopened environment's contents.
pub fn available_names(collections: &[Collection], loaded: &[Environment]) -> Vec<String> {
    let files: Vec<_> = collections
        .iter()
        .flat_map(Collection::workspace_env_files)
        .collect();
    // Keep existing picker order; discovering files must not reshuffle the
    // environments the user already cycles between.
    let mut names: Vec<_> = loaded.iter().map(|env| env.name.clone()).collect();
    for row in crate::env_panel::rows(loaded, &files, "", crate::env_panel::EnvSource::Workspace) {
        if !names.contains(&row.name) {
            names.push(row.name);
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Workspace(PathBuf);

    impl Workspace {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("paperboy-env-scope-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        }

        fn collection(&self) -> Collection {
            let mut col = Collection::new("workspace".into(), Vec::new());
            col.workspace_root = Some(self.0.clone());
            col
        }
    }

    impl Drop for Workspace {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn discovery_and_previews_never_resolve_providers_and_live_use_is_cached() {
        let ws = Workspace::new();
        ws.write("dev.vars", "TOKEN={{ op://vault/item/field }}\nHOST=dev\n");
        for i in 0..30 {
            ws.write(&format!("unused/{i}.vars"), "SECRET={{ ssm:/unused }}\n");
        }
        let collections = [ws.collection()];
        let scope = Environments::discover(&collections, &[]);
        assert_eq!(scope.names().len(), 31);
        let mut names = available_names(&collections, &[]);
        names.sort();
        assert_eq!(names, scope.names());
        let strings = Strings::english();
        let preview = scope
            .resolve_with("dev", true, strings, |_, _| panic!("provider in preview"))
            .unwrap();
        assert_eq!(preview["HOST"], "dev");
        assert_eq!(preview["TOKEN"], "{{ op://vault/item/field }}");
        let calls = AtomicUsize::new(0);
        std::thread::scope(|threads| {
            for _ in 0..4 {
                threads.spawn(|| {
                    let values = scope
                        .resolve_with("dev", false, strings, |name, _| {
                            calls.fetch_add(1, Ordering::SeqCst);
                            parse_vars_pending(name.into(), "TOKEN=resolved\nHOST=dev").0
                        })
                        .unwrap();
                    assert_eq!(values["TOKEN"], "resolved");
                });
            }
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(scope.cache.lock().unwrap().len(), 1);
    }

    #[test]
    fn loaded_edits_win_and_duplicate_unopened_names_are_explicit() {
        let ws = Workspace::new();
        let path = ws.write("a/dev.vars", "HOST=old\n");
        ws.write("b/dev.vars", "HOST=other\n");
        let collections = [ws.collection()];
        let s = Strings::english();
        let scope = Environments::discover(&collections, &[]);
        let error = scope.resolve("dev", true, s).unwrap_err();
        assert!(error.contains("several files"), "{error}");
        assert!(error.contains("a/dev.vars") && error.contains("b/dev.vars"));

        let mut loaded = parse_vars_pending("dev".into(), "HOST=unsaved\n").0;
        loaded.path = Some(path);
        let scope = Environments::discover(&collections, &[loaded]);
        assert_eq!(scope.resolve("dev", false, s).unwrap()["HOST"], "unsaved");
    }

    #[test]
    fn missing_invalid_and_unresolved_sources_fail_without_secret_values() {
        let ws = Workspace::new();
        let gone = ws.write("gone.vars", "HOST=dev\n");
        ws.write("invalid.vars", "not an environment\n");
        ws.write(
            "secret.vars",
            "TOKEN={{ op://vault/item/field }}\nOTHER=private-literal\n",
        );
        let scope = Environments::discover(&[ws.collection()], &[]);
        std::fs::remove_file(gone).unwrap();
        let s = Strings::english();
        assert!(
            scope
                .resolve("gone", false, s)
                .unwrap_err()
                .contains("gone.vars")
        );
        assert!(
            scope
                .resolve("invalid", false, s)
                .unwrap_err()
                .contains(s.file_not_environment)
        );
        let error = scope
            .resolve_with("secret", false, s, |name, text| {
                parse_vars_pending(name.into(), text).0
            })
            .unwrap_err();
        assert!(error.contains("TOKEN"));
        assert!(!error.contains("private-literal") && !error.contains("op://"));
        assert!(scope.resolve("secret", false, s).is_err());
    }

    #[test]
    fn workspace_environments_are_usable_by_dynamic_loops_and_named_base_without_opening() {
        use crate::report::run::{DryRunner, EntryRunner, RunContext, run_flow};
        struct NoRequests;
        impl EntryRunner for NoRequests {
            fn run(&self, _: &crate::hurl::HurlEntry, _: &Values) -> crate::hurl::RunOutput {
                panic!("this report emits variables, not HTTP requests");
            }
        }
        let ws = Workspace::new();
        ws.write("api.hurl", "# request\nGET https://example.test\n");
        ws.write("dev.vars", "HOST=development\n");
        ws.write("prod.vars", "HOST=production\n");
        ws.write("unused.vars", "TOKEN={{ op://never/read/this }}\n");
        let collections = [ws.collection()];
        let path = ws.0.join("report.trail");
        let flow = crate::report::parse_flow(
            "# collection: api.hurl\n# environment: dev\nPARAM ENV TARGET = \"dev\"\n\
             REPORT \"{{HOST}}\" AS \"base\"\n\
             FOR X IN ENVS \"{{TARGET}}\"\nREPORT \"{{HOST}}\" AS \"host\"\nEND\n",
        )
        .unwrap();
        let s = Strings::english();
        let diagnostics =
            super::super::context::report_diagnostics(&collections, &[], &flow, Some(&path), s);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let inputs =
            super::super::context::report_run_inputs(&collections, &[], &flow, Some(&path))
                .unwrap();
        let ctx = RunContext {
            entries: &inputs.entries,
            helpers: &inputs.helpers,
            base_vars: inputs.base_vars,
            named_envs: inputs.named_envs,
            root: inputs.root,
            runner: &NoRequests,
            strings: s,
            params: HashMap::from([("TARGET".into(), "prod".into())]),
            sink: None,
            shuffle: None,
            cancel: None,
        };
        let preview = run_flow(
            &flow,
            &RunContext {
                runner: &DryRunner,
                ..ctx.clone()
            },
        );
        assert!(preview.errors.is_empty(), "{:?}", preview.errors);
        assert!(ctx.named_envs.cache.lock().unwrap().is_empty());
        let result = run_flow(&flow, &ctx);
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert!(
            result
                .rows
                .iter()
                .any(|r| r.cells.get("base").is_some_and(|v| v == "development"))
        );
        assert!(
            result
                .rows
                .iter()
                .any(|r| r.cells.get("host").is_some_and(|v| v == "production"))
        );
        let cache = ctx.named_envs.cache.lock().unwrap();
        assert!(cache.contains_key("dev") && cache.contains_key("prod"));
        assert!(!cache.contains_key("unused"));
        assert_eq!(collections[0].env_id, None);
    }
}
