//! Internationalisation — language selection and all UI strings.
//!
//! All translations live in the `strings!` table below: one row per string,
//! listing its English / French / Danish text side by side. To add a language,
//! extend the macro and each row with the new column; to add a string, add one
//! row.

#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum Language {
    #[default]
    English,
    French,
    Danish,
}

/// Every visible UI string, with its English / French / Danish text listed
/// side by side. Each row of the `strings!` table expands into a `Strings`
/// field and its value in each language; [`Strings::for_language`] returns the
/// set for one language. Adding a string is one row, so the translations can't
/// drift out of sync.
macro_rules! strings {
    ($($field:ident => $en:expr, $fr:expr, $da:expr;)*) => {
        // A terminal-only build still carries every string: the table is the
        // single place translations live, and splitting it by front-end is
        // exactly how the three languages would start to drift.
        #[cfg_attr(not(feature = "gui"), allow(dead_code))]
        pub struct Strings {
            $(pub $field: &'static str,)*
        }
        impl Strings {
            pub fn for_language(lang: &Language) -> Self {
                match lang {
                    Language::English => Self { $($field: $en,)* },
                    Language::French => Self { $($field: $fr,)* },
                    Language::Danish => Self { $($field: $da,)* },
                }
            }

            /// Every row, with `fix` applied to each.
            ///
            /// The GUI uses this so that a character the terminal UI renders
            /// happily but egui's fonts cannot draw is swapped for an icon
            /// *once, centrally* (see `gui::icons::drawable`). Doing it here
            /// rather than at the call sites is the whole point: there are
            /// several hundred call sites and only one constructor, so this is
            /// the only place that can promise it happened to every string.
            #[cfg(feature = "gui")]
            pub fn mapped(lang: &Language, fix: fn(&'static str) -> &'static str) -> Self {
                let s = Self::for_language(lang);
                Self { $($field: fix(s.$field),)* }
            }

            /// Every row of the table, as (name, English, French, Danish), so a
            /// test can hold the whole table to a rule. There is no other way
            /// to look at every string: the table is a struct of fields, and a
            /// rule checked "wherever someone remembered" is not checked.
            #[cfg(test)]
            pub fn table() -> Vec<(&'static str, &'static str, &'static str, &'static str)> {
                vec![$((stringify!($field), $en, $fr, $da),)*]
            }
        }
    };
}

/// The application's own name. Not a `Strings` row: it is the same word in
/// every language, and the terminal window title is set before a language is
/// known.
pub const APP_NAME: &str = "PaperBoy";

strings! {
    app_heading => "PaperBoy", "PaperBoy", "PaperBoy";
    gui_foreground_help => "Keep the GUI attached to this terminal (logs and exit status); requires --gui.", "Garder l'interface graphique attachée à ce terminal (journaux et code de sortie) ; nécessite --gui.", "Behold GUI'en tilknyttet denne terminal (log og afslutningskode); kræver --gui.";
    gui_log_unavailable => "Cannot locate the GUI log directory; use --gui --foreground.", "Impossible de trouver le dossier des journaux ; utilisez --gui --foreground.", "Kan ikke finde GUI-logmappen; brug --gui --foreground.";
    gui_launch_exited => "GUI exited before startup completed ({status}).", "L'interface graphique s'est arrêtée avant la fin du démarrage ({status}).", "GUI'en afsluttede før opstarten var færdig ({status}).";
    gui_log_label => "GUI log", "Journal de l'interface graphique", "GUI-log";
    base_url => "Default New Request URL:", "URL par défaut des nouvelles requêtes\u{a0}:", "Standard-URL for nye anmodninger:";
    sending => "Sending…", "Envoi en cours…", "Sender…";
    // Shown beside the spinner while Hurl is retrying a request (`[Options]
    // retry`): `{n}` is the attempt being made, `{m}` the stated limit. The
    // open form is for `retry: -1` (forever) and for a `{{placeholder}}`
    // limit, neither of which has an honest number to count towards.
    retry_attempt => "retry {n} of {m}", "tentative {n} sur {m}", "fors\u{f8}g {n} af {m}";
    retry_attempt_open => "retry {n}", "tentative {n}", "fors\u{f8}g {n}";
    response_heading => "Response", "Réponse", "Svar";
    status_label => "Status:", "Statut :", "Status:";
    response_time_label => "Time:", "Durée :", "Tid:";
    no_response_yet => "Run a request to see the response.", "Exécutez une requête pour voir la réponse.", "Kør en anmodning for at se svaret.";
    resp_empty_body => "(the server returned no body)", "(le serveur n'a renvoyé aucun corps)", "(serveren returnerede ingen brødtekst)";
    resp_section_body => "Body", "Corps", "Body";
    resp_section_headers => "Headers", "En-têtes", "Headere";
    resp_section_captures => "Captures", "Captures", "Optagelser";
    resp_no_headers => "(the server returned no headers)", "(le serveur n'a renvoyé aucun en-tête)", "(serveren returnerede ingen headere)";
    resp_no_captures => "(this request captured nothing)", "(cette requête n'a rien capturé)", "(denne anmodning opfangede intet)";
    // Marks a value on the Captures tab that another run has since overwritten:
    // the response keeps its own snapshot indefinitely, so without this the old
    // figure sits there looking like the one in force.
    resp_capture_superseded => "superseded", "remplacé", "erstattet";
    req_error_prefix => "Request error:", "Erreur de requête :", "Anmodningsfejl:";
    options_menu => "Settings", "Paramètres", "Indstillinger";
    options_menu_label => "(S)ettings", "Paramètre(s)", "Ind(s)tillinger";
    settings_item_language => "(L)anguage", "(L)angue", "(S)prog";
    settings_item_theme => "(T)heme", "(T)hème", "(T)ema";
    settings_item_preferences => "(P)references", "(P)références", "(P)ræferencer";
    settings_item_clear => "(C)lose all collections", "(F)ermer toutes les collections", "(L)uk alle samlinger";
    pref_item_confirm_exit => "Confirm on e(x)it", "Confirmer à la (s)ortie", "Bekræft ved (a)fslutning";
    pref_item_confirm_clear => "Confirm on (c)lear", "Confirmer avant de (f)ermer", "Bekræft ved (l)ukning";
    pref_item_confirm_delete_env => "Confirm before closing an environment (d)", "Confirmer avant de fermer un environnement (e)", "Bekræft før lukning af et miljø (s)";
    pref_item_confirm_delete_request => "Confirm before deleting a (r)equest", "Confirmer avant de supprimer une (r)equête", "Bekræft før sletning af en anmod(n)ing";
    pref_item_always_save => "(A)lways save unsaved changes when prompted", "(T)oujours enregistrer les modifications non enregistrées lorsque demandé", "(G)em altid ugemte ændringer, når du bliver spurgt";
    pref_item_default_view => "Default Request (V)iew", "(V)ue de requête par défaut", "Standard anmodnings(v)isning";
    pref_item_discard_on_esc => "(E)sc discards request edits without asking", "(É)chap abandonne les modifications sans demander", "(E)sc kasserer ændringer uden at spørge";
    pref_item_run_all_batch => "Run All in (b)atch mode (chains cookies & captures)", "Tout exécuter en mode (b)atch (chaîne cookies et captures)", "Kør alle i (b)atch-tilstand (kæder cookies og optagelser)";
    language_label => "Language", "Langue", "Sprog";
    lang_english => "English", "English", "English";
    lang_french => "Français", "Français", "Français";
    lang_danish => "Dansk", "Dansk", "Dansk";
    theme_editor_title => "Theme", "Thème", "Tema";
    theme_auto => "Automatic (match language)", "Automatique (selon la langue)", "Automatisk (efter sprog)";
    theme_name_label => "Name", "Nom", "Navn";
    theme_editor_hint => "^N new · ^D delete · Esc close", "^N nouveau · ^D supprimer · Échap fermer", "^N nyt · ^D slet · Esc luk";
    theme_fields_hint => "Enter edit colour · Tab list · Esc close", "Entrée modifier la couleur · Tab liste · Échap fermer", "Enter rediger farve · Tab liste · Esc luk";
    theme_c_bg => "Background", "Arrière-plan", "Baggrund";
    theme_c_panel => "Panel", "Panneau", "Panel";
    theme_c_text => "Text", "Texte", "Tekst";
    theme_c_dim => "Dim text", "Texte atténué", "Dæmpet tekst";
    theme_c_accent => "Accent", "Accent", "Accent";
    theme_c_ok => "Success", "Succès", "Succes";
    theme_c_err => "Error", "Erreur", "Fejl";
    theme_c_subst => "Substitution", "Substitution", "Substitution";
    theme_c_pending => "Pending", "En attente", "Afventer";
    theme_c_generated => "Generated", "Généré", "Genereret";
    theme_c_select_bg => "Selection bg", "Sélection fond", "Markering bg";
    theme_c_select_fg => "Selection text", "Sélection texte", "Markering tekst";
    theme_c_field => "Field background", "Fond des champs", "Feltbaggrund";
    theme_c_raised => "Raised surface", "Surface en relief", "Hævet overflade";
    theme_c_sunken => "Recessed surface", "Surface en creux", "Sænket overflade";
    theme_c_line => "Borders and separators", "Bordures et séparateurs", "Kanter og adskillere";
    theme_saved => "Theme saved:", "Thème enregistré\u{a0}:", "Tema gemt:";
    theme_deleted => "Theme deleted:", "Thème supprimé\u{a0}:", "Tema slettet:";
    theme_name_required => "Give the theme a name before saving", "Donnez un nom au thème avant d'enregistrer", "Giv temaet et navn før du gemmer";
    theme_name_reserved => "That name belongs to a built-in preset; choose another", "Ce nom appartient à un préréglage intégré\u{a0}; choisissez-en un autre", "Det navn tilhører en indbygget forudindstilling; vælg et andet";
    theme_cannot_delete => "Built-in presets can't be deleted", "Les préréglages intégrés ne peuvent pas être supprimés", "Indbyggede forudindstillinger kan ikke slettes";
    theme_name_taken => "A theme with that name already exists", "Un thème portant ce nom existe déjà", "Der findes allerede et tema med det navn";
    theme_preset_readonly => "Presets can't be edited — press ^N to make a copy", "Les préréglages ne peuvent pas être modifiés — appuyez sur ^N pour en faire une copie", "Forudindstillinger kan ikke redigeres — tryk på ^N for at lave en kopi";
    theme_new_title => "New theme", "Nouveau thème", "Nyt tema";
    theme_new_base => "Base on", "Basé sur", "Baseret på";
    theme_new_popup_hint => "Enter create · Esc cancel", "Entrée créer · Échap annuler", "Enter opret · Esc annuller";
    theme_ch_red => "R", "R", "R";
    theme_ch_green => "G", "G", "G";
    theme_ch_blue => "B", "B", "B";
    theme_color_popup_hint => "←/→ ±1 · ^←/^→ or PgUp/Dn ±16 · type 0-255 · ↑/↓ channel · Enter apply · Esc cancel", "←/→ ±1 · ^←/^→ ou PgPréc/Suiv ±16 · saisir 0-255 · ↑/↓ canal · Entrée appliquer · Échap annuler", "←/→ ±1 · ^←/^→ eller PgUp/Ned ±16 · indtast 0-255 · ↑/↓ kanal · Enter anvend · Esc annuller";
    clear_all_done => "All collections closed", "Toutes les collections ont été fermées", "Alle samlinger er lukket";
    copied_to_clipboard => "Copied to clipboard", "Copié dans le presse-papiers", "Kopieret til udklipsholder";
    preferences_menu => "Preferences", "Préférences", "Præferencer";
    changes_view => "View changes", "Voir les modifications", "Vis ændringer";
    changes_view_all => "View all changes", "Voir toutes les modifications", "Vis alle ændringer";
    changes_keep_editing => "Keep editing", "Continuer à modifier", "Fortsæt redigering";
    changes_overview_hint => "Pending edits in this session. Select a request or View changes to review and revert. Saving writes the whole file; temporary secret overrides stay in memory.", "Modifications en attente dans cette session. Sélectionnez une requête ou Voir les modifications pour examiner et rétablir. L'enregistrement écrit le fichier entier ; les valeurs secrètes temporaires restent en mémoire.", "Ventende ændringer i denne session. Vælg en anmodning eller Vis ændringer for at gennemgå og gendanne. Lagring skriver hele filen; midlertidige hemmelige værdier forbliver i hukommelsen.";
    changes_save_file => "Save the whole source file, not just the selected request or lines.", "Enregistrer le fichier source entier, pas seulement la requête ou les lignes sélectionnées.", "Gem hele kildefilen, ikke kun den valgte anmodning eller de valgte linjer.";
    changes_structure => "Requests were added, removed or reordered. Line review covers individual request edits; use the collection editor to undo structural changes.", "Des requêtes ont été ajoutées, supprimées ou réordonnées. La révision ligne par ligne couvre les requêtes individuelles ; utilisez l'éditeur de collection pour annuler les changements de structure.", "Anmodninger er tilføjet, fjernet eller omordnet. Linjegennemgang dækker enkelte anmodninger; brug samlingseditoren til at fortryde strukturændringer.";
    changes_menu => "View (c)hanges", "Voir les (m)odifications", "Vis (æ)ndringer";
    changes_before => "Last loaded/saved", "Dernier chargement/enregistrement", "Sidst indlæst/gemt";
    changes_current => "Current", "Actuel", "Aktuel";
    changes_unavailable => "Original version unavailable. Reload or save to establish a baseline.", "Version d'origine indisponible. Rechargez ou enregistrez pour établir une référence.", "Oprindelig version er ikke tilgængelig. Genindlæs eller gem for at oprette en reference.";
    changes_empty => "No changes", "Aucune modification", "Ingen ændringer";
    changes_new => "New item: no saved version", "Nouvel élément : aucune version enregistrée", "Nyt element: ingen gemt version";
    changes_revert => "Revert selected", "Rétablir la sélection", "Gendan valgte";
    changes_undo => "Undo revert", "Annuler le rétablissement", "Fortryd gendannelse";
    changes_all => "Select all changes", "Sélectionner toutes les modifications", "Vælg alle ændringer";
    changes_selected => "Selected lines:", "Lignes sélectionnées :", "Valgte linjer:";
    changes_select_lines => "Select changed lines to revert. Paired old/new lines are selected together.", "Sélectionnez les lignes à rétablir. Les anciennes et nouvelles lignes correspondantes sont sélectionnées ensemble.", "Vælg ændrede linjer at gendanne. Tilsvarende gamle og nye linjer vælges sammen.";
    changes_stale => "The document changed. Reopen View changes before reverting.", "Le document a changé. Rouvrez les modifications avant de rétablir.", "Dokumentet er ændret. Åbn ændringer igen før gendannelse.";
    changes_invalid => "Cannot revert this selection; select related lines together", "Impossible de rétablir cette sélection ; sélectionnez les lignes liées ensemble", "Kan ikke gendanne dette valg; vælg sammenhørende linjer sammen";
    changes_one_request => "The selection must leave exactly one valid request. Use Delete to remove a new request.", "La sélection doit laisser exactement une requête valide. Utilisez Supprimer pour retirer une nouvelle requête.", "Valget skal efterlade præcis én gyldig anmodning. Brug Slet til at fjerne en ny anmodning.";
    changes_hint => "↑↓ move · ←→ scroll · Space select · a all · Enter revert · Ctrl+Z undo · Esc close", "↑↓ déplacer · ←→ défiler · Espace sélectionner · a tout · Entrée rétablir · Ctrl+Z annuler · Échap fermer", "↑↓ flyt · ←→ rul · Mellemrum vælg · a alle · Enter gendan · Ctrl+Z fortryd · Esc luk";
    changes_memory_only => "Reverts change this document in memory. Save explicitly to update its file.", "Les rétablissements modifient ce document en mémoire. Enregistrez pour mettre à jour son fichier.", "Gendannelser ændrer dokumentet i hukommelsen. Gem for at opdatere filen.";
    changes_secret => "Temporary secret override (masked)", "Valeur secrète temporaire (masquée)", "Midlertidig hemmelig værdi (skjult)";
    changes_secret_revert => "Revert temporary override", "Rétablir la valeur temporaire", "Gendan midlertidig værdi";
    changes_no_target => "Select a request, environment or report to view its changes.", "Sélectionnez une requête, un environnement ou un rapport pour voir ses modifications.", "Vælg en anmodning, et miljø eller en rapport for at se ændringer.";
    confirm_exit_secrets => "Temporary secret edits exist only in memory and will be lost on exit. Saving an environment keeps provider references, not these edits.", "Les modifications temporaires des secrets existent uniquement en mémoire et seront perdues à la fermeture. L’enregistrement conserve les références, pas ces modifications.", "Midlertidige hemmelighedsændringer findes kun i hukommelsen og går tabt ved afslutning. Lagring bevarer udbyderreferencer, ikke disse ændringer.";
    confirm_exit_edits => "{n} request(s) have edits that have not been saved; exiting will cause these changes to be lost.", "{n} requête(s) ont des modifications non enregistrées\u{a0}; quitter entraînera la perte de ces modifications.", "{n} anmodning(er) har ændringer, der ikke er gemt; hvis du afslutter, vil disse ændringer gå tabt.";
    gui_unsaved_quit_title => "Unsaved changes", "Modifications non enregistrées", "Ikke-gemte ændringer";
    gui_unsaved_quit_q => "{n} request(s) in {t} have edits that have not been saved. Quitting now will lose them.", "{n} requête(s) dans {t} ont des modifications non enregistrées. Quitter maintenant les perdra.", "{n} anmodning(er) i {t} har ændringer, der ikke er gemt. Hvis du afslutter nu, går de tabt.";
    gui_quit_reports_warning => "Quitting stops running reports and discards unexported results. Saving a report's script does not export its results.", "Quitter arrête les rapports en cours et perd les résultats non exportés. Enregistrer le script d'un rapport n'exporte pas ses résultats.", "Afslutning stopper kørende rapporter og sletter ikke-eksporterede resultater. At gemme en rapports script eksporterer ikke resultaterne.";
    gui_report_unexported => "Unexported results", "Résultats non exportés", "Ikke-eksporterede resultater";
    gui_review_report_results => "Review results", "Consulter les résultats", "Se resultater";
    gui_unsaved_close_tab_q => "{n} request(s) in \"{t}\" have edits that have not been saved. Closing this tab will lose them.", "{n} requête(s) dans «\u{a0}{t}\u{a0}» ont des modifications non enregistrées. Fermer cet onglet les perdra.", "{n} anmodning(er) i \"{t}\" har ændringer, der ikke er gemt. Hvis du lukker denne fane, går de tabt.";
    gui_quit_anyway => "Quit anyway", "Quitter quand même", "Afslut alligevel";
    gui_save_all_and_quit => "Save all changes", "Tout enregistrer", "Gem alle ændringer";
    gui_saved_n_files => "Saved {n} file(s)", "{n} fichier(s) enregistré(s)", "Gemte {n} fil(er)";
    gui_close_anyway => "Close anyway", "Fermer quand même", "Luk alligevel";
    default_request_view_label => "Default Request View", "Vue de requête par défaut", "Standard anmodningsvisning";
    view_json_label => "JSON", "JSON", "JSON";
    view_hurl_label => "Hurl", "Hurl", "Hurl";
    confirm_exit_q => "Quit PaperBoy?", "Quitter PaperBoy\u{a0}?", "Afslut PaperBoy?";
    confirm_clear_q => "Close all collections? This removes all tabs and requests.", "Fermer toutes les collections\u{a0}? Cela supprime tous les onglets et requêtes.", "Luk alle samlinger? Dette fjerner alle faner og anmodninger.";
    gui_report_export_replace => "Replace", "Remplacer", "Erstat";
    gui_report_export_saved_in => "Saved in: {dir}", "Enregistré dans : {dir}", "Gemmes i: {dir}";
    gui_picker_already_open => "A file chooser is already open — finish with it first (it may be behind this window)", "Un sélecteur de fichiers est déjà ouvert — terminez-le d'abord (il est peut-être derrière cette fenêtre)", "En filvælger er allerede åben — afslut den først (den kan ligge bag dette vindue)";
    confirm_overwrite_q => "\"{f}\" already exists. Overwrite it?", "«\u{a0}{f}\u{a0}» existe déjà. L'écraser\u{a0}?", "«{f}» findes allerede. Overskriv den?";
    confirm_revert_request_q => "Revert \"{r}\" to its last saved version? In-memory edits will be discarded.", "Rétablir «\u{a0}{r}\u{a0}» à sa dernière version enregistrée\u{a0}? Les modifications en mémoire seront perdues.", "Gendan «{r}» til sidst gemte version? Ændringer i hukommelsen går tabt.";
    confirm_revert_file_q => "Revert \"{f}\" to its last saved version? Every unsaved edit to it will be discarded.", "Rétablir «\u{a0}{f}\u{a0}» à sa dernière version enregistrée\u{a0}? Toutes les modifications non enregistrées seront perdues.", "Gendan «{f}» til sidst gemte version? Alle ikke-gemte ændringer går tabt.";
    confirm_revert_env_q => "Revert {n} change(s) in \"{e}\" to the last saved values?", "Rétablir {n} modification(s) dans «\u{a0}{e}\u{a0}» aux dernières valeurs enregistrées\u{a0}?", "Gendan {n} ændring(er) i «{e}» til de sidst gemte værdier?";
    confirm_rerun_report_q => "This will replace the current results, which you haven't exported. Rerun anyway?", "Cela remplacera les résultats actuels, que vous n'avez pas exportés. Relancer quand même\u{a0}?", "Dette erstatter de nuværende resultater, som du ikke har eksporteret. Kør igen alligevel?";
    wizard_discard_q => "This request has unsaved changes. Save them before closing?", "Cette requête comporte des modifications non enregistrées. Les enregistrer avant de fermer\u{a0}?", "Denne forespørgsel har ugemte ændringer. Vil du gemme dem, før du lukker?";
    wizard_discard_save => "Save", "Enregistrer", "Gem";
    wizard_discard_discard => "Discard", "Abandonner", "Kassér";
    wizard_discard_cancel => "Keep editing", "Continuer l'édition", "Bliv ved med at redigere";
    confirm_yes => "Yes", "Oui", "Ja";
    confirm_no => "No", "Non", "Nej";
    file_menu => "File", "Fichier", "Fil";
    file_menu_label => "(F)ile", "(F)ichier", "(F)il";
    file_menu_item_load => "(L)oad", "(C)harger", "(I)ndlæs";
    file_menu_item_save => "(S)ave", "(E)nregistrer", "(G)em";
    file_menu_item_import => "(I)mport", "(I)mporter", "Im(p)ortér";
    file_load_menu => "Load", "Charger", "Indlæs";
    file_save_menu => "Save", "Enregistrer", "Gem";
    file_import_menu => "Import from Postman", "Importer depuis Postman", "Importér fra Postman";
    file_import_item_file => "(E)xported file…", "Fichier (e)xporté…", "(E)ksporteret fil…";
    file_import_item_account => "Postman (a)ccount…", "Compte Post(m)an…", "Postman-k(o)nto…";
    file_kind_collection => "Collection", "Collection", "Samling";
    file_kind_environment => "Environment", "Environnement", "Miljø";
    file_kind_workspace => "Workspace", "Workspace", "Workspace";
    file_kind_report => "Report", "Rapport", "Rapport";
    file_source_local => "(L)ocal file…", "Fichier (l)ocal…", "(L)okal fil…";
    file_source_git => "From (G)it…", "Depuis (G)it…", "Fra (G)it…";
    file_source_postman => "From a (P)ostman account…", "Depuis un compte (P)ostman…", "Fra en (P)ostman-konto…";
    file_dest_save => "(S)ave", "(E)nregistrer", "(G)em";
    file_dest_save_as => "Save (A)s…", "Enregistrer s(o)us…", "Gem s(o)m…";
    file_dest_git => "To (G)it…", "Vers (G)it…", "Til Gi(t)…";
    file_load_item_request => "(R)equest…", "(R)equête…", "(A)nmodning…";
    file_load_item_collection => "(C)ollection…", "(C)ollection…", "(S)amling…";
    file_load_item_environment => "(E)nvironment…", "(E)nvironnement…", "(M)iljø…";
    file_load_item_workspace => "(W)orkspace…", "(W)orkspace…", "(W)orkspace…";
    file_load_item_report => "Repor(t)…", "Rappor(t)…", "Rappor(t)…";
    file_save_item_request => "(R)equest…", "(R)equête…", "(A)nmodning…";
    file_save_item_collection => "(C)ollection…", "(C)ollection…", "(S)amling…";
    file_save_item_environment => "(E)nvironment…", "(E)nvironnement…", "(M)iljø…";
    file_save_item_workspace => "(W)orkspace…", "(W)orkspace…", "(W)orkspace…";
    file_save_item_report => "Repor(t)…", "Rappor(t)…", "Rappor(t)…";
    file_save_item_response => "Res(p)onse…", "Ré(p)onse…", "S(v)ar…";
    save_request => "Save Request…", "Enregistrer la requête…", "Gem anmodning…";
    load_request => "Load Request…", "Charger une requête…", "Indlæs anmodning…";
    open_collection => "Load Collection…", "Charger une collection…", "Indlæs samling…";
    open_report => "Load Report…", "Charger un rapport…", "Indlæs rapport…";
    save_report_folder => "Save Report — Choose Destination Folder", "Enregistrer le rapport — Choisir le dossier de destination", "Gem rapport — Vælg destinationsmappe";
    new_report_folder => "New Report — Choose Destination Folder", "Nouveau rapport — Choisir le dossier de destination", "Ny rapport — Vælg destinationsmappe";
    save_environment => "Save Environment…", "Enregistrer l'environnement…", "Gem miljø…";
    save_response => "Save Response…", "Enregistrer la réponse…", "Gem svar…";
    file_saved => "Saved.", "Enregistré.", "Gemt.";
    file_loaded => "Loaded.", "Chargé.", "Indlæst.";
    file_no_response => "No response to save.", "Aucune réponse à enregistrer.", "Intet svar at gemme.";
    file_error_prefix => "Error:", "Erreur :", "Fejl:";
    file_not_collection => "Not a valid collection file (no requests found).", "Fichier de collection invalide (aucune requête trouvée).", "Ikke en gyldig samlingsfil (ingen anmodninger fundet).";
    file_not_collection_prefix => "Not a valid collection file —", "Fichier de collection invalide —", "Ikke en gyldig samlingsfil —";
    save_unreadable_empty_file => "Won't save — the multipart file field '{field}' in '{req}' has no file path, which PaperBoy couldn't read back. Pick a file or remove the field.", "Enregistrement refusé — le champ fichier multipart « {field} » dans « {req} » n'a pas de chemin, que PaperBoy ne pourrait pas relire. Choisissez un fichier ou supprimez le champ.", "Gemmer ikke — multipart-filfeltet '{field}' i '{req}' har ingen filsti, som PaperBoy ikke kunne læse igen. Vælg en fil, eller fjern feltet.";
    file_not_environment => "Not a valid environment file (expected KEY=value lines).", "Fichier d'environnement invalide (lignes CLÉ=valeur attendues).", "Ikke en gyldig miljøfil (forventede NØGLE=værdi-linjer).";
    file_opened_as_collection => "That file is a Postman collection, so it opened as one.", "Ce fichier est une collection Postman, il a donc été ouvert comme telle.", "Filen er en Postman-samling, så den blev åbnet som en samling.";
    file_opened_as_environment => "That file is a Postman environment, so it loaded as one.", "Ce fichier est un environnement Postman, il a donc été chargé comme tel.", "Filen er et Postman-miljø, så det blev indlæst som et miljø.";
    open_workspace => "Choose Workspace Folder…", "Choisir le dossier Workspace…", "Vælg Workspace-mappe…";
    browser_hint_workspace => "Enter open folder · Space choose as Workspace · ← parent · type to filter · ^r reset · Esc cancel", "Entrée ouvrir dossier · Espace choisir comme Workspace · ← dossier parent · taper pour filtrer · ^r réinitialiser · Échap annuler", "Enter åbn mappe · Mellemrum vælg som Workspace · ← overordnet · skriv for at filtrere · ^r nulstil · Esc annuller";
    workspace_empty_state => "No collection — press w.", "Aucune collection — appuyez sur w.", "Ingen samling — tryk w.";
    foot_workspace => "browse workspace", "parcourir workspace", "gennemse workspace";
    workspace_picker_title => "Workspace", "Workspace", "Workspace";
    workspace_picker_hint => "Enter open · n new collection · R new report · Tab filter · Esc cancel", "Entrée ouvrir · n nouvelle collection · R nouveau rapport · Tab filtre · Échap annuler", "Enter åbn · n ny samling · R ny rapport · Tab filter · Esc annuller";
    workspace_picker_hint_add => "Enter add request here · n new collection · Tab toggle filter · Esc cancel", "Entrée ajouter la requête ici · n nouvelle collection · Tab basculer filtre · Échap annuler", "Enter tilføj forespørgsel her · n ny samling · Tab skift filter · Esc annuller";
    workspace_picker_hint_move => "Enter move request here · Tab toggle filter · Esc cancel", "Entrée déplacer la requête ici · Tab basculer filtre · Échap annuler", "Enter flyt forespørgsel her · Tab skift filter · Esc annuller";
    workspace_picker_hint_copy => "Enter copy request here · Tab toggle filter · Esc cancel", "Entrée copier la requête ici · Tab basculer filtre · Échap annuler", "Enter kopiér forespørgsel her · Tab skift filter · Esc annuller";
    request_deleted => "{m} request deleted. Press (u) to restore request.", "Requête {m} supprimée. Appuyez sur (u) pour la restaurer.", "{m}-forespørgsel slettet. Tryk (u) for at gendanne.";
    tab_closed => "Collection closed. Press (u) to reopen tab.", "Collection fermée. Appuyez sur (u) pour rouvrir l'onglet.", "Samling lukket. Tryk (u) for at genåbne fanen.";
    env_deleted => "Environment '{n}' closed; its file is unchanged. Press (u) to reopen.", "Environnement « {n} » fermé ; son fichier est inchangé. Appuyez sur (u) pour le rouvrir.", "Miljøet '{n}' er lukket; filen er uændret. Tryk (u) for at genåbne.";
    env_reopened => "Environment '{n}' reopened.", "Environnement «\u{a0}{n}\u{a0}» rouvert.", "Miljøet '{n}' genåbnet.";
    request_moved => "{m} request moved to {dest}.", "Requête {m} déplacée vers {dest}.", "{m}-forespørgsel flyttet til {dest}.";
    request_copied => "{m} request copied to {dest}.", "Requête {m} copiée vers {dest}.", "{m}-forespørgsel kopieret til {dest}.";
    request_moved_in_list => "Request moved — this is the order Run All follows.", "Requête déplacée — c'est l'ordre suivi par Tout exécuter.", "Forespørgsel flyttet — det er den rækkefølge Kør alle følger.";
    reorder_needs_unfiltered_list => "Clear the filter (Esc) to reorder — a filtered list hides what the request would move past.", "Effacez le filtre (Échap) pour réordonner — une liste filtrée masque ce que la requête dépasserait.", "Ryd filteret (Esc) for at omarrangere — en filtreret liste skjuler det, forespørgslen ville flytte forbi.";
    request_duplicated => "{m} request duplicated as '{name}'.", "Requête {m} dupliquée sous « {name} ».", "{m}-forespørgsel duplikeret som '{name}'.";
    workspace_new_collection_title => "New collection (path relative to workspace)", "Nouvelle collection (chemin relatif au workspace)", "Ny samling (sti relativ til workspace)";
    workspace_collection_created => "New collection '{name}' created — Ctrl+S to save.", "Nouvelle collection « {name} » créée — Ctrl+S pour enregistrer.", "Ny samling '{name}' oprettet — Ctrl+S for at gemme.";
    workspace_report_created => "New report '{name}' created.", "Nouveau rapport « {name} » créé.", "Ny rapport '{name}' oprettet.";
    ws_item_moved => "Moved '{name}'.", "« {name} » déplacé.", "'{name}' flyttet.";
    ws_item_move_exists => "There is already a '{name}' there — nothing moved.", "Il y a déjà un « {name } » à cet endroit — rien n'a été déplacé.", "Der er allerede en '{name}' der — intet flyttet.";
    ws_item_move_into_itself => "A folder can't be moved inside itself.", "Un dossier ne peut pas être déplacé dans lui-même.", "En mappe kan ikke flyttes ind i sig selv.";
    workspace_new_item_title => "New file (.hurl, .trail or .vars)", "Nouveau fichier (.hurl, .trail ou .vars)", "Ny fil (.hurl, .trail eller .vars)";
    ws_item_unknown_kind => "'{name}' isn't a collection, report or environment — use .hurl, .trail or .vars.", "« {name} » n'est ni une collection, ni un rapport, ni un environnement — utilisez .hurl, .trail ou .vars.", "'{name}' er hverken en samling, rapport eller et miljø — brug .hurl, .trail eller .vars.";
    ws_item_created => "Created '{name}'.", "« {name} » créé.", "'{name}' oprettet.";
    ws_item_escaped => "Destination '{name}' resolves outside the workspace — nothing created.", "La destination « {name} » pointe hors de l'espace de travail — rien n'a été créé.", "Destinationen '{name}' peger uden for arbejdsområdet — intet oprettet.";
    ws_item_exists => "'{name}' already exists — nothing created.", "« {name} » existe déjà — rien n'a été créé.", "'{name}' findes allerede — intet oprettet.";
    workspace_report_escaped => "Destination '{name}' resolves outside the workspace — report not created.", "La destination « {name} » pointe hors du workspace — rapport non créé.", "Destinationen '{name}' peger uden for workspacet — rapport ikke oprettet.";
    new_request_url_required => "Can't save: the request needs a URL.", "Impossible d'enregistrer : la requête nécessite une URL.", "Kan ikke gemme: forespørgslen kræver en URL.";
    new_request_bracket_key => "Can't save: a name can't start with '[' (Hurl would read it as a section) — rename '{name}'.", "Impossible d'enregistrer : un nom ne peut pas commencer par « [ » (Hurl y verrait une section) — renommez « {name} ».", "Kan ikke gemme: et navn må ikke starte med '[' (Hurl ville læse det som en sektion) — omdøb '{name}'.";
    new_request_key_empty => "Can't save: a row needs a name.", "Impossible d'enregistrer : une ligne doit avoir un nom.", "Kan ikke gemme: en række skal have et navn.";
    new_request_key_char => "Can't save: Hurl can't carry '{char}' in a name — rename '{name}'.", "Impossible d'enregistrer : Hurl ne peut pas contenir « {char} » dans un nom — renommez « {name} ».", "Kan ikke gemme: Hurl kan ikke bære '{char}' i et navn — omdøb '{name}'.";
    new_request_value_char => "Can't save: the value of '{name}' contains '{char}', which Hurl can't carry on a row.", "Impossible d'enregistrer : la valeur de « {name} » contient « {char} », que Hurl ne peut pas porter sur une ligne.", "Kan ikke gemme: værdien af '{name}' indeholder '{char}', som Hurl ikke kan bære på en række.";
    workspace_filter_on => "Filter: .hurl/.json/.vars/.trail", "Filtre : .hurl/.json/.vars/.trail", "Filter: .hurl/.json/.vars/.trail";
    workspace_filter_off => "Filter: All files", "Filtre : tous les fichiers", "Filter: Alle filer";
    workspace_tree_filter_on => "Tree filter on: .hurl/.json/.vars/.trail only", "Filtre de l'arbre activé : .hurl/.json/.vars/.trail uniquement", "Træfilter til: kun .hurl/.json/.vars/.trail";
    workspace_tree_filter_off => "Tree filter off: showing all files", "Filtre de l'arbre désactivé : tous les fichiers affichés", "Træfilter fra: viser alle filer";
    workspace_no_files => "No matching files in this folder.", "Aucun fichier correspondant dans ce dossier.", "Ingen matchende filer i denne mappe.";
    tab_request => "Scratch Space", "Brouillon", "Kladde";
    run_entry => "▶ Run", "▶ Exécuter", "▶ Kør";
    entry_request_json => "Request JSON", "JSON de la requête", "Anmodnings-JSON";
    entry_request_hurl => "Request Hurl", "Requête (Hurl)", "Anmodning (Hurl)";
    entry_raw_hurl => "Raw Mode (Hurl)", "Mode brut (Hurl)", "Rå tilstand (Hurl)";
    entry_raw_json => "Raw Mode (JSON)", "Mode brut (JSON)", "Rå tilstand (JSON)";
    invalid_hurl => "Not valid Hurl (expected exactly one request); edit and try again.", "Hurl invalide (une seule requête attendue) ; modifiez et réessayez.", "Ikke gyldig Hurl (forventede præcis én anmodning); ret og prøv igen.";
    invalid_hurl_prefix => "Not valid Hurl —", "Hurl invalide —", "Ikke gyldig Hurl —";
    status_copy_key => "^y", "^y", "^y";
    status_copy_hint => "copy", "copier", "kopiér";
    gui_status_copy_hint => "Click to copy this message", "Cliquez pour copier ce message", "Klik for at kopiere denne besked";
    gui_status_running_hint => "Click to open the running report", "Cliquez pour ouvrir le rapport en cours", "Klik for at åbne rapporten, der kører";
    invalid_request_json => "Not valid Request JSON (expected an object with at least \"method\" and \"url\"); edit and try again.", "JSON de requête invalide (un objet avec au moins « method » et « url » est attendu) ; modifiez et réessayez.", "Ikke gyldig anmodnings-JSON (forventede et objekt med mindst \"method\" og \"url\"); ret og prøv igen.";
    no_requests_hint => "No requests yet \u{2014} press n to create one.", "Aucune requête \u{2014} appuyez sur n pour en créer une.", "Ingen anmodninger endnu \u{2014} tryk på n for at oprette en.";
    new_request => "\u{FF0B} New Request", "\u{FF0B} Nouvelle requête", "\u{FF0B} Ny anmodning";
    edit_request => "\u{270E} Edit Request", "\u{270E} Modifier la requête", "\u{270E} Rediger anmodning";
    field_name => "Name", "Nom", "Navn";
    field_target => "Add to", "Ajouter à", "Tilføj til";
    field_method => "Method", "Méthode", "Metode";
    field_url => "URL", "URL", "URL";
    field_headers => "Headers", "En-têtes", "Headere";
    field_cookies => "Cookies", "Cookies", "Cookies";
    field_queries => "Queries", "Requêtes", "Forespørgsler";
    field_form => "Form", "Formulaire", "Formular";
    field_options => "Options", "Options", "Indstillinger";
    field_body => "Body", "Corps", "Brødtekst";
    field_asserts => "Asserts", "Assertions", "Assertions";
    field_captures => "Captures", "Captures", "Captures";
    field_reports => "Reports", "Rapports", "Rapporter";
    field_generated => "Generated", "Généré", "Genereret";
    tab_all => "All", "Tout", "Alle";
    hdr_key => "Key", "Clé", "Nøgle";
    hdr_value => "Value", "Valeur", "Værdi";
    hdr_description => "Description", "Description", "Beskrivelse";
    hdr_name => "Name", "Nom", "Navn";
    hdr_option => "Option", "Option", "Indstilling";
    hdr_query => "Query", "Requête", "Forespørgsel";
    hdr_type => "Type", "Type", "Type";
    form_type_text => "Text", "Texte", "Tekst";
    form_type_file => "File", "Fichier", "Fil";
    form_type_base64file => "Base64 File", "Fichier Base64", "Base64-fil";
    hdr_base64_prefix => "Base64 Prefix", "Préfixe Base64", "Base64-præfiks";
    content_type_hint => "Content-Type", "Type de contenu", "Content-Type";
    content_type_auto => "Auto (detect from extension)", "Auto (détecter depuis l'extension)", "Auto (registrer fra filtype)";
    content_type_auto_placeholder => "Auto", "Auto", "Auto";
    hint_pick_file => "^F browse", "^F parcourir", "^F gennemse";
    hint_delete_row => "^D delete row", "^D supprimer la ligne", "^D slet række";
    extract_title => "Extract to parameter", "Extraire en paramètre", "Udtræk til parameter";
    extract_value => "Value: {}", "Valeur\u{a0}: {}", "Værdi: {}";
    extract_name_label => "Parameter name", "Nom du paramètre", "Parameternavn";
    extract_hint => "Enter to extract · Esc to cancel", "Entrée pour extraire · Échap pour annuler", "Enter for at udtrække · Esc for at annullere";
    extract_name_invalid => "A parameter name cannot be empty or contain spaces or braces", "Un nom de paramètre ne peut pas être vide ni contenir d'espaces ou d'accolades", "Et parameternavn må ikke være tomt eller indeholde mellemrum eller krøllede parenteser";
    extract_name_conflict => "This request already declares {} as '{}' — reusing it here would change what this field sends", "Cette requête déclare déjà {} comme «\u{a0}{}\u{a0}» — le réutiliser ici changerait ce que ce champ envoie", "Denne forespørgsel erklærer allerede {} som '{}' — at genbruge det her ville ændre, hvad dette felt sender";
    gui_extract_parameter => "Extract to parameter…", "Extraire en paramètre…", "Udtræk til parameter…";
    gui_prettify_body => "Format", "Mettre en forme", "Formatér";
    gui_prettify_body_tooltip => "Lay the JSON body out again. Comments, {{ templates }}, numbers and key order are all kept.", "Remettre en forme le corps JSON. Les commentaires, les {{ templates }}, les nombres et l'ordre des clés sont conservés.", "Formatér JSON-brødteksten igen. Kommentarer, {{ templates }}, tal og nøglerækkefølge bevares.";
    hint_extract_parameter => "^P extract to parameter", "^P extraire en paramètre", "^P udtræk til parameter";
    hint_prettify_body => "Alt+P format", "Alt+P mettre en forme", "Alt+P formatér";
    hint_declare_parameter => "variable: NAME=value declares a parameter a report can steer", "variable\u{a0}: NOM=valeur déclare un paramètre qu'un rapport peut piloter", "variable: NAVN=værdi erklærer en parameter, som en rapport kan styre";
    wizard_options_parameters => "Parameters: {}", "Paramètres\u{a0}: {}", "Parametre: {}";
    hint_toggle_enabled => "^E toggle enabled", "^E activer/désactiver", "^E slå til/fra";
    add_header => "\u{FF0B} Add header", "\u{FF0B} Ajouter un en-tête", "\u{FF0B} Tilføj header";
    add_cookie => "\u{FF0B} Add cookie", "\u{FF0B} Ajouter un cookie", "\u{FF0B} Tilføj cookie";
    add_query => "\u{FF0B} Add query", "\u{FF0B} Ajouter une requête", "\u{FF0B} Tilføj forespørgsel";
    add_option => "\u{FF0B} Add option", "\u{FF0B} Ajouter une option", "\u{FF0B} Tilføj indstilling";
    add_form_field => "\u{FF0B} Add field", "\u{FF0B} Ajouter un champ", "\u{FF0B} Tilføj felt";
    add_assert => "\u{FF0B} Add assert", "\u{FF0B} Ajouter une assertion", "\u{FF0B} Tilføj assertion";
    add_capture => "\u{FF0B} Add capture", "\u{FF0B} Ajouter une capture", "\u{FF0B} Tilføj capture";
    add_report => "\u{FF0B} Add report field", "\u{FF0B} Ajouter un champ de rapport", "\u{FF0B} Tilføj rapportfelt";
    add_generated => "\u{FF0B} Add generated value", "\u{FF0B} Ajouter une valeur générée", "\u{FF0B} Tilføj genereret værdi";
    cap_name => "Name", "Nom", "Navn";
    cap_expr => "Expression", "Expression", "Udtryk";
    report_name => "Name", "Nom", "Navn";
    report_expr => "Expression", "Expression", "Udtryk";
    generated_name => "Name", "Nom", "Navn";
    generated_expr => "Expression", "Expression", "Udtryk";
    generated_fn_hint => "Expression   (Enter list functions)", "Expression   (Entrée lister les fonctions)", "Udtryk   (Enter vis funktioner)";
    load_environment => "Load Environment…", "Charger l'environnement…", "Indlæs miljø…";
    env_heading => "Global Environments", "Environnements globaux", "Globale miljøer";
    env_no_env => "(no environment loaded)", "(aucun environnement chargé)", "(intet miljø indlæst)";
    // The `v` popup lists more than one environment's variables now — the
    // environment's own rows *and* the values requests have captured — so it is
    // titled for the question it answers rather than for one of its two sources.
    vars_heading => "Variables", "Variables", "Variabler";
    // Group headings inside the `v` popup. Both groups are labelled, not just
    // the second: an unlabelled block above a labelled one reads as though the
    // label annotates the rows above it rather than the ones below.
    vars_group_env => "Environment", "Environnement", "Miljø";
    vars_group_captures => "Captures", "Captures", "Optagelser";
    vars_no_captures => "(nothing captured yet)", "(rien de capturé pour l'instant)", "(intet opfanget endnu)";
    vars_none => "(no variables)", "(aucune variable)", "(ingen variabler)";
    // Marks an environment row whose value a capture of the same name is
    // overriding. Substitution gives the capture precedence, so the value
    // printed beside the name is not the one that gets sent.
    vars_overridden => "overridden by a capture", "remplacé par une capture", "erstattet af en optagelse";
    vars_shadows_env => "overrides the environment", "remplace l'environnement", "erstatter miljøet";
    gui_overridden_tooltip => "A capture of this name is in force; the value sent is the one under Captures in the Variables tab.", "Une capture de ce nom est en vigueur ; la valeur envoyée est celle sous Captures dans l'onglet Variables.", "En optagelse med dette navn er gældende; værdien der sendes er den under Optagelser i fanen Variabler.";
    env_loading => "Loading secret…", "Chargement du secret…", "Indlæser hemmelighed…";
    env_waiting_secrets => "Waiting for secrets:", "En attente des secrets\u{a0}:", "Venter på hemmeligheder:";
    env_reloading_var => "Reloading", "Rechargement de", "Genindlæser";
    env_activated => "Activated", "Activé", "Aktiveret";
    env_deactivated => "Deactivated", "Désactivé", "Deaktiveret";
    env_rename_title => "Rename Environment", "Renommer l'environnement", "Omdøb miljø";
    env_delete_confirm => "Close this environment? Its file will not be deleted.", "Fermer cet environnement ? Son fichier ne sera pas supprimé.", "Luk dette miljø? Filen slettes ikke.";
    env_refresh_override_confirm => "Refresh from the provider and discard this temporary secret edit?", "Actualiser depuis le fournisseur et abandonner cette modification temporaire du secret ?", "Opdater fra udbyderen og kassér denne midlertidige hemmelighedsændring?";
    env_reload_edits_confirm => "Reload this environment and discard local source changes and temporary secret edits?", "Recharger cet environnement et abandonner les modifications locales et temporaires des secrets ?", "Genindlæs dette miljø og kassér lokale kildeændringer og midlertidige hemmelighedsændringer?";
    env_refresh => "Refresh provider value", "Actualiser la valeur du fournisseur", "Opdater udbyderværdi";
    env_revert => "Revert environment changes", "Annuler les modifications de l’environnement", "Fortryd miljøændringer";
    env_revert_confirm => "Restore saved sources and discard temporary secret edits?", "Restaurer les sources enregistrées et abandonner les modifications temporaires des secrets ?", "Gendan gemte kilder og kassér midlertidige hemmelighedsændringer?";
    env_close => "Close environment", "Fermer l’environnement", "Luk miljø";
    env_copy_masked => "Copy masked value (not the secret)", "Copier la valeur masquée (pas le secret)", "Kopiér maskeret værdi (ikke hemmeligheden)";
    env_keep_secret => "Temporary secret edit (memory only; not saved)", "Secret temporaire (en mémoire uniquement ; non enregistré)", "Midlertidig hemmelighedsændring (kun i hukommelsen; gemmes ikke)";
    env_store_literal => "Store as plaintext in session and .vars file", "Stocker en clair dans la session et le fichier .vars", "Gem som klartekst i sessionen og .vars-filen";
    request_delete_confirm => "Delete this request?", "Supprimer cette requête\u{a0}?", "Slet denne anmodning?";
    env_no_envs => "(no environments — Load Environment… to add one)", "(aucun environnement — Charger l'environnement… pour en ajouter un)", "(ingen miljøer — Indlæs miljø… for at tilføje et)";
    env_active_label => "This tab: ", "Cet onglet : ", "Denne fane: ";
    env_active_none => "(none active)", "(aucun actif)", "(intet aktivt)";
    env_filter_label => "Filter: ", "Filtre : ", "Filter: ";
    list_filter_label => "Find: ", "Chercher : ", "Find: ";
    env_filter_no_matches => "No environment matches — Esc clears the filter.", "Aucun environnement ne correspond — Échap efface le filtre.", "Intet miljø matcher — Esc rydder filteret.";
    list_filter_no_matches => "No request matches.", "Aucune requête ne correspond.", "Ingen forespørgsel matcher.";
    list_filter_no_matches_hint => "Esc clears the filter.", "Échap efface le filtre.", "Esc rydder filteret.";
    env_source_label => "Source: ", "Source : ", "Kilde: ";
    env_source_all => "All", "Tous", "Alle";
    env_source_global => "Global", "Global", "Global";
    env_source_workspace => "Workspace", "Workspace", "Workspace";
    env_source_no_matches => "No environments from this source.", "Aucun environnement de cette source.", "Ingen miljøer fra denne kilde.";
    foot_env_filter => "filter", "filtrer", "filtrér";
    env_collision_title => "Environment name already exists", "Ce nom d'environnement existe déjà", "Miljønavnet findes allerede";
    env_collision_replace => "Replace existing", "Remplacer l'existant", "Erstat eksisterende";
    env_collision_keep_both => "Keep both (duplicate name)", "Conserver les deux (nom en double)", "Behold begge (dublet navn)";
    env_collision_abort => "Abort", "Annuler", "Afbryd";
    env_collision_rename => "Rename then add", "Renommer puis ajouter", "Omdøb og tilføj";
    run_summary_passed => "Passed", "Réussi", "Bestået";
    run_summary_failed => "Failed", "Échoué", "Fejlet";
    run_summary_total => "Total", "Total", "Total";
    run_all_streaming_cookies => "Run All: streaming — cookies aren't carried between requests (use batch mode in Preferences)", "Tout exécuter : diffusion — les cookies ne sont pas transmis entre les requêtes (utilisez le mode par lots dans les Préférences)", "Kør alle: streaming — cookies overføres ikke mellem forespørgsler (brug batch-tilstand i Indstillinger)";
    env_add_var_title => "New environment variable", "Nouvelle variable d'environnement", "Ny miljøvariabel";
    env_var_switch => "switch", "changer", "skift";
    env_still_secret => "Temporary secret (memory only)", "Secret temporaire (en mémoire)", "Midlertidig hemmelighed (kun hukommelse)";
    env_still_secret_hint => "Ctrl+T: memory only / store plaintext", "Ctrl+T : mémoire uniquement / stockage en clair", "Ctrl+T: kun hukommelse / gem klartekst";
    git_collection_menu => "Load Collection from Git…", "Charger une collection depuis Git…", "Indlæs samling fra Git…";
    git_env_menu => "Load Environment from Git…", "Charger un environnement depuis Git…", "Indlæs miljø fra Git…";
    git_workspace_menu => "Load Workspace from Git…", "Charger un Workspace depuis Git…", "Indlæs Workspace fra Git…";
    git_report_menu => "Load Report from Git…", "Charger un rapport depuis Git…", "Indlæs rapport fra Git…";
    git_url_label => "Git URL", "URL Git", "Git-URL";
    git_url_hint => "https://github.com/owner/repo", "https://github.com/owner/repo", "https://github.com/owner/repo";
    git_token_label => "Token", "Jeton", "Token";
    git_token_hint => "blank for a public repo", "vide pour un dépôt public", "tom for et offentligt repo";
    git_connect_hint => "Enter connect · Esc cancel", "Entrée connecter · Échap annuler", "Enter forbind · Esc annuller";
    gui_git_recent => "Recent", "Récents", "Seneste";
    git_recent_hint => "↓ recent URLs", "↓ URL récentes", "↓ seneste URL'er";
    git_pick_ref_title => "Select a branch or tag", "Sélectionnez une branche ou une étiquette", "Vælg en gren eller et tag";
    git_pick_file_title => "Select a file", "Sélectionnez un fichier", "Vælg en fil";
    git_filter_hint => "Type to filter · Enter select · Esc cancel", "Filtrer en tapant · Entrée choisir · Échap annuler", "Skriv for at filtrere · Enter vælg · Esc annuller";
    git_loading_refs => "Fetching branches and tags…", "Récupération des branches et étiquettes…", "Henter grene og tags…";
    git_loading_files => "Fetching file list…", "Récupération de la liste des fichiers…", "Henter filliste…";
    git_loading_file => "Fetching file…", "Récupération du fichier…", "Henter fil…";
    git_loading_workspace_files => "Downloading matching files…", "Téléchargement des fichiers correspondants…", "Henter matchende filer…";
    git_loading_hint => "(Esc to cancel)", "(Échap pour annuler)", "(Esc for at annullere)";
    git_error_hint => "Esc close", "Échap fermer", "Esc luk";
    git_url_required => "A Git URL is required.", "Une URL Git est requise.", "En Git-URL er påkrævet.";
    git_branches => "Branches", "Branches", "Grene";
    git_tags => "Tags", "Étiquettes", "Tags";
    git_filter_label => "filter: ", "filtre\u{a0}: ", "filter: ";
    git_pick_workspace_filter_title => "Choose which files to download", "Choisissez les fichiers à télécharger", "Vælg hvilke filer der skal hentes";
    git_workspace_filter_hint => "Enter select · Esc cancel", "Entrée choisir · Échap annuler", "Enter vælg · Esc annuller";
    git_ws_filter_hurl_json => "Files PaperBoy can open (recommended)", "Fichiers lisibles par PaperBoy (recommandé)", "Filer PaperBoy kan åbne (anbefalet)";
    git_ws_filter_hurl => ".hurl files only", "Fichiers .hurl uniquement", "Kun .hurl-filer";
    git_ws_filter_json => ".json files only", "Fichiers .json uniquement", "Kun .json-filer";
    git_ws_filter_all => "All files", "Tous les fichiers", "Alle filer";
    git_workspace_no_matches => "No files in this repo matched that filter.", "Aucun fichier de ce dépôt ne correspond à ce filtre.", "Ingen filer i dette repo matchede filteret.";
    close_git_workspace_q => "This Workspace's files were downloaded from git into:\n{p}\n\nKeep this folder so the tab can be reopened later, or delete it now?", "Les fichiers de cet Espace de travail ont été téléchargés depuis git dans :\n{p}\n\nConserver ce dossier pour pouvoir rouvrir l'onglet plus tard, ou le supprimer maintenant ?", "Denne Workspaces filer blev downloadet fra git til:\n{p}\n\nBehold denne mappe, så fanen kan genåbnes senere, eller slet den nu?";
    close_git_workspace_keep => "Keep", "Conserver", "Behold";
    close_git_workspace_delete => "Delete", "Supprimer", "Slet";
    close_git_workspace_cancel => "Cancel", "Annuler", "Annuller";
    workspace_folder_missing => "The folder for Workspace '{name}' could not be found (it may have been cleared since your last session) and has been reset — pick a folder, or Load Workspace from Git again.", "Le dossier de l'Espace de travail « {name} » est introuvable (il a peut-être été supprimé depuis votre dernière session) et a été réinitialisé — choisissez un dossier, ou chargez à nouveau l'Espace de travail depuis Git.", "Mappen for Workspace '{name}' kunne ikke findes (den er muligvis blevet ryddet siden din sidste session) og er blevet nulstillet — vælg en mappe, eller indlæs Workspace fra Git igen.";
    workspace_reload_confirm_q => "Workspace '{name}''s downloaded files are missing (likely cleared from a temp folder). Try to redownload {ref} from:\n{url}?", "Les fichiers téléchargés de l'Espace de travail « {name} » sont introuvables (probablement supprimés d'un dossier temporaire). Essayer de retélécharger {ref} depuis :\n{url} ?", "De downloadede filer til Workspace '{name}' mangler (sandsynligvis ryddet fra en midlertidig mappe). Prøv at downloade {ref} igen fra:\n{url}?";
    workspace_reload_loading => "Redownloading workspace from git…", "Retéléchargement de l'espace de travail depuis git…", "Downloader workspace igen fra git…";
    workspace_reload_success => "Workspace redownloaded from git.", "Espace de travail retéléchargé depuis git.", "Workspace downloadet igen fra git.";
    workspace_reload_failed => "Could not redownload the workspace — the remote no longer seems to have that commit or tag ({e}).", "Impossible de retélécharger l'espace de travail — le dépôt distant ne semble plus avoir ce commit ou ce tag ({e}).", "Kunne ikke downloade workspace igen — det fjerne repo synes ikke længere at have denne commit eller tag ({e}).";
    workspace_reload_save_hint => "Tip: save this Workspace to a permanent local folder if you want it to always be available without redownloading.", "Astuce : enregistrez cet Espace de travail dans un dossier local permanent si vous voulez qu'il soit toujours disponible sans nouveau téléchargement.", "Tip: gem denne Workspace i en permanent lokal mappe, hvis du vil have den altid tilgængelig uden at skulle downloade igen.";
    file_not_workspace => "The active tab isn't a Workspace.", "L'onglet actif n'est pas un Workspace.", "Den aktive fane er ikke en Workspace.";
    move_workspace_item => "Move — Choose Destination Folder", "Déplacer — Choisir le dossier de destination", "Flyt — Vælg destinationsmappe";
    browser_hint_header_folder => "Enter open folder · Space choose as report root · ← parent · type to filter · ^r reset · Esc cancel", "Entrée ouvrir dossier · Espace choisir comme racine du rapport · ← dossier parent · taper pour filtrer · ^r réinitialiser · Échap annuler", "Enter åbn mappe · Mellemrum vælg som rapportrod · ← overordnet · skriv for at filtrere · ^r nulstil · Esc annuller";
    browser_hint_node_folder => "Enter open folder · Space choose this folder · ← parent · type to filter · ^r reset · Esc cancel", "Entrée ouvrir dossier · Espace choisir ce dossier · ← dossier parent · taper pour filtrer · ^r réinitialiser · Échap annuler", "Enter åbn mappe · Mellemrum vælg denne mappe · ← overordnet · skriv for at filtrere · ^r nulstil · Esc annuller";
    browser_hint_workspace_move => "Enter open folder · Space move here · ← parent · type to filter · ^r reset · Esc cancel", "Entrée ouvrir dossier · Espace déplacer ici · ← dossier parent · taper pour filtrer · ^r réinitialiser · Échap annuler", "Enter åbn mappe · Mellemrum flyt hertil · ← overordnet · skriv for at filtrere · ^r nulstil · Esc annuller";
    save_workspace => "Save Workspace — Choose Destination Folder", "Enregistrer le Workspace — Choisir le dossier de destination", "Gem Workspace — Vælg destinationsmappe";
    save_collection_folder => "Save Collection — Choose Destination Folder", "Enregistrer la collection — Choisir le dossier de destination", "Gem samling — Vælg destinationsmappe";
    browser_hint_collection_save => "Enter open folder · Space save here · Tab rename · ← parent · type to filter · ^r reset · Esc cancel", "Entrée ouvrir dossier · Espace enregistrer ici · Tab renommer · ← dossier parent · taper pour filtrer · ^r réinitialiser · Échap annuler", "Enter åbn mappe · Mellemrum gem her · Tab omdøb · ← overordnet · skriv for at filtrere · ^r nulstil · Esc annuller";
    browser_hint_new_report => "Enter open folder · Space create here · Tab name (use sub/name for a new folder) · type to filter · ^n scratch tab · ← up · Esc cancel", "Entrée ouvrir dossier · Espace créer ici · Tab nom (sous-dossier/nom pour créer un dossier) · taper pour filtrer · ^n onglet brouillon · ← remonter · Échap annuler", "Enter åbn mappe · Mellemrum opret her · Tab navn (undermappe/navn opretter en mappe) · skriv for at filtrere · ^n kladdefane · ← op · Esc annuller";
    browser_hint_workspace_save => "Enter open folder · Space save here · Tab rename · ← parent · type to filter · ^r reset · Esc cancel", "Entrée ouvrir dossier · Espace enregistrer ici · Tab renommer · ← dossier parent · taper pour filtrer · ^r réinitialiser · Échap annuler", "Enter åbn mappe · Mellemrum gem her · Tab omdøb · ← overordnet · skriv for at filtrere · ^r nulstil · Esc annuller";
    browser_filename_label => "File name", "Nom du fichier", "Filnavn";
    browser_foldername_label => "Folder name", "Nom du dossier", "Mappenavn";
    browser_name_hint => "Enter save · Esc back to list", "Entrée enregistrer · Échap retour à la liste", "Enter gem · Esc tilbage til listen";
    browser_filter_label => "Filter: ", "Filtre : ", "Filter: ";
    browser_no_matches => "No matching files", "Aucun fichier correspondant", "Ingen matchende filer";
    workspace_save_success => "Workspace saved.", "Workspace enregistré.", "Workspace gemt.";
    workspace_save_failed => "Could not save the workspace ({e}).", "Impossible d'enregistrer le Workspace ({e}).", "Kunne ikke gemme workspace ({e}).";
    git_workspace_storage_q => "Workspace downloaded. Keep it in a temporary folder, or save it to a permanent location now?", "Workspace téléchargé. Le garder dans un dossier temporaire, ou l'enregistrer dans un emplacement permanent maintenant ?", "Workspace downloadet. Behold den i en midlertidig mappe, eller gem den på en permanent placering nu?";
    git_workspace_storage_temp => "Keep temporarily", "Garder temporairement", "Behold midlertidigt";
    git_workspace_storage_choose => "Choose a folder…", "Choisir un dossier…", "Vælg en mappe…";
    git_no_origin => "This collection wasn't loaded from Git.", "Cette collection n'a pas été chargée depuis Git.", "Denne samling blev ikke indlæst fra Git.";
    git_save_title => "Save to Git", "Enregistrer sur Git", "Gem til Git";
    git_save_workspace_empty => "The workspace has no files to save.", "Le workspace n'a aucun fichier à enregistrer.", "Dette workspace har ingen filer at gemme.";
    git_save_source_gone => "That tab was closed — there is nothing left to save.", "Cet onglet a été fermé — il n'y a plus rien à enregistrer.", "Fanen blev lukket — der er ikke længere noget at gemme.";
    gui_git_err_ws_not_from_git => "This workspace was not downloaded from Git, so there is nowhere to push it back to.", "Ce workspace n'a pas été téléchargé depuis Git, il n'y a donc nulle part où le renvoyer.", "Dette workspace blev ikke hentet fra Git, så der er ingen steder at sende det tilbage til.";
    git_save_ws_unsaved_q => "The current file has unsaved changes. A Git push commits the files as they are on disk, so those changes won't be included unless you save them first.\n\nWhat would you like to do?", "Le fichier actuel a des modifications non enregistrées. Un envoi vers Git valide les fichiers tels qu'ils sont sur le disque, donc ces modifications ne seront pas incluses si vous ne les enregistrez pas d'abord.\n\nQue souhaitez-vous faire ?", "Den aktuelle fil har ugemte ændringer. En Git-push committer filerne, som de er på disken, så disse ændringer medtages ikke, medmindre du gemmer dem først.\n\nHvad vil du gøre?";
    git_save_ws_unsaved_save => "Save changes, then push", "Enregistrer les modifications, puis envoyer", "Gem ændringer, og push derefter";
    git_save_ws_unsaved_ignore => "Push the saved version (discard unsaved changes)", "Envoyer la version enregistrée (ignorer les modifications non enregistrées)", "Push den gemte version (kassér ugemte ændringer)";
    git_save_ws_unsaved_cancel => "Cancel", "Annuler", "Annuller";
    ws_switch_unsaved_q => "The current collection has unsaved changes. Opening a different collection replaces them in memory, so they will be lost unless you save them first.\n\nWhat would you like to do?", "La collection actuelle a des modifications non enregistrées. Ouvrir une autre collection les remplace en mémoire, elles seront donc perdues si vous ne les enregistrez pas d'abord.\n\nQue souhaitez-vous faire ?", "Den aktuelle samling har ugemte ændringer. Hvis du åbner en anden samling, erstattes de i hukommelsen, så de går tabt, medmindre du gemmer dem først.\n\nHvad vil du gøre?";
    ws_switch_unsaved_save => "Save changes, then switch", "Enregistrer les modifications, puis changer", "Gem ændringer, og skift derefter";
    ws_switch_unsaved_discard => "Discard changes and switch", "Ignorer les modifications et changer", "Kassér ændringer og skift";
    ws_switch_unsaved_cancel => "Cancel", "Annuler", "Annuller";
    git_save_include_env_label => "Also save the environment", "Enregistrer aussi l'environnement", "Gem også miljøet";
    git_save_collection_path_label => "Collection path in repo", "Chemin de la collection dans le dépôt", "Samlingens sti i repoet";
    git_save_report_path_label => "Report path in repo", "Chemin du rapport dans le dépôt", "Rapportens sti i repoet";
    git_save_env_path_label => "Environment path in repo", "Chemin de l'environnement dans le dépôt", "Miljøets sti i repoet";
    git_save_step_hint => "Enter continue · Esc cancel", "Entrée continuer · Échap annuler", "Enter fortsæt · Esc annuller";
    git_save_branch_label => "Branch", "Branche", "Gren";
    git_save_tag_label => "Tag", "Étiquette", "Tag";
    git_save_target_hint => "Tab Branch/Tag · Enter continue · Esc cancel", "Tab Branche/Étiquette · Entrée continuer · Échap annuler", "Tab Gren/Tag · Enter fortsæt · Esc annuller";
    git_save_commit_msg_label => "Commit message", "Message de commit", "Commit-besked";
    git_save_commit_msg_hint => "Enter push · Esc cancel", "Entrée pousser · Échap annuler", "Enter push · Esc annuller";
    git_save_pushing => "Pushing to Git…", "Envoi vers Git…", "Sender til Git…";
    git_save_success => "Saved to Git", "Enregistré sur Git", "Gemt til Git";
    git_tag_exists => "That tag already exists — tags are never overwritten. Choose a different name.", "Cette étiquette existe déjà — les étiquettes ne sont jamais écrasées. Choisissez un autre nom.", "Det tag findes allerede — tags bliver aldrig overskrevet. Vælg et andet navn.";
    git_ref_exists_race => "That name was just created by someone else — pick it from the list, or choose a different one.", "Ce nom vient d'être créé par quelqu'un d'autre — choisissez-le dans la liste, ou choisissez-en un autre.", "Det navn blev lige oprettet af en anden — vælg det fra listen, eller vælg et andet.";
    json_enter_to_edit => "to edit", "pour modifier", "for at redigere";
    subst_hint_loaded => "loaded", "chargé", "indlæst";
    subst_hint_literal => "literal", "littéral", "literal";
    subst_hint_loading => "loading", "en cours", "indlæser";
    subst_hint_missing => "missing", "manquant", "mangler";
    subst_hint_undefined => "undefined", "non défini", "udefineret";
    subst_hint_generated => "generated", "généré", "genereret";
    env_undefined_vars => "⚠ Sent with undefined variables:", "⚠ Envoyé avec des variables non définies :", "⚠ Sendt med udefinerede variabler:";
    env_undefined_in_loaded_env => "— defined in {envs}, which is loaded but not active on this tab. Activate it in the Environments panel.", "— définies dans {envs}, qui est chargé mais pas actif sur cet onglet. Activez-le dans le panneau Environnements.", "— defineret i {envs}, som er indlæst, men ikke aktivt på denne fane. Aktivér det i Miljøer-panelet.";
    gui_undefined_banner_one => "1 variable in this request is undefined", "1 variable de cette requête n'est pas définie", "1 variabel i denne anmodning er udefineret";
    gui_undefined_banner_many => "{n} variables in this request are undefined", "{n} variables de cette requête ne sont pas définies", "{n} variabler i denne anmodning er udefinerede";
    json_invalid => "⚠ Invalid JSON — fix before running", "⚠ JSON invalide — corrigez avant d'exécuter", "⚠ Ugyldig JSON — ret før kørsel";
    foot_focus => "focus", "focus", "fokus";
    foot_run => "run", "exécuter", "kør";
    foot_run_all => "run all", "tout exécuter", "kør alle";
    foot_env_activate => "activate/deactivate", "activer/désactiver", "aktivér/deaktivér";
    foot_env_source => "source", "source", "kilde";
    // The Environments panel's "jump to the active environment" key. Short
    // because it shares a one-line border with two other hints.
    foot_env_goto_active => "go to this tab's", "aller à celui de l'onglet", "gå til fanens";
    foot_new => "New Request", "Nouvelle requête", "Ny forespørgsel";
    foot_rename => "rename", "renommer", "omdøb";
    foot_close => "delete", "supprimer", "fjern";
    foot_copy_selection => "copy", "copier", "kopiér";
    foot_compact => "compact", "compact", "kompakt";
    // The Captures mask toggle, shown as "m reveal" / "m hide" on the border.
    // Two words rather than one label, because a toggle that always reads the
    // same gives no clue which way it is about to go.
    foot_reveal => "reveal", "révéler", "vis";
    foot_hide => "hide", "masquer", "skjul";
    foot_probe => "assert/capture", "vérifier/capturer", "kontrollér/opsaml";
    foot_response_section => "section", "section", "sektion";
    foot_help => "help", "aide", "hjælp";
    foot_quit => "quit", "quitter", "afslut";
    foot_meta_show => "show details", "afficher les détails", "vis detaljer";
    foot_meta_hide => "hide details", "masquer les détails", "skjul detaljer";
    help_title => "Help", "Aide", "Hjælp";
    help_heading => "PaperBoy — Terminal UI", "PaperBoy — Interface Terminal", "PaperBoy — Terminalgrænseflade";
    help_tab_shortcuts => "Shortcuts", "Raccourcis", "Genveje";
    help_tab_glossary => "Glossary", "Glossaire", "Ordliste";
    help_tab_switch_hint => "Tab / ←→ switch view · type to filter", "Tab / ←→ changer de vue · tapez pour filtrer", "Tab / ←→ skift visning · skriv for at filtrere";
    help_filter_label => "Filter: ", "Filtre : ", "Filter: ";
    help_filter_no_matches => "No entries match — the filter applies per tab, so try another view (Tab / ←→).", "Aucune entrée ne correspond — le filtre s'applique par onglet, essayez une autre vue (Tab / ←→).", "Ingen poster matcher — filteret gælder pr. fane, så prøv en anden visning (Tab / ←→).";
    glossary_heading => "Substitution colours & icons — Request JSON/Hurl view", "Couleurs et icônes de substitution — vue Requête JSON/Hurl", "Substitutionsfarver & ikoner — Request JSON/Hurl-visning";
    glossary_label_literal => "literal", "littéral", "literal";
    glossary_desc_literal => "A plain literal value from the active Environment, substituted directly.", "Une valeur littérale simple de l'environnement actif, substituée directement.", "En simpel literal værdi fra det aktive miljø, indsat direkte.";
    glossary_label_loaded => "loaded", "chargé", "indlæst";
    glossary_desc_loaded => "Resolved from an external source (environment variable, 1Password, SSM) or an initialised response capture.", "Résolu depuis une source externe (variable d'environnement, 1Password, SSM) ou une capture de réponse initialisée.", "Hentet fra en ekstern kilde (miljøvariabel, 1Password, SSM) eller et initialiseret svar-fangst.";
    glossary_label_pending => "loading", "en cours", "indlæser";
    glossary_desc_pending => "A secret reference still being fetched in the background; kept as \"{{ VAR }}\" until it resolves.", "Une référence à un secret encore en cours de récupération en arrière-plan\u{a0}; reste affichée sous forme \"{{ VAR }}\" jusqu'à sa résolution.", "En hemmelighedsreference, der stadig hentes i baggrunden; vises som \"{{ VAR }}\" indtil den er løst.";
    glossary_label_failed => "missing", "manquant", "mangler";
    glossary_desc_failed => "Failed to resolve, or a response capture not yet initialised — kept as \"{{ VAR }}\".", "Échec de la résolution, ou capture de réponse pas encore initialisée — reste affichée sous forme \"{{ VAR }}\".", "Kunne ikke løses, eller en svar-fangst der endnu ikke er initialiseret — vises som \"{{ VAR }}\".";
    glossary_heading_icons => "Other icons used throughout the app", "Autres icônes utilisées dans l'application", "Andre ikoner brugt i appen";
    glossary_label_modified => "modified", "modifié", "ændret";
    glossary_desc_modified => "A pencil marks unsaved edits. Use View changes to compare with the last loaded/saved source; temporary secret overrides are shown masked.", "Un crayon indique des modifications non enregistrées. Voir les modifications compare avec la dernière source chargée/enregistrée ; les valeurs secrètes temporaires restent masquées.", "En blyant markerer ugemte ændringer. Vis ændringer sammenligner med sidst indlæste/gemte kilde; midlertidige hemmelige værdier vises skjult.";
    glossary_label_added => "added", "ajouté", "tilføjet";
    glossary_desc_added => "A plus marks a request or variable added by hand, rather than loaded from a file.", "Un plus marque une requête ou une variable ajoutée manuellement, plutôt que chargée depuis un fichier.", "Et plus markerer en request eller variabel, der er tilføjet manuelt i stedet for indlæst fra en fil.";
    glossary_label_passed => "passed / active", "réussi / actif", "bestået / aktiv";
    glossary_desc_passed => "A request or assertion that passed in the last \"Run All\", or the currently active Global Environment in its list.", "Une requête ou assertion réussie lors du dernier \"Tout exécuter\", ou l'environnement global actuellement actif dans sa liste.", "En request eller assertion, der bestod ved sidste \"Kør alle\", eller det globale miljø, der aktuelt er aktivt i sin liste.";
    glossary_label_run_failed => "failed", "échoué", "fejlede";
    glossary_desc_run_failed => "A request or assertion that failed in the last \"Run All\".", "Une requête ou assertion en échec lors du dernier \"Tout exécuter\".", "En request eller assertion, der fejlede ved sidste \"Kør alle\".";
    glossary_label_running => "running", "en cours", "kører";
    glossary_desc_running => "A request that is still running as part of a batch \"Run All\".", "Une requête encore en cours d'exécution dans un lot \"Tout exécuter\".", "En request, der stadig kører som en del af en batch \"Kør alle\".";
    glossary_label_git => "git-linked", "lié à git", "git-tilknyttet";
    glossary_desc_git => "This Collection, Environment, or Workspace was loaded from, and is linked to, a git remote.", "Cette collection, cet environnement ou cet espace de travail a été chargé depuis, et reste lié à, une origine git distante.", "Denne samling, dette miljø eller denne Workspace blev indlæst fra, og er stadig tilknyttet, en git-fjernserver.";
    glossary_label_folder => "folder", "dossier", "mappe";
    glossary_desc_folder => "A subfolder grouping requests in the list, or — next to a File-type form value — a hint that pressing Enter opens a file picker.", "Un sous-dossier regroupant des requêtes dans la liste, ou — à côté d'une valeur de formulaire de type Fichier — une indication que Entrée ouvre un sélecteur de fichier.", "En undermappe, der grupperer requests i listen, eller — ved siden af en formularværdi af typen Fil — et hint om, at Enter åbner en filvælger.";
    glossary_label_scroll_hint => "more text", "plus de texte", "mere tekst";
    glossary_desc_scroll_hint => "Shown at the edge of a truncated line when there is more hidden text to scroll to in that direction.", "Affiché au bord d'une ligne tronquée lorsqu'il reste du texte masqué à faire défiler dans cette direction.", "Vises i kanten af en afkortet linje, når der er mere skjult tekst at rulle til i den retning.";
    help_focus => "cycle focus between panes", "changer de panneau", "skift mellem paneler";
    help_move => "move within a pane", "se déplacer dans un panneau", "flyt inden for et panel";
    help_page_response => "page up/down through the Response body", "page précédente/suivante dans le corps de la réponse", "side op/ned gennem svar-teksten";
    help_switch_tabs => "switch tabs (Tabs pane)", "changer d'onglet (panneau Onglets)", "skift faner (Faner-panel)";
    help_select => "select / edit focused item (wizard)", "sélectionner / modifier l'élément (assistant)", "vælg / rediger det fokuserede element (guiden)";
    help_run => "send request / run entry", "envoyer la requête / exécuter l'entrée", "send anmodning / kør post";
    help_run_all => "run every request in the collection, in order (like the CLI)", "exécuter toutes les requêtes de la collection, dans l'ordre (comme la CLI)", "kør alle anmodninger i samlingen, i rækkefølge (som CLI'en)";
    help_raw_mode => "edit selected request in Raw Mode (Hurl text)", "modifier la requête sélectionnée en mode brut (texte Hurl)", "rediger den valgte anmodning i råtilstand (Hurl-tekst)";
    help_raw_json => "edit selected request in Raw Mode (JSON text)", "modifier la requête sélectionnée en mode brut (texte JSON)", "rediger den valgte anmodning i råtilstand (JSON-tekst)";
    help_new => "new request (or add variable, in the environment popup)", "nouvelle requête (ou ajouter une variable, dans la popup d'environnement)", "ny anmodning (eller tilføj variabel, i miljø-popup'en)";
    help_base_url => "edit default new-request URL", "modifier l'URL par défaut des nouvelles requêtes", "rediger standard-URL for nye anmodninger";
    help_fold_meta => "show/hide the captures, asserts and generated values above the request", "afficher/masquer les captures, assertions et valeurs générées au-dessus de la requête", "vis/skjul anmodningens optagelser, kontroller og genererede værdier";
    help_menus => "File / Settings menu", "menu Fichier / Paramètres", "Fil- / Indstillinger-menu";
    help_save_active => "save what's on screen (report, else collection)", "enregistrer ce qui est à l'écran (rapport, sinon collection)", "gem det viste (rapport, ellers samling)";
    help_workspace_browse => "Browse Workspace (choose a collection file)", "Parcourir le Workspace (choisir un fichier de collection)", "Gennemse Workspace (vælg en samlingsfil)";
    help_workspace_new_item => "new collection / report / environment in the workspace (name it .hurl, .trail or .vars)", "nouvelle collection / rapport / environnement dans l'espace de travail (nommez-le .hurl, .trail ou .vars)", "ny samling / rapport / miljø i arbejdsområdet (navngiv den .hurl, .trail eller .vars)";
    help_workspace_move_item => "move the highlighted workspace file or folder to another folder", "déplacer le fichier ou dossier d'espace de travail en surbrillance vers un autre dossier", "flyt den fremhævede workspace-fil eller -mappe til en anden mappe";
    help_workspace_open => "open the highlighted workspace folder / collection (→ or Enter)", "ouvrir le dossier / la collection du workspace en surbrillance (→ ou Entrée)", "åbn den fremhævede workspace-mappe / -samling (→ eller Enter)";
    help_menu_submenu_nav => "enter / leave a File-menu submenu", "entrer / quitter un sous-menu du menu Fichier", "gå ind i / ud af en Fil-menu-undermenu";
    help_browser_reset => "reset the file browser to the folder it opened in", "réinitialiser l'explorateur de fichiers au dossier d'ouverture", "nulstil filvælgeren til den mappe, den åbnede i";
    help_prev_next_tab => "previous / next tab", "onglet précédent / suivant", "forrige / næste fane";
    help_rename_close => "rename tab (F2) · delete request / close collection tab", "renommer l'onglet (F2) · supprimer la requête / fermer l'onglet", "omdøb fane (F2) · slet anmodning / luk samlingsfane";
    help_reload_var => "refresh a provider value (successful or failed)", "actualiser une valeur du fournisseur (réussie ou en échec)", "opdater udbyderværdi (vellykket eller mislykket)";
    help_env_activate => "activate / deactivate the selected Global Environment on this tab", "activer / désactiver l'environnement global sélectionné sur cet onglet", "aktivér / deaktivér det valgte globale miljø på denne fane";
    help_env_delete => "close the selected environment (unlinks collections; does not delete its file)", "fermer l’environnement sélectionné (délie les collections ; ne supprime pas le fichier)", "luk det valgte miljø (fjerner samlingslinks; sletter ikke filen)";
    help_env_reopen => "reopen the most recently closed Global Environment", "rouvrir le dernier environnement global fermé", "genåbn det senest lukkede globale miljø";
    help_env_view_vars => "view this tab's variables (environment and captures)", "afficher les variables de cet onglet (environnement et captures)", "vis fanens variabler (miljø og optagelser)";
    help_env_rename => "rename the selected Global Environment", "renommer l'environnement global sélectionné", "omdøb det valgte globale miljø";
    help_env_filter => "filter the environments list by name (Esc clears it)", "filtrer la liste des environnements par nom (Échap l'efface)", "filtrér miljølisten efter navn (Esc rydder det)";
    help_env_source => "cycle environment source", "changer la source des environnements", "skift miljøkilde";
    help_env_goto_active => "jump to the active environment (widens the filters if it is hidden)", "aller à l'environnement actif (élargit les filtres s'il est masqué)", "gå til det aktive miljø (udvider filtrene, hvis det er skjult)";
    help_env_activate_workspace => "activate the selected workspace environment file", "activer le fichier d'environnement sélectionné de l'espace de travail", "aktivér arbejdsområdets valgte miljøfil";
    help_prettify_body => "format the selected request's JSON body (comments and {{ templates }} are kept)", "mettre en forme le corps JSON de la requête sélectionnée (les commentaires et les {{ templates }} sont conservés)", "formatér den valgte anmodnings JSON-brødtekst (kommentarer og {{ templates }} bevares)";
    help_prettify_body_wizard => "format the Body (request editor)", "mettre en forme le corps (éditeur de requête)", "formatér brødteksten (forespørgselseditor)";
    help_revert_request => "revert the selected request to its last saved version on disk", "rétablir la requête sélectionnée à sa dernière version enregistrée sur le disque", "gendan den valgte anmodning til dens sidst gemte version på disken";
    help_revert_env => "revert the whole environment to its last saved values on disk", "rétablir tout l'environnement à ses dernières valeurs enregistrées sur le disque", "gendan hele miljøet til dets sidst gemte værdier på disken";
    help_resize => "shrink / grow response pane", "réduire / agrandir le panneau de réponse", "formindsk / forøg svarpanelet";
    help_resize_width => "grow / shrink left column", "agrandir / réduire la colonne de gauche", "forøg / formindsk venstre kolonne";
    help_tab_manage => "reopen the last closed collection or workspace tab", "rouvrir le dernier onglet de collection ou d'espace de travail fermé", "genåbn den senest lukkede samlings- eller workspace-fane";
    help_tab_close => "close the active collection or workspace tab (from any pane)", "fermer l'onglet de collection ou d'espace de travail actif (depuis n'importe quel volet)", "luk den aktive samlings- eller workspace-fane (fra enhver rude)";
    help_tab_reorder => "reorder tabs", "réorganiser les onglets", "omarranger faner";
    help_restore_request => "restore deleted request (List pane)", "restaurer la requête supprimée (volet Liste)", "gendan slettet anmodning (Liste-rude)";
    help_move_request => "move request to another collection (workspace, List pane)", "déplacer la requête vers une autre collection (espace de travail, volet Liste)", "flyt anmodning til en anden samling (arbejdsområde, Liste-rude)";
    help_copy_request => "copy request to another collection (workspace, List pane)", "copier la requête vers une autre collection (espace de travail, volet Liste)", "kopiér anmodning til en anden samling (arbejdsområde, Liste-rude)";
    help_reorder_request => "move the request up/down the collection — the order Run All follows (List pane)", "déplacer la requête vers le haut/bas — l'ordre suivi par Tout exécuter (volet Liste)", "flyt anmodningen op/ned i samlingen — den rækkefølge Kør alle følger (Liste-ruden)";
    help_duplicate_request => "duplicate the request in place (List pane)", "dupliquer la requête sur place (volet Liste)", "duplikér anmodningen på stedet (Liste-ruden)";
    foot_duplicate => "duplicate", "dupliquer", "duplikér";
    foot_copy_request => "copy request", "copier la requête", "kopiér anmodning";
    foot_reorder => "reorder", "réordonner", "omarrangér";
    foot_find_request => "find request", "chercher requête", "find forespørgsel";
    help_find_request => "find a request anywhere in the collection — or any row of a workspace tree (Esc clears it)", "chercher une requête dans toute la collection — ou n'importe quelle ligne d'un arbre d'espace de travail (Échap l'efface)", "find en forespørgsel hvor som helst i samlingen — eller en vilkårlig række i et arbejdsområdetræ (Esc rydder det)";
    help_resolve_body_notes => "resolve the notes on a body that has changed since they were written (List pane)", "résoudre les notes d'un corps modifié depuis leur rédaction (volet Liste)", "løs noterne på en brødtekst, der er ændret siden de blev skrevet (Liste-ruden)";
    help_workspace_file_filter => "show only workspace files in the tree — .hurl / .json / .vars / .trail (workspace, List pane)", "n'afficher que les fichiers d'espace de travail dans l'arbre — .hurl / .json / .vars / .trail (espace de travail, volet Liste)", "vis kun workspace-filer i træet — .hurl / .json / .vars / .trail (arbejdsområde, Liste-ruden)";
    help_workspace_folder_up => "go up to the parent folder (workspace, List pane)", "remonter au dossier parent (espace de travail, volet Liste)", "gå op til den overordnede mappe (arbejdsområde, Liste-ruden)";
    help_copy_status => "copy the status or error message currently on screen", "copier le message d'état ou d'erreur affiché", "kopiér den status- eller fejlmeddelelse, der vises";
    help_row_toggle_delete => "in wizard tables: ^E toggle row enabled, ^D delete row", "dans les tableaux : ^E activer/désactiver la ligne, ^D supprimer la ligne", "i guidens tabeller: ^E slå række til/fra, ^D slet række";
    help_text_undo => "undo / redo in the focused text field (^Z / ^Shift+Z)", "annuler / rétablir dans le champ de texte actif (^Z / ^Maj+Z)", "fortryd / gendan i det aktive tekstfelt (^Z / ^Skift+Z)";
    help_copy_selection => "copy the selection, or the whole panel if nothing is selected (Request JSON / Request Hurl / Response panel)", "copier la sélection, ou tout le panneau si rien n'est sélectionné (panneau JSON de requête / Hurl de requête / réponse)", "kopiér markeringen, eller hele ruden hvis intet er markeret (Request JSON / Request Hurl / Response-rude)";
    help_ctrl_c => "copy the selection; with nothing selected, ask whether to quit", "copier la sélection\u{a0}; si rien n'est sélectionné, demander s'il faut quitter", "kopiér markeringen; hvis intet er markeret, spørg om der skal afsluttes";
    help_compact => "toggle Response compact view (copy still yields the full body)", "basculer l'aperçu compact de la réponse (la copie donne le corps complet)", "slå Response-kompaktvisning til/fra (kopiering giver hele brødteksten)";
    help_response_section => "step the Response section tabs (Body / Headers / Captures); \u{2190} or Shift+I steps back", "parcourir les onglets de section de la réponse (corps / en-têtes / captures)\u{a0}; \u{2190} ou Maj+I revient en arrière", "gennemgå Response-sektionsfanerne (Body / Headere / Optagelser); \u{2190} eller Skift+I går tilbage";
    help_reveal_values => "show/hide captured values (copy still yields the real value)", "afficher/masquer les valeurs capturées (la copie donne la vraie valeur)", "vis/skjul opfangede værdier (kopiering giver stadig den rigtige værdi)";
    help_reveal_captures => "show/hide the captured values", "afficher/masquer les valeurs capturées", "vis/skjul de opfangede værdier";
    help_multi_select => "Alt+Click+Drag adds another selection region (plain click clears all)", "Alt+Clic+Glisser ajoute une autre zone de sélection (un clic simple efface tout)", "Alt+Klik+Træk tilføjer endnu et markeringsområde (almindeligt klik rydder alt)";
    help_save_editor => "save a multi-line editor", "enregistrer un éditeur multi-lignes", "gem en flerlinjet editor";
    help_cancel => "close menu / cancel edit", "fermer le menu / annuler la modification", "luk menu / annuller redigering";
    help_quit => "quit", "quitter", "afslut";
    help_group_navigation => "Navigation", "Navigation", "Navigation";
    help_group_tabs => "Tabs", "Onglets", "Faner";
    help_group_requests => "Requests & Running", "Requêtes et exécution", "Anmodninger og kørsel";
    help_group_menus => "Menus & Workspace", "Menus et Workspace", "Menuer og Workspace";
    help_group_environments => "Environments", "Environnements", "Miljøer";
    help_group_editing => "Editing & Selection", "Édition et sélection", "Redigering og markering";
    help_group_panels => "Panels & General", "Panneaux et général", "Paneler og generelt";
    help_group_reports => "Reports", "Rapports", "Rapporter";
    help_report_new => "new report tab (from any view)", "nouvel onglet de rapport (depuis n'importe quelle vue)", "ny rapportfane (fra enhver visning)";
    help_report_edit => "edit the raw report source (type directly in the panel)", "modifier la source brute du rapport (saisir directement dans le panneau)", "rediger den rå rapportkilde (skriv direkte i panelet)";
    help_report_leave_edit => "leave edit focus (single letters are shortcuts again)", "quitter le mode édition (les lettres redeviennent des raccourcis)", "forlad redigering (enkelte bogstaver er genveje igen)";
    help_report_word_move => "move the cursor a word at a time (while editing)", "déplacer le curseur d'un mot à la fois (en édition)", "flyt markøren et ord ad gangen (under redigering)";
    help_report_complete => "fill in the suggested request name (while editing)", "compléter le nom de requête suggéré (en édition)", "udfyld det foreslåede anmodningsnavn (under redigering)";
    help_report_run => "run the report and show its results grid", "exécuter le rapport et afficher sa grille de résultats", "kør rapporten og vis resultatgitteret";
    help_report_dry_run => "preview the projected rows without sending any requests", "prévisualiser les lignes prévues sans envoyer de requêtes", "forhåndsvis de forventede rækker uden at sende anmodninger";
    help_report_view => "toggle between the source and the results grid", "basculer entre la source et la grille de résultats", "skift mellem kilden og resultatgitteret";
    help_report_nodes => "open the structured node editor (Esc returns to the source)", "ouvrir l'éditeur de nœuds structuré (Échap revient à la source)", "åbn den strukturerede node-editor (Esc vender tilbage til kilden)";
    help_report_nodes_edit => "in the node editor: a add · Enter configure · e edit line · f File menu · Del remove · Shift+↑/↓ move · Ctrl+Z undo", "dans l'éditeur de nœuds : a ajouter · Entrée configurer · e modifier la ligne · f menu Fichier · Suppr retirer · Maj+↑/↓ déplacer · Ctrl+Z annuler", "i node-editoren: a tilføj · Enter konfigurer · e rediger linje · f Fil-menu · Del fjern · Skift+↑/↓ flyt · Ctrl+Z fortryd";
    help_report_nodes_forms => "every block has a form: requests carry SHOW / HIDE / WITH (with STATISTICS), loops carry PARALLEL(n), and a compare loop carries the baseline's SHOW", "chaque bloc a un formulaire : les requêtes portent SHOW / HIDE / WITH (avec STATISTICS), les boucles portent PARALLEL(n), et une boucle de comparaison porte le SHOW de la référence", "hver blok har en formular: forespørgsler bærer SHOW / HIDE / WITH (med STATISTICS), løkker bærer PARALLEL(n), og en sammenligningsløkke bærer referencens SHOW";
    help_report_focus_cycle => "cycle focus: editor → results → editor (tree included for workspace reports)", "faire défiler le focus : éditeur → résultats → éditeur (arbre inclus pour les rapports d'espace de travail)", "skift fokus: editor → resultater → editor (træ inkluderet for workspace-rapporter)";
    help_report_workspace_tree => "in a workspace report: ↑↓ move the pinned tree · Enter open a report/collection · ←/→ up/into a folder", "dans un rapport d'espace de travail : ↑↓ déplacer l'arbre épinglé · Entrée ouvrir un rapport/une collection · ←/→ monter/entrer dans un dossier", "i en arbejdsområderapport: ↑↓ flyt det fastgjorte træ · Enter åbn en rapport/samling · ←/→ op/ind i en mappe";
    help_report_export => "export the last run (CSV / JSON / HTML / xlsx by extension)", "exporter la dernière exécution (CSV / JSON / HTML / xlsx selon l'extension)", "eksportér den seneste kørsel (CSV / JSON / HTML / xlsx efter filtype)";
    help_report_baseline => "save the last run as a .baseline snapshot — reference it later with BASELINE(FILE) or COMPARISON(FILE)", "enregistrer la dernière exécution comme instantané .baseline — à réutiliser via BASELINE(FILE) ou COMPARISON(FILE)", "gem den seneste kørsel som et .baseline-øjebliksbillede — genbrug det med BASELINE(FILE) eller COMPARISON(FILE)";
    help_report_columns => "pick, reorder and rename the report's output columns", "choisir, réordonner et renommer les colonnes de sortie du rapport", "vælg, omorden og omdøb rapportens outputkolonner";
    help_report_params => "show or hide the values this report asks for before it runs (its PARAMs)", "afficher ou masquer les valeurs que ce rapport demande avant son exécution (ses PARAM)", "vis eller skjul de værdier, denne rapport beder om, før den kører (dens PARAM)";
    help_report_bind => "bind the report to one of the open collections", "lier le rapport à l'une des collections ouvertes", "bind rapporten til en af de åbne samlinger";
    help_report_reformat => "re-indent the report source to its real block depth", "réindenter la source du rapport selon sa profondeur de blocs réelle", "genindryk rapportkilden til dens faktiske blokdybde";
    help_report_grid => "in the results grid: arrows move the cell cursor · Home/End first/last row · Enter opens the cell or its row's drill-down", "dans la grille de résultats : les flèches déplacent le curseur de cellule · Début/Fin première/dernière ligne · Entrée ouvre la cellule ou le détail de sa ligne", "i resultatgitteret: piletasterne flytter cellemarkøren · Home/End første/sidste række · Enter åbner cellen eller rækkens detaljevisning";
    help_report_grid_page => "page the cell cursor a whole screenful up/down the results grid", "faire défiler le curseur de cellule d'un écran entier dans la grille de résultats", "flyt cellemarkøren en hel skærm op/ned i resultatgitteret";
    help_tab_reports => "Reports", "Rapports", "Rapporter";
    help_reports_about_heading => "What is a report?", "Qu'est-ce qu'un rapport ?", "Hvad er en rapport?";
    help_reports_about_1 => "A report is a saved flow that drives a bound collection against ranges of files or environments and collects the results into a table.", "Un rapport est un flux enregistré qui exécute une collection liée sur des ensembles de fichiers ou d'environnements et rassemble les résultats dans un tableau.", "En rapport er et gemt flow, der kører en bundet samling mod intervaller af filer eller miljøer og samler resultaterne i en tabel.";
    help_reports_about_2 => "A programmer writes the flow once; someone with little technical skill then runs it. A report is bound to a collection by name and can be re-pointed at another.", "Un programmeur écrit le flux une fois ; une personne peu technique l'exécute ensuite. Un rapport est lié à une collection par son nom et peut être redirigé vers une autre.", "En programmør skriver flowet én gang; en person med få tekniske færdigheder kører det derefter. En rapport er bundet til en samling ved navn og kan pege på en anden.";
    help_reports_shortcuts_heading => "Report shortcuts", "Raccourcis de rapport", "Rapportgenveje";
    help_reports_grammar_heading => "Flow language", "Langage de flux", "Flow-sprog";
    help_reports_loops_heading => "Loops & producers", "Boucles et sources", "Løkker og kilder";
    help_grammar_collection => "bind the report to a collection (required)", "lier le rapport à une collection (obligatoire)", "bind rapporten til en samling (påkrævet)";
    help_grammar_name => "report name; {time} stamps written files (YYYY-MM-DD-HHMMSS)", "nom du rapport ; {time} horodate les fichiers écrits (AAAA-MM-JJ-HHMMSS)", "rapportnavn; {time} tidsstempler skrevne filer (ÅÅÅÅ-MM-DD-TTMMSS)";
    help_grammar_environment => "run against one loaded environment (optional; no comparison)", "exécuter avec un environnement chargé (optionnel ; sans comparaison)", "kør mod ét indlæst miljø (valgfrit; ingen sammenligning)";
    help_grammar_assign => "set a variable, used elsewhere as {{KEY}}", "définir une variable, utilisée ailleurs comme {{KEY}}", "sæt en variabel, brugt andre steder som {{KEY}}";
    help_grammar_request => "send a request by name (no output row)", "envoyer une requête par son nom (sans ligne de sortie)", "send en anmodning ved navn (ingen outputrække)";
    help_grammar_report => "send a request and add its fields as columns", "envoyer une requête et ajouter ses champs comme colonnes", "send en anmodning og tilføj dens felter som kolonner";
    help_grammar_show => "keep only these response fields (drop a heavy Response)", "ne garder que ces champs de réponse (retirer une réponse volumineuse)", "behold kun disse svarfelter (drop et tungt Response)";
    help_grammar_hide => "drop these response fields (applied last)", "retirer ces champs de réponse (appliqué en dernier)", "fjern disse svarfelter (anvendes sidst)";
    help_grammar_statistics => "summary footer for a column: MEAN/MEDIAN/… or DISTRIBUTION", "pied de résumé d'une colonne : MEAN/MEDIAN/… ou DISTRIBUTION", "opsummeringsfod for en kolonne: MEAN/MEDIAN/… eller DISTRIBUTION";
    help_grammar_image => "draw the column's value (URL, path, base64) as a picture; HEIGHT/WIDTH/FIT size it", "dessine la valeur de la colonne (URL, chemin, base64) comme une image ; HEIGHT/WIDTH/FIT la dimensionnent", "tegn kolonnens værdi (URL, sti, base64) som et billede; HEIGHT/WIDTH/FIT angiver størrelsen";
    help_grammar_with => "field may alias an intrinsic, add STATISTICS, or be quoted", "un champ peut aliaser un intrinsèque, STATISTICS, ou être cité", "et felt kan aliasere en intrinsic, STATISTICS eller citeres";
    help_grammar_parallel => "prefix a FOR to run its iterations concurrently", "préfixer un FOR pour exécuter ses itérations en parallèle", "sæt foran et FOR for at køre dets gentagelser samtidigt";
    help_grammar_for => "loop over a source, binding VAR each pass; END closes it", "boucler sur une source, en liant VAR à chaque passage ; END la ferme", "gennemløb en kilde og bind VAR hver gang; END lukker den";
    help_grammar_for_tuple => "destructure each tuple into several variables", "décomposer chaque tuple en plusieurs variables", "udpak hver tuple i flere variabler";
    help_grammar_pattern => "'_' skips a position; '...' absorbs the rest", "« _ » ignore une position ; « ... » absorbe le reste", "« _ » springer en position over; « ... » opsamler resten";
    help_grammar_list => "name a source so a loop can reuse it below", "nommer une source pour qu'une boucle la réutilise", "navngiv en kilde, så en løkke kan genbruge den nedenfor";
    help_grammar_list_literal => "an inline list of scalars or (\"a\", \"b\") tuples", "une liste littérale de scalaires ou de tuples (\"a\", \"b\")", "en inline-liste af skalarer eller (\"a\", \"b\")-tupler";
    help_grammar_files => "file paths under a folder (glob *, ** — not regex)", "chemins de fichiers dans un dossier (glob *, ** — pas regex)", "filstier i en mappe (glob *, ** — ikke regex)";
    help_grammar_folders => "subfolders (glob filters names, ** recurses); each role-glob binds one file per folder, r=\"g\"? optional", "sous-dossiers (le glob filtre les noms, ** descend) ; chaque glob de rôle lie un fichier par dossier, r=\"g\"? facultatif", "undermapper (glob filtrerer navne, ** går i dybden); hvert rolle-glob binder én fil per mappe, r=\"g\"? valgfri";
    help_grammar_tuples => "rows from a .csv/.tsv/.json file (headers name fields)", "lignes d'un fichier .csv/.tsv/.json (les en-têtes nomment les champs)", "rækker fra en .csv/.tsv/.json-fil (overskrifter navngiver felter)";
    help_grammar_zip => "pair sources positionally (must be equal length)", "apparier les sources par position (longueurs égales)", "par kilder positionelt (skal have samme længde)";
    help_grammar_concat => "append sources end-to-end (same arity)", "concaténer les sources bout à bout (même arité)", "sammenkæd kilder efter hinanden (samme aritet)";
    help_grammar_envs => "loop over environments (BASELINE/COMPARISON to diff)", "boucler sur des environnements (BASELINE/COMPARISON pour comparer)", "gennemløb miljøer (BASELINE/COMPARISON for at sammenligne)";
    help_grammar_baseline_file => "use a saved .baseline snapshot as a role instead of a live env", "utiliser un instantané .baseline enregistré comme rôle au lieu d'un environnement", "brug et gemt .baseline-øjebliksbillede som rolle i stedet for et live-miljø";
    help_grammar_result => "diff column: candidate vs baseline env, per reported field", "colonne de différence : candidat vs référence, par champ rapporté", "forskelskolonne: kandidat vs. reference, pr. rapporteret felt";
    new_request_hint => "Tab/arrows move · PgUp/PgDn tab · Alt+1-0 jump · ^Enter/F2 create · Esc cancel", "Tab/flèches se déplacer · PgUp/PgDn onglet · Alt+1-0 aller à · ^Entrée/F2 créer · Échap annuler", "Tab/pile flyt · PgUp/PgDn faneblad · Alt+1-0 hop til · ^Enter/F2 opret · Esc annuller";
    edit_request_hint => "Tab/arrows move · PgUp/PgDn tab · Alt+1-0 jump · ^Enter/F2 save · Esc cancel", "Tab/flèches se déplacer · PgUp/PgDn onglet · Alt+1-0 aller à · ^Entrée/F2 enregistrer · Échap annuler", "Tab/pile flyt · PgUp/PgDn faneblad · Alt+1-0 hop til · ^Enter/F2 gem · Esc annuller";
    raw_mode_hint => "Edit the raw Hurl text · F2/^Enter reparse & save · Esc cancel · Shift+Arrow select · ^Y copy", "Modifiez le texte Hurl brut · F2/^Entrée réanalyser et enregistrer · Échap annuler · Maj+Flèche sélection · ^Y copier", "Rediger den rå Hurl-tekst · F2/^Enter genfortolk & gem · Esc annuller · Shift+Pil markér · ^Y kopiér";
    raw_json_hint => "Edit the raw JSON · F2/^Enter reparse & save · Esc cancel · Shift+Arrow select · ^Y copy", "Modifiez le JSON brut · F2/^Entrée réanalyser et enregistrer · Échap annuler · Maj+Flèche sélection · ^Y copier", "Rediger den rå JSON · F2/^Enter genfortolk & gem · Esc annuller · Shift+Pil markér · ^Y kopiér";
    ctrl_enter_key => "^Enter", "^Entrée", "^Enter";
    prompt_rename_title => "Rename tab", "Renommer l'onglet", "Omdøb fane";
    prompt_enter_path => "enter path", "saisir le chemin", "indtast sti";
    prompt_save_hint_ml => "F2 save · Esc cancel", "F2 enregistrer · Échap annuler", "F2 gem · Esc annuller";
    prompt_save_hint_sl => "Enter save · Esc cancel", "Entrée enregistrer · Échap annuler", "Enter gem · Esc annuller";
    prompt_reset_hint => "^R reset", "^R réinitialiser", "^R nulstil";
    browser_select_file => "Select file", "Sélectionner un fichier", "Vælg fil";
    browser_hint => "Enter open · type to filter · ← parent · ^h hidden · ^r reset · Esc cancel", "Entrée ouvrir · taper pour filtrer · ← dossier parent · ^h fichiers cachés · ^r réinitialiser · Échap annuler", "Enter åbn · skriv for at filtrere · ← overordnet · ^h skjulte · ^r nulstil · Esc annuller";
    browser_hint_filter => "Enter open · Tab all/matching · type to filter · ← parent · ^h hidden · ^r reset · Esc cancel", "Entrée ouvrir · Tab tous/correspondants · taper pour filtrer · ← dossier parent · ^h fichiers cachés · ^r réinitialiser · Échap annuler", "Enter åbn · Tab alle/matchende · skriv for at filtrere · ← overordnet · ^h skjulte · ^r nulstil · Esc annuller";
    tabs_heading => "Collections", "Collections", "Samlinger";
    suggest_hint => "Enter fill", "Entrée remplir", "Enter udfyld";
    report_default_name => "Untitled Report", "Rapport sans titre", "Unavngiven rapport";
    // The GUI numbers its scratch reports so several can be told apart in the
    // list; `{n}` is the report's position.
    gui_new_report_name => "Report {n}", "Rapport {n}", "Rapport {n}";
    status_not_report => "The active tab is not a report.", "L'onglet actif n'est pas un rapport.", "Den aktive fane er ikke en rapport.";
    report_bound_status => "Report bound to", "Rapport lié à", "Rapport bundet til";
    report_source_heading => "Report Source", "Source du rapport", "Rapportkilde";
    report_validation_heading => "Validation", "Validation", "Validering";
    report_binding_heading => "Binding", "Liaison", "Binding";
    report_bound_prefix => "Bound collection:", "Collection liée :", "Bundet samling:";
    report_env_prefix => "Environment:", "Environnement :", "Miljø:";
    report_env_not_loaded => "(not loaded)", "(non chargé)", "(ikke indlæst)";
    report_load_environment => "Load environment '{}'", "Charger l'environnement « {} »", "Indlæs miljøet '{}'";
    report_environment_available => "Available environment files (load only the sources you trust):", "Fichiers d'environnement disponibles (ne chargez que les sources de confiance) :", "Tilgængelige miljøfiler (indlæs kun kilder, du stoler på):";
    report_base_dir_prefix => "Files resolve under:", "Les fichiers se résolvent sous :", "Filer opløses under:";
    report_base_dir_unsaved => "(save the report to anchor relative paths)", "(enregistrez le rapport pour ancrer les chemins relatifs)", "(gem rapporten for at forankre relative stier)";
    report_unbound => "No collection bound — edit the report's '# collection:' header to bind one.", "Aucune collection liée — modifiez l'en-tête « # collection: » du rapport pour en lier une.", "Ingen samling bundet — rediger rapportens « # collection: »-header for at binde en.";
    report_collection_missing => "Bound collection is not loaded — open it as a tab so its requests can be validated.", "La collection liée n'est pas chargée — ouvrez-la dans un onglet pour valider ses requêtes.", "Den bundne samling er ikke indlæst — åbn den som en fane, så dens anmodninger kan valideres.";
    report_no_diagnostics => "No problems found.", "Aucun problème détecté.", "Ingen problemer fundet.";
    report_empty_source => "Empty report — press e to edit its source.", "Rapport vide — appuyez sur e pour modifier sa source.", "Tom rapport — tryk e for at redigere kilden.";
    report_hint_edit => "e source", "e source", "e kilde";
    report_hint_run => "r run", "r exécuter", "r kør";
    report_hint_leave => "Esc done", "Échap terminé", "Esc færdig";
    report_dirty_marker => "●", "●", "●";
    // A pencil rather than the report tab's dot: it is the glyph the request
    // list already uses for "edited since it was loaded", so one mark means one
    // thing wherever it appears.
    tab_unsaved_marker => "✎", "✎", "✎";
    report_results_heading => "Results", "Résultats", "Resultater";
    // The cell cursor and its drill-down are documented in `?` (see
    // `help_report_grid`) rather than here: Enter-to-open is the one binding in
    // this list a reader can guess, and the title truncates from the right, so
    // spending its width on the guessable key cost the ones that aren't.
    report_hint_results => "/ filter · v source · Ctrl+E export · Ctrl+O open · B baseline", "/ filtre · v source · Ctrl+E export · Ctrl+O ouvrir · B référence", "/ filter · v kilde · Ctrl+E export · Ctrl+O åbn · B basislinje";
    report_results_empty => "No results yet — press r to run the report.", "Aucun résultat — appuyez sur r pour exécuter le rapport.", "Ingen resultater endnu — tryk r for at køre rapporten.";
    report_run_parse_error => "Can't run — the source has a parse error:", "Exécution impossible — la source a une erreur d'analyse :", "Kan ikke køre — kilden har en parsefejl:";
    report_run_unbound => "Bind a collection before running (edit the '# collection:' header).", "Liez une collection avant l'exécution (modifiez l'en-tête « # collection: »).", "Bind en samling før kørsel (rediger « # collection: »-headeren).";
    report_run_has_errors => "Fix the validation errors before running.", "Corrigez les erreurs de validation avant l'exécution.", "Ret valideringsfejlene før kørsel.";
    report_export_no_result => "Run the report before exporting.", "Exécutez le rapport avant l'exportation.", "Kør rapporten før eksport.";
    report_export_csv_folder => "Export Report — Choose Destination Folder", "Exporter le rapport — Choisir le dossier de destination", "Eksportér rapport — Vælg destinationsmappe";
    report_export_format_hint => "Format (↑↓)", "Format (↑↓)", "Format (↑↓)";
    report_save_baseline_folder => "Save Report Baseline — Choose Destination Folder", "Enregistrer la référence du rapport — Choisir le dossier de destination", "Gem rapport-basislinje — Vælg destinationsmappe";
    report_run_complete => "Report run complete:", "Exécution du rapport terminée :", "Rapportkørsel fuldført:";
    report_status_rows => "rows", "lignes", "rækker";
    report_status_errors => "errors", "erreurs", "fejl";
    report_exported_prefix => "Report exported to", "Rapport exporté vers", "Rapport eksporteret til";
    report_opened_prefix => "Opened", "Ouvert", "Åbnede";
    // Ctrl+O on a run that hasn't been written anywhere: there is no file for
    // the desktop to open, and saying so is more use than doing nothing.
    report_open_no_export => "Export the run first (Ctrl+E), then Ctrl+O opens the file.", "Exportez d'abord l'exécution (Ctrl+E), puis Ctrl+O ouvre le fichier.", "Eksportér kørslen først (Ctrl+E); derefter åbner Ctrl+O filen.";
    help_report_open_export => "open the exported file in the desktop's default application", "ouvrir le fichier exporté dans l'application par défaut du bureau", "åbn den eksporterede fil i skrivebordets standardprogram";
    report_baseline_saved_prefix => "Baseline saved to", "Référence enregistrée dans", "Basislinje gemt i";
    // "Nothing to save" is true but unhelpful for an export: the reader knows
    // there is a report, so the message has to say what is missing. A run in
    // flight is a different problem from a run never started -- one is "wait",
    // the other is "press Run" (`report_export_no_result`, above).
    report_export_still_running => "The report is still running. Wait for it to finish, then export.", "Le rapport est toujours en cours d'exécution. Attendez la fin, puis exportez.", "Rapporten kører stadig. Vent, til den er færdig, og eksportér så.";
    report_baseline_no_result => "Run the report before saving a baseline.", "Exécutez le rapport avant d'enregistrer une référence.", "Kør rapporten før du gemmer en basislinje.";
    report_hint_dry => "d dry-run", "d simulation", "d prøvekørsel";
    report_hint_bind => "b bind", "b lier", "b bind";
    report_hint_nodes => "Enter nodes", "Entrée nœuds", "Enter noder";
    report_hint_format => "F reindent", "F réindenter", "F genindryk";
    report_hint_view => "v output", "v sortie", "v output";
    gui_report_dry_run => "Dry run", "Simulation", "Prøvekørsel";
    gui_report_dry_run_tooltip => "Preview the rows this report would produce — loops expanded and variables resolved, but no requests sent.", "Prévisualiser les lignes que ce rapport produirait — boucles développées et variables résolues, mais aucune requête envoyée.", "Forhåndsvis de rækker denne rapport ville producere — løkker udvidet og variabler løst, men ingen anmodninger sendt.";
    gui_report_dry_run_close => "Close preview", "Fermer l'aperçu", "Luk forhåndsvisning";
    gui_report_dry_run_close_tooltip => "Go back to the results of the last real run.", "Revenir aux résultats de la dernière exécution réelle.", "Gå tilbage til resultaterne af den seneste rigtige kørsel.";
    report_dry_run_title => "Dry run — expansion preview", "Simulation — aperçu de l'expansion", "Prøvekørsel — udvidelsesforhåndsvisning";
    report_dry_run_rows => "Projected rows:", "Lignes prévues :", "Forventede rækker:";
    report_dry_run_no_rows => "No rows would be produced.", "Aucune ligne ne serait produite.", "Ingen rækker ville blive produceret.";
    report_dry_run_problems_heading => "Problems", "Problèmes", "Problemer";
    report_dry_run_no_problems => "No problems found.", "Aucun problème détecté.", "Ingen problemer fundet.";
    report_dry_run_hint => "←/→ columns · Esc close", "←/→ colonnes · Échap fermer", "←/→ kolonner · Esc luk";
    report_dry_run_preview_notice => "Dry run — loop bindings resolved; HTTP response fields blank", "Simulation — liaisons de boucle résolues ; champs de réponse HTTP vides", "Prøvekørsel — løkkebindinger løst; HTTP-svarfelter tomme";
    report_dry_run_warnings_heading => "Warnings", "Avertissements", "Advarsler";
    report_cell_popup_hint => "drag select · y copy · Esc close", "glisser sélectionner · y copier · Échap fermer", "træk markér · y kopier · Esc luk";
    report_columns_title => "Columns", "Colonnes", "Kolonner";
    report_columns_hint => "Space toggle · Shift+↑/↓ move · Enter apply · Esc cancel", "Espace bascule · Maj+↑/↓ déplacer · Entrée appliquer · Échap annuler", "Mellemrum skift · Skift+↑/↓ flyt · Enter anvend · Esc annuller";
    report_columns_need_run => "Run the report first so its columns are known", "Exécutez d'abord le rapport pour connaître ses colonnes", "Kør rapporten først, så dens kolonner kendes";
    report_columns_none_selected => "Select at least one column", "Sélectionnez au moins une colonne", "Vælg mindst én kolonne";
    report_columns_applied => "Columns updated", "Colonnes mises à jour", "Kolonner opdateret";
    report_bind_title => "Bind Collection", "Lier la collection", "Bind samling";
    report_bind_hint => "Enter bind · Esc cancel", "Entrée lier · Échap annuler", "Enter bind · Esc annuller";
    report_bind_unsaved => "(unsaved)", "(non enregistré)", "(ikke gemt)";
    report_bind_no_collections => "Open a collection tab first, then bind the report to it", "Ouvrez d'abord un onglet de collection, puis liez-y le rapport", "Åbn først en samlingsfane, og bind derefter rapporten til den";
    report_running => "Running report… (r to cancel)", "Exécution du rapport… (r pour annuler)", "Kører rapport… (r for at annullere)";
    report_running_progress => "Running report… {done}/{total} (r to cancel)", "Exécution du rapport… {done}/{total} (r pour annuler)", "Kører rapport… {done}/{total} (r for at annullere)";
    report_run_stopped => "Run stopped — partial results kept", "Exécution interrompue — résultats partiels conservés", "Kørsel stoppet — delvise resultater beholdt";
    report_rerun_row => "Re-run this row", "Relancer cette ligne", "Kør denne række igen";
    report_rerun_selected => "Re-run the {n} selected rows", "Relancer les {n} lignes sélectionnées", "Kør de {n} valgte rækker igen";
    report_rerun_failed_rows => "Re-run the failed rows", "Relancer les lignes en échec", "Kør de fejlede rækker igen";
    report_select_row => "Select this row", "Sélectionner cette ligne", "Vælg denne række";
    report_deselect_row => "Deselect this row", "Désélectionner cette ligne", "Fravælg denne række";
    report_clear_selection => "Clear the selection", "Effacer la sélection", "Ryd markeringen";
    report_select_hint => "Ctrl-click a row to add it to the selection, Shift-click for a run of them", "Ctrl-clic sur une ligne pour l'ajouter à la sélection, Maj-clic pour une plage", "Ctrl-klik på en række for at føje den til markeringen, Shift-klik for et udsnit";
    report_rerun_no_failed => "no failed row is shown", "aucune ligne en échec n'est affichée", "der vises ingen fejlede rækker";
    report_rows_selected => "{n} row(s) selected", "{n} ligne(s) sélectionnée(s)", "{n} række(r) valgt";
    report_row_rerunning => "Re-running row…", "Relance de la ligne…", "Kører rækken igen…";
    report_rows_rerunning => "Re-running {n} rows…", "Relance de {n} lignes…", "Kører {n} rækker igen…";
    report_row_rerun_done => "Re-run finished — results updated", "Relance terminée — résultats mis à jour", "Genkørslen er færdig — resultaterne er opdateret";
    report_row_rerun_still_failing => "Re-run finished, but it failed again ({n} error(s))", "Relance terminée, mais elle a de nouveau échoué ({n} erreur(s))", "Genkørslen er færdig, men fejlede igen ({n} fejl)";
    report_rerun_unqueue => "Don't re-run when the run finishes", "Ne pas relancer à la fin de l'exécution", "Kør ikke igen, når kørslen er færdig";
    report_rerun_not_back_yet => "this row hasn't come back yet", "cette ligne n'est pas encore revenue", "denne række er ikke kommet tilbage endnu";
    report_rerun_queued_hint => "Will re-run as soon as the current re-run lands", "Sera relancée dès que la relance en cours aura abouti", "Køres igen, så snart den igangværende genkørsel er færdig";
    report_rerun_already_running => "this row is re-running now", "cette ligne est en cours de relance", "denne række køres igen nu";
    report_rerun_queued_next => "{n} row(s) will re-run next", "{n} ligne(s) seront relancées ensuite", "{n} række(r) køres igen bagefter";
    report_row_rerun_lost => "The re-run produced no matching row; the original is unchanged", "La relance n'a produit aucune ligne correspondante ; l'originale est inchangée", "Genkørslen gav ingen tilsvarende række; den oprindelige er uændret";
    report_row_rerun_blocked => "Can't re-run row:", "Impossible de relancer la ligne :", "Kan ikke køre rækken igen:";
    report_rerun_blocked_running => "wait for the current run to finish", "attendez la fin de l'exécution en cours", "vent til den nuværende kørsel er færdig";
    report_rerun_blocked_partial => "only rows of a finished run can be re-run", "seules les lignes d'une exécution terminée peuvent être relancées", "kun rækker fra en færdig kørsel kan køres igen";
    status_request_reverted => "request reverted to last saved", "requête rétablie à la dernière sauvegarde", "anmodning gendannet til sidst gemte";
    status_file_reverted => "file reverted to last saved:", "fichier rétabli à la dernière sauvegarde :", "fil gendannet til sidst gemte:";
    status_env_reverted => "reverted to last saved:", "rétabli à la dernière sauvegarde :", "gendannet til sidst gemte:";
    status_nothing_to_revert => "Nothing to revert (no saved version or no changes)", "Rien à rétablir (aucune version sauvegardée ou aucune modification)", "Intet at gendanne (ingen gemt version eller ingen ændringer)";
    status_request_no_saved_version => "This request has no saved version to revert to yet", "Cette requête n'a pas encore de version enregistrée à rétablir", "Denne anmodning har endnu ingen gemt version at gendanne til";
    report_running_indicator => "⏳ Running…", "⏳ En cours…", "⏳ Kører…";
    report_nodes_heading => "Structure", "Structure", "Struktur";
    report_nodes_hint => "a add · Enter configure · e edit line · f File · Del remove · Shift+↑/↓ move · Ctrl+Z undo · Esc source", "a ajouter · Entrée configurer · e modifier la ligne · f Fichier · Suppr retirer · Maj+↑/↓ déplacer · Ctrl+Z annuler · Échap source", "a tilføj · Enter konfigurer · e rediger linje · f Fil · Del fjern · Skift+↑/↓ flyt · Ctrl+Z fortryd · Esc kilde";
    report_nodes_parse_error => "Fix the source before editing as nodes", "Corrigez la source avant de modifier en nœuds", "Ret kilden før redigering som noder";
    report_node_begin => "Begin", "Début", "Start";
    report_node_end => "End", "Fin", "Slut";
    node_menu_title => "Add Node", "Ajouter un nœud", "Tilføj node";
    node_menu_hint => "Enter add · Esc cancel", "Entrée ajouter · Échap annuler", "Enter tilføj · Esc annuller";
    node_pick_request_title => "Choose Request", "Choisir une requête", "Vælg forespørgsel";
    node_pick_request_hint => "Enter choose · Esc cancel", "Entrée choisir · Échap annuler", "Enter vælg · Esc annuller";
    node_pick_request_none => "No requests in the bound collection", "Aucune requête dans la collection liée", "Ingen forespørgsler i den bundne samling";
    node_kind_request => "REQUEST — send a request", "REQUEST — envoyer une requête", "REQUEST — send en forespørgsel";
    node_kind_report_request => "REPORT REQUEST — send and report its fields", "REPORT REQUEST — envoyer et rapporter ses champs", "REPORT REQUEST — send og rapportér dens felter";
    node_kind_report_var => "REPORT — report a variable", "REPORT — rapporter une variable", "REPORT — rapportér en variabel";
    node_kind_report_computed => "REPORT \"…\" AS — a computed column", "REPORT \"…\" AS — une colonne calculée", "REPORT \"…\" AS — en beregnet kolonne";
    node_kind_assign => "VARIABLE — set VAR = VALUE", "VARIABLE — définir VAR = VALEUR", "VARIABLE — sæt VAR = VÆRDI";
    node_kind_for_files => "FOR … IN FILES — loop over files", "FOR … IN FILES — boucler sur des fichiers", "FOR … IN FILES — løkke over filer";
    node_kind_for_folders => "FOR … IN FOLDERS — loop over folders", "FOR … IN FOLDERS — boucler sur des dossiers", "FOR … IN FOLDERS — løkke over mapper";
    node_kind_for_envs => "FOR … IN ENVS — loop over environments", "FOR … IN ENVS — boucler sur des environnements", "FOR … IN ENVS — løkke over miljøer";
    node_kind_list => "LIST — declare a list", "LIST — déclarer une liste", "LIST — erklær en liste";
    node_mod_report => "REPORT — report a request", "REPORT — rapporter une requête", "REPORT — rapportér en forespørgsel";
    node_mod_parallel => "PARALLEL — run a loop concurrently", "PARALLEL — exécuter une boucle en parallèle", "PARALLEL — kør en løkke samtidigt";
    node_mod_with => "WITH — add a field to a report request", "WITH — ajouter un champ à une requête de rapport", "WITH — tilføj et felt til en rapportforespørgsel";
    node_mod_as => "AS — name a report column", "AS — nommer une colonne du rapport", "AS — navngiv en rapportkolonne";
    node_mod_response => "RESPONSE — capture the response body (RAW/PRETTY)", "RESPONSE — capturer le corps de la réponse (RAW/PRETTY)", "RESPONSE — indfang svarets krop (RAW/PRETTY)";
    node_mod_show => "SHOW — pick which fields to show", "SHOW — choisir les champs à afficher", "SHOW — vælg hvilke felter der vises";
    node_mod_statistics => "STATISTICS", "STATISTICS", "STATISTICS";
    node_mod_hide => "HIDE — pick which fields to hide", "HIDE — choisir les champs à masquer", "HIDE — vælg hvilke felter der skjules";
    // Why a modifier chip refuses to attach to the block under the pointer.
    // Shown as a tooltip during the drag, so the drop never fails in silence.
    mod_reject_present => "This block already has that.", "Ce bloc l'a déjà.", "Denne blok har allerede det.";
    mod_reject_report => "REPORT can only be added to a request or a SET assignment.", "REPORT ne peut être ajouté qu'à une requête ou à une affectation SET.", "REPORT kan kun tilføjes til en forespørgsel eller en SET-tildeling.";
    mod_reject_parallel => "PARALLEL can only be added to a FOR loop.", "PARALLEL ne peut être ajouté qu'à une boucle FOR.", "PARALLEL kan kun tilføjes til en FOR-løkke.";
    mod_reject_with => "WITH can only be added to a reported request (add REPORT first).", "WITH ne peut être ajouté qu'à une requête rapportée (ajoutez d'abord REPORT).", "WITH kan kun tilføjes til en rapporteret forespørgsel (tilføj REPORT først).";
    mod_reject_as => "AS can only name a reported request or a single reported variable.", "AS ne peut nommer qu'une requête rapportée ou une seule variable rapportée.", "AS kan kun navngive en rapporteret forespørgsel eller én rapporteret variabel.";
    mod_reject_with_field => "A WITH field only takes STATISTICS — its other clauses are set in the field editor.", "Un champ WITH n'accepte que STATISTICS — ses autres clauses se règlent dans l'éditeur de champ.", "Et WITH-felt tager kun STATISTICS — dets øvrige klausuler sættes i felteditoren.";
    mod_reject_statistics => "STATISTICS summarises a named column — drop it on a REPORT … AS … or a computed column", "STATISTICS résume une colonne nommée — déposez-le sur un REPORT … AS … ou une colonne calculée", "STATISTICS opsummerer en navngivet kolonne — slip den på et REPORT … AS … eller en beregnet kolonne";
    mod_reject_request_only => "This can only be added to a reported request (add REPORT first).", "Ceci ne peut être ajouté qu'à une requête rapportée (ajoutez d'abord REPORT).", "Dette kan kun tilføjes til en rapporteret forespørgsel (tilføj REPORT først).";
    mod_reject_compare_only => "This can only be added to a FOR … IN ENVS comparison loop.", "Ceci ne peut être ajouté qu'à une boucle de comparaison FOR … IN ENVS.", "Dette kan kun tilføjes til en FOR … IN ENVS-sammenligningsløkke.";
    report_node_edit_title => "Edit Node Line", "Modifier la ligne du nœud", "Rediger nodelinje";
    report_node_edit_hint => "Enter apply · Esc cancel", "Entrée appliquer · Échap annuler", "Enter anvend · Esc annuller";
    report_node_line_invalid => "Not a valid statement", "Instruction non valide", "Ikke en gyldig sætning";
    report_node_undone => "Undid last node change", "Dernière modification de nœud annulée", "Fortrød sidste nodeændring";
    report_node_undo_empty => "Nothing to undo", "Rien à annuler", "Intet at fortryde";
    report_node_folder_pick => "Choose loop folder", "Choisir le dossier de la boucle", "Vælg løkkemappe";
    report_header_root_pick => "Choose report root folder", "Choisir le dossier racine du rapport", "Vælg rapportens rodmappe";
    report_header_baseline_pick => "Choose baseline file", "Choisir le fichier de référence", "Vælg baseline-fil";
    gui_report_reindent => "Reindent", "Réindenter", "Genindryk";
    gui_report_reindent_help => "Re-indent every line to its block depth. Only whitespace changes — comments and blank lines are kept.", "Réindenter chaque ligne selon sa profondeur de bloc. Seuls les espaces changent : les commentaires et les lignes vides sont conservés.", "Genindryk hver linje til dens blokdybde. Kun mellemrum ændres — kommentarer og tomme linjer bevares.";
    report_reformat_unsafe => "Reformatting would have changed what the report does, so nothing was changed", "Le reformatage aurait modifié le comportement du rapport ; rien n'a été changé", "Omformatering ville have ændret, hvad rapporten gør, så intet blev ændret";
    report_reformatted => "Report reindented", "Rapport réindenté", "Rapport genindrykket";
    report_already_tidy => "The report is already correctly indented", "Le rapport est déjà correctement indenté", "Rapporten er allerede korrekt indrykket";
    report_reformat_failed_prefix => "Can't reindent:", "Réindentation impossible :", "Kan ikke genindrykke:";
    report_with_add_row => "add a field…", "ajouter un champ…", "tilføj et felt…";
    report_settings_heading => "Report Settings", "Réglages du rapport", "Rapportindstillinger";
    report_setting_add_row => "add a setting…", "ajouter un réglage…", "tilføj en indstilling…";
    report_setting_no_choices => "Nothing to choose from — load an environment first, or press e to type a name", "Rien à choisir — chargez d'abord un environnement, ou appuyez sur e pour saisir un nom", "Intet at vælge imellem — indlæs først et miljø, eller tryk e for at skrive et navn";
    report_setting_menu_hint => "type to filter · Enter choose · Esc cancel", "taper pour filtrer · Entrée choisir · Échap annuler", "skriv for at filtrere · Enter vælg · Esc annuller";
    report_setting_menu_no_match => "nothing matches what you typed", "rien ne correspond à ce que vous avez tapé", "intet passer til det, du har skrevet";
    report_node_config_title => "Configure node", "Configurer le nœud", "Konfigurer node";
    // The Response pane's "assert this / capture this" palette (`a`). Built
    // from what the server actually replied, so the wording talks about the
    // response rather than about Hurl.
    probe_pick_subject_title => "Assert or capture from the response", "Vérifier ou capturer depuis la réponse", "Kontrollér eller opsaml fra svaret";
    probe_pick_header_title => "Which response header?", "Quel en-tête de réponse ?", "Hvilken svar-header?";
    probe_headers_group => "headers", "en-têtes", "headers";
    probe_headers_group_count => "{} headers — Enter to list them", "{} en-têtes — Entrée pour les afficher", "{} headers — Enter for at vise dem";
    probe_pick_verb_title => "What about it?", "Que vérifier ?", "Hvad med det?";
    probe_menu_hint => "type to filter · Enter choose · Esc cancel", "taper pour filtrer · Entrée choisir · Échap annuler", "skriv for at filtrere · Enter vælg · Esc annuller";
    probe_verb_hint => "Enter add · Esc back", "Entrée ajouter · Échap retour", "Enter tilføj · Esc tilbage";
    probe_menu_no_match => "nothing matches what you typed", "rien ne correspond à ce que vous avez tapé", "intet passer til det, du har skrevet";
    probe_verb_capture => "capture it into a variable for later requests…", "le capturer dans une variable pour les requêtes suivantes…", "opsaml det i en variabel til senere forespørgsler…";
    probe_verb_unavailable => "(not expressible in Hurl)", "(inexprimable en Hurl)", "(kan ikke udtrykkes i Hurl)";
    probe_capture_name_title => "Variable name", "Nom de la variable", "Variabelnavn";
    probe_assert_added => "Assert added:", "Vérification ajoutée :", "Kontrol tilføjet:";
    probe_status_set => "Expected status set to", "Statut attendu défini à", "Forventet status sat til";
    probe_capture_added => "Capture added:", "Capture ajoutée :", "Opsamling tilføjet:";
    probe_no_response => "Send the request first — asserts are built from a response", "Envoyez d’abord la requête — les vérifications se construisent à partir d’une réponse", "Send forespørgslen først — kontroller bygges ud fra et svar";
    probe_nothing_to_probe => "Nothing in this response can be asserted on", "Rien dans cette réponse ne peut être vérifié", "Intet i dette svar kan kontrolleres";
    probe_already_there => "That one is already on the request", "Celle-ci est déjà sur la requête", "Den er der allerede på forespørgslen";
    body_prettified => "Body formatted", "Corps mis en forme", "Brødtekst formateret";
    body_already_tidy => "The body is already formatted", "Le corps est déjà mis en forme", "Brødteksten er allerede formateret";
    body_not_json => "Only a JSON body can be formatted", "Seul un corps JSON peut être mis en forme", "Kun en JSON-brødtekst kan formateres";
    help_text_probe => "Assert/capture from the response", "Vérifier/capturer depuis la réponse", "Kontrollér/opsaml fra svaret";
    gui_probe_button => "Assert…", "Vérifier…", "Kontrollér…";
    gui_probe_button_hint => "Build an assert or a capture from this response", "Construire une vérification ou une capture depuis cette réponse", "Byg en kontrol eller opsamling ud fra dette svar";
    gui_probe_assert_this => "Assert this…", "Vérifier ceci…", "Kontrollér dette…";
    gui_probe_title => "Assert or capture from the response", "Vérifier ou capturer depuis la réponse", "Kontrollér eller opsaml fra svaret";
    gui_probe_back => "‹ Back", "‹ Retour", "‹ Tilbage";
    gui_probe_add_assert => "Add this check", "Ajouter cette vérification", "Tilføj denne kontrol";
    gui_probe_add_capture => "Add capture", "Ajouter la capture", "Tilføj opsamling";
    gui_probe_step_subject => "1. Pick a value from the response", "1. Choisissez une valeur de la réponse", "1. Vælg en værdi fra svaret";
    gui_probe_step_subject_hint => "The value you pick is highlighted in the response below.", "La valeur choisie est mise en évidence dans la réponse ci-dessous.", "Den valgte værdi fremhæves i svaret nedenfor.";
    gui_probe_step_verb => "2. Say what should be true about it", "2. Indiquez ce qui doit être vrai à son sujet", "2. Angiv hvad der skal gælde for den";
    gui_probe_step_verb_hint => "The line you pick is written to this request, and checked every time it runs.", "La ligne choisie est écrite dans cette requête et vérifiée à chaque exécution.", "Den valgte linje skrives til denne forespørgsel og kontrolleres ved hver kørsel.";
    gui_probe_step_name => "3. Name the variable", "3. Nommez la variable", "3. Navngiv variablen";
    gui_probe_step_name_hint => "A [Captures] row stores this value when the request runs. Later requests use it as a placeholder.", "Une ligne [Captures] enregistre cette valeur lors de l’exécution. Les requêtes suivantes l’utilisent comme espace réservé.", "En [Captures]-række gemmer værdien, når forespørgslen kører. Senere forespørgsler bruger den som pladsholder.";
    gui_probe_selected => "Selected", "Sélection", "Valgt";
    gui_probe_copy_value => "Copy value", "Copier la valeur", "Kopiér værdi";
    gui_probe_copy_value_hint => "Copy exactly this value from the response", "Copier exactement cette valeur de la réponse", "Kopiér præcis denne værdi fra svaret";
    gui_probe_next => "Next ›", "Suivant ›", "Næste ›";
    gui_probe_copy_this => "Copy this value", "Copier cette valeur", "Kopiér denne værdi";
    gui_probe_filter_hint => "filter by name or value", "filtrer par nom ou valeur", "filtrér efter navn eller værdi";
    gui_probe_name_required => "Name the variable before adding it.", "Nommez la variable avant de l'ajouter.", "Navngiv variablen, før du tilføjer den.";
    report_node_request_hint => "Space/←→ toggle/cycle · type alias · Enter apply · Esc cancel", "Espace/←→ bascule/défile · saisir l'alias · Entrée appliquer · Échap annuler", "Mellemrum/←→ skift · skriv alias · Enter anvend · Esc annuller";
    report_node_name_label => "Name", "Nom", "Navn";
    report_node_name_none => "pick a request", "choisir une requête", "vælg en forespørgsel";
    report_node_report_label => "Report (emit columns)", "Rapport (émettre des colonnes)", "Rapport (udsend kolonner)";
    report_node_response_label => "Response", "Réponse", "Svar";
    report_node_response_default => "default", "défaut", "standard";
    report_node_alias_label => "Alias", "Alias", "Alias";
    report_node_alias_none => "(request name)", "(nom de la requête)", "(forespørgselsnavn)";
    report_node_param_undeclared => "not declared by this request", "non déclaré par cette requête", "ikke erklæret af denne forespørgsel";
    report_node_override_target_label => "override", "remplacement", "tilsidesæt";
    report_node_override_target_none => "‹part of the request, e.g. multipart.document›", "‹partie de la requête, p. ex. multipart.document›", "‹del af forespørgslen, f.eks. multipart.document›";
    report_node_override_value_label => "=", "=", "=";
    report_node_override_value_none => "‹value, e.g. {{FILE}}›", "‹valeur, p. ex. {{FILE}}›", "‹værdi, f.eks. {{FILE}}›";
    report_node_override_add => "+ add a per-call override (Space)", "+ ajouter un remplacement pour cet appel (Espace)", "+ tilføj en tilsidesættelse for dette kald (mellemrum)";
    report_node_using_none => "this request declares no parameters — extract one in the request editor", "cette requête ne déclare aucun paramètre — extrayez-en un dans l'éditeur de requête", "denne forespørgsel erklærer ingen parametre — udtræk en i forespørgselseditoren";
    report_node_envs_title => "Configure ENVS loop", "Configurer la boucle ENVS", "Konfigurer ENVS-løkke";
    report_node_envs_hint => "←/→ pick · Space toggle · b baseline · f file · n add · x remove · Enter apply · Esc cancel", "←/→ choisir env · b référence · f fichier · n ajouter · x retirer · Entrée appliquer · Échap annuler", "←/→ vælg miljø · b basislinje · f fil · n tilføj · x fjern · Enter anvend · Esc annuller";
    report_node_envs_var_label => "Loop variable", "Variable de boucle", "Løkkevariabel";
    report_node_envs_mode_label => "Mode", "Mode", "Tilstand";
    report_node_envs_mode_plain => "Iterate", "Itérer", "Iterér";
    report_node_envs_mode_roles => "Compare", "Comparer", "Sammenlign";
    report_node_envs_baseline => "Baseline", "Référence", "Basislinje";
    report_node_envs_comparison => "Comparison", "Comparaison", "Sammenligning";
    report_node_envs_file => "FILE", "FILE", "FILE";
    report_node_envs_none => "no environments loaded — load one to pick", "aucun environnement chargé — en charger un pour choisir", "ingen miljøer indlæst — indlæs et for at vælge";
    report_node_vars_title => "Report a variable", "Rapporter une variable", "Rapportér en variabel";
    report_node_vars_hint => "Space tick · type a name/alias · Enter apply · Esc cancel", "Espace cocher · saisir un nom/alias · Entrée appliquer · Échap annuler", "Mellemrum markér · skriv et navn/alias · Enter anvend · Esc annuller";
    report_node_vars_other_label => "Other variable", "Autre variable", "Anden variabel";
    report_node_vars_none => "no variables in scope here — type one below", "aucune variable disponible ici — saisissez-en une ci-dessous", "ingen variabler i omfang her — skriv en nedenfor";
    report_node_computed_title => "Computed column", "Colonne calculée", "Beregnet kolonne";
    report_node_computed_hint => "type template/name · Space toggle stat · Enter apply · Esc cancel", "saisir modèle/nom · Espace bascule stat · Entrée appliquer · Échap annuler", "skriv skabelon/navn · Mellemrum skift statistik · Enter anvend · Esc annuller";
    report_node_computed_template_label => "Template", "Modèle", "Skabelon";
    report_node_computed_template_hint => "text with {{ vars }}", "texte avec {{ vars }}", "tekst med {{ vars }}";
    report_node_computed_name_label => "Column name", "Nom de la colonne", "Kolonnenavn";
    report_node_assign_hint => "type name/value · Enter apply · Esc cancel", "saisir nom/valeur · Entrée appliquer · Échap annuler", "skriv navn/værdi · Enter anvend · Esc annuller";
    report_node_list_hint => "type value · Space add · Del remove · Enter apply · Esc cancel", "saisir la valeur · Espace ajouter · Suppr retirer · Entrée appliquer · Échap annuler", "skriv værdi · Mellemrum tilføj · Del fjern · Enter anvend · Esc annuller";
    report_node_list_add => "+ Add a value", "+ Ajouter une valeur", "+ Tilføj en værdi";
    report_node_with_add => "+ Add a WITH field", "+ Ajouter un champ WITH", "+ Tilføj et WITH-felt";
    report_node_with_title => "Configure WITH field", "Configurer le champ WITH", "Konfigurer WITH-felt";
    report_node_with_hint => "type name/query · Space toggle · Enter apply · Esc cancel", "saisir nom/requête · Espace basculer · Entrée appliquer · Échap annuler", "skriv navn/forespørgsel · Mellemrum skift · Enter anvend · Esc annullér";
    report_node_with_name_label => "Column name", "Nom de la colonne", "Kolonnenavn";
    report_node_with_query_label => "Query", "Requête", "Forespørgsel";
    report_node_with_stats_label => "STATISTICS", "STATISTICS", "STATISTICS";
    report_node_with_stats_toggle => "Summary statistics", "Statistiques de synthèse", "Opsummerende statistik";
    report_node_with_query_none => "whole response", "réponse entière", "hele svaret";
    report_node_clause_truth_label => "Ground truth", "Vérité terrain", "Grundsandhed";
    report_node_clause_truth_none => "not scored", "non évalué", "ikke vurderet";
    report_node_clause_detail_toggle => "Detail only (drill-down)", "Détail seulement (volet)", "Kun detalje (udfoldning)";
    report_node_clause_image_toggle => "Show as a picture", "Afficher comme image", "Vis som billede";
    report_node_clause_fit => "Fit to the cell", "Ajuster à la cellule", "Tilpas til cellen";
    report_node_clause_height => "Height (px)", "Hauteur (px)", "Højde (px)";
    report_node_clause_width => "Width (px)", "Largeur (px)", "Bredde (px)";
    report_node_clause_size_auto => "auto", "auto", "auto";
    report_node_parallel_degree_label => "Max at once", "Maximum simultané", "Maks. samtidige";
    report_node_parallel_degree_none => "no limit", "sans limite", "ingen grænse";
    report_node_baseline_show_label => "SHOW from baseline", "SHOW depuis la référence", "SHOW fra reference";
    report_node_parallel_label => "Run PARALLEL", "Exécuter en PARALLÈLE", "Kør PARALLELT";
    checkbox_checked => "[x]", "[x]", "[x]";
    checkbox_unchecked => "[ ]", "[ ]", "[ ]";
    report_node_files_title => "Configure FILES loop", "Configurer la boucle FILES", "Konfigurer FILES-løkke";
    report_node_folders_title => "Configure FOLDERS loop", "Configurer la boucle FOLDERS", "Konfigurer FOLDERS-løkke";
    report_node_files_hint => "Space folder/parallel · type var/match/limit · Enter apply · Esc cancel", "Espace dossier/parallèle · saisir var/match · Entrée appliquer · Échap annuler", "Mellemrum mappe/parallel · skriv var/match · Enter anvend · Esc annuller";
    report_node_files_var_label => "Loop variable", "Variable de boucle", "Løkkevariabel";
    report_node_files_folder_label => "Folder", "Dossier", "Mappe";
    report_node_files_match_label => "Match (glob)", "Filtre (glob)", "Match (glob)";
    report_node_files_none => "no folder chosen — Space to pick", "aucun dossier choisi — Espace pour choisir", "ingen mappe valgt — Mellemrum for at vælge";

    // ── GUI front-end strings ────────────────────────────────────────────────
    // Clean (mnemonic-free) labels for the graphical client. The terminal UI's
    // rows above embed `(X)` keyboard-mnemonic hints, so the GUI needs its own
    // wording; kept here so all three languages stay in one table.
    gui_untitled => "Untitled", "Sans titre", "Uden titel";
    gui_new_collection => "New collection", "Nouvelle collection", "Ny samling";
    gui_env_label => "Env:", "Env\u{a0}:", "Miljø:";
    gui_theme_status_label => "Theme:", "Thème\u{a0}:", "Tema:";
    gui_none_dash => "—", "—", "—";
    // Editor sections.
    gui_sec_params => "Params", "Paramètres", "Parametre";
    gui_sec_headers => "Headers", "En-têtes", "Headere";
    gui_sec_body => "Body", "Corps", "Body";
    gui_sec_auth => "Auth", "Auth", "Auth";
    gui_sec_cookies => "Cookies", "Cookies", "Cookies";
    gui_sec_options => "Options", "Options", "Indstillinger";
    gui_sec_asserts => "Asserts", "Assertions", "Assertioner";
    gui_sec_generated => "Generated", "Généré", "Genereret";
    gui_sec_captures => "Captures", "Captures", "Optagelser";
    gui_sec_code => "Raw Request", "Requête brute", "Rå anmodning";
    // The two representations the Raw Request view can show. Both are format
    // names rather than words, so they read the same in every language.
    gui_code_repr_json => "JSON", "JSON", "JSON";
    gui_code_repr_hurl => "Hurl", "Hurl", "Hurl";
    gui_code_parse_error => "Invalid request text — edits not applied.", "Texte de requête invalide — modifications non appliquées.", "Ugyldig anmodningstekst — ændringer ikke anvendt.";
    gui_query_parameters => "Query parameters", "Paramètres de requête", "Forespørgselsparametre";
    body_form_conflict_status => "✖ Not sent — a raw body and form fields can't both be sent:", "✖ Non envoyé — un corps brut et des champs de formulaire ne peuvent pas être envoyés ensemble :", "✖ Ikke sendt — en rå brødtekst og formularfelter kan ikke sendes sammen:";
    body_form_conflict_hint => "✖ A raw body and form fields can't both be sent — remove one", "✖ Un corps brut et des champs de formulaire ne peuvent pas être envoyés ensemble — supprimez-en un", "✖ En rå brødtekst og formularfelter kan ikke sendes sammen — fjern det ene";
    // Hurl reads a variable name as far as the first character outside
    // `A-Z a-z 0-9 _ -` and silently ignores the rest, so `{{ api.key }}` is
    // sent as the value of `api`. Named as "sent as" because the point the user
    // has to grasp is that the text is not what goes on the wire.
    truncated_placeholder_status => "✖ Not sent — Hurl reads only part of these variable names:", "✖ Non envoyé — Hurl ne lit qu'une partie de ces noms de variables :", "✖ Ikke sendt — Hurl læser kun en del af disse variabelnavne:";
    truncated_placeholder_hint => "Hurl variable names allow only letters, digits, _ and -", "Les noms de variables Hurl n'acceptent que lettres, chiffres, _ et -", "Hurl-variabelnavne tillader kun bogstaver, cifre, _ og -";
    // The `# [Gen]` block. Each message names the row it belongs to, because a
    // request may declare several and "one of them is wrong" is not a report.
    gen_status => "⚠ Generated values not set:", "⚠ Valeurs générées non définies :", "⚠ Genererede værdier ikke angivet:";
    gen_err_empty => "{row}: needs an expression", "{row} : nécessite une expression", "{row}: mangler et udtryk";
    gen_err_syntax => "{row}: can't read the expression ({detail})", "{row} : expression illisible ({detail})", "{row}: kan ikke læse udtrykket ({detail})";
    gen_err_no_request => "{row}: {function} reads the request being sent, and there isn't one here", "{row} : {function} lit la requête envoyée, or il n'y en a pas ici", "{row}: {function} læser anmodningen, der sendes, og her er ingen";
    gen_err_unknown => "{row}: there is no function called {function}", "{row} : la fonction {function} n'existe pas", "{row}: der findes ingen funktion ved navn {function}";
    gen_err_arity => "{row}: {function} takes {expected} arguments, not {got}", "{row} : {function} prend {expected} arguments, pas {got}", "{row}: {function} tager {expected} argumenter, ikke {got}";
    gen_err_argument => "{row}: {function} can't use that argument ({detail})", "{row} : {function} ne peut pas utiliser cet argument ({detail})", "{row}: {function} kan ikke bruge det argument ({detail})";
    gen_err_undefined => "{row}: nothing defines {reference}", "{row} : rien ne définit {reference}", "{row}: intet definerer {reference}";
    gen_err_failed_dep => "{row}: {reference} above it could not be worked out", "{row} : {reference} au-dessus n'a pas pu être calculé", "{row}: {reference} ovenover kunne ikke beregnes";
    gen_err_cascade_one => "1 further row below it could not be worked out either", "1 ligne supplémentaire en dessous n'a pas pu être calculée non plus", "1 yderligere række nedenunder kunne heller ikke beregnes";
    gen_err_cascade => "{n} further rows below it could not be worked out either", "{n} lignes supplémentaires en dessous n'ont pas pu être calculées non plus", "{n} yderligere rækker nedenunder kunne heller ikke beregnes";
    gen_err_name_missing => "A generated row has an expression but no name — nothing can ask for its value", "Une ligne générée a une expression mais pas de nom — rien ne peut demander sa valeur", "En genereret række har et udtryk, men intet navn — intet kan bede om dens værdi";
    gen_err_name_invalid => "{row}: a name can only use letters, digits, _ and -", "{row} : un nom ne peut contenir que des lettres, des chiffres, _ et -", "{row}: et navn må kun bruge bogstaver, tal, _ og -";
    gen_err_name_duplicate => "{row}: two rows are named this; only the first is used", "{row} : deux lignes portent ce nom ; seule la première est utilisée", "{row}: to rækker hedder dette; kun den første bruges";
    gen_err_cycle => "{row}: refers to itself, or to a row below it", "{row} : se référence lui-même, ou une ligne en dessous", "{row}: refererer til sig selv eller til en række nedenunder";
    // A batch run has one shared variable set, so two requests that each
    // compute `nonce` get one value between them. Worth naming the row rather
    // than the requests: the user knows where their own `nonce` rows are, and
    // the two titles would make the line twice as long.
    gen_collision => "⚠ Both requests compute {name} — in one batch the later one runs under a numbered name so each keeps its own value", "⚠ Les deux requêtes calculent {name} — dans un même lot la suivante s'exécute sous un nom numéroté afin que chacune garde sa propre valeur", "⚠ Begge anmodninger beregner {name} — i én batch kører den senere under et nummereret navn, så hver beholder sin egen værdi";
    cli_gen_renamed => "{title} computes {name}, which an earlier request already computes: running it as {new} so each keeps its own value", "{title} calcule {name}, que calcule déjà une requête précédente : exécution sous {new} afin que chacune garde sa propre valeur", "{title} beregner {name}, som en tidligere anmodning allerede beregner: kører den som {new}, så hver beholder sin egen værdi";
    gen_shadow => "⚠ {name} is set by the environment — in one batch the generated value is not used", "⚠ {name} est défini par l'environnement — dans un même lot la valeur générée n'est pas utilisée", "⚠ {name} er sat af miljøet — i én batch bruges den genererede værdi ikke";
    cli_gen_shadow => "{name} is set by the environment: in --batch the generated value is not used (drop --batch to let it override from its request on)", "{name} est défini par l'environnement : avec --batch la valeur générée n'est pas utilisée (retirez --batch pour qu'elle prenne effet à partir de sa requête)", "{name} er sat af miljøet: med --batch bruges den genererede værdi ikke (fjern --batch for at lade den tage over fra sin anmodning)";
    gui_body_conflict_headline => "This request has both a raw body and form fields", "Cette requête a à la fois un corps brut et des champs de formulaire", "Denne anmodning har både en rå brødtekst og formularfelter";
    gui_body_conflict_detail => "Only the body would be sent, labelled as a form — every form field would be dropped. Remove one of them.", "Seul le corps serait envoyé, étiqueté comme un formulaire — tous les champs de formulaire seraient perdus. Supprimez l'un des deux.", "Kun brødteksten ville blive sendt, mærket som en formular — alle formularfelter ville gå tabt. Fjern det ene af dem.";
    gui_body_conflict_clear => "Remove the raw body", "Supprimer le corps brut", "Fjern den rå brødtekst";
    body_notes_stale_hint => "✎ Notes here no longer match this body — Ctrl+B to keep or drop them", "✎ Les notes ici ne correspondent plus à ce corps — Ctrl+B pour les garder ou les supprimer", "✎ Noterne her passer ikke længere til denne brødtekst — Ctrl+B for at beholde eller fjerne dem";
    notes_stale_title => "These notes no longer describe this body", "Ces notes ne décrivent plus ce corps", "Disse noter beskriver ikke længere denne brødtekst";
    notes_stale_adopt => "Use the notes as the body", "Utiliser les notes comme corps", "Brug noterne som brødtekst";
    notes_stale_adopt_blocked => "Use the notes as the body (they no longer read as JSON)", "Utiliser les notes comme corps (elles ne sont plus du JSON)", "Brug noterne som brødtekst (de kan ikke længere læses som JSON)";
    notes_stale_discard => "Delete the notes, keep the body", "Supprimer les notes, garder le corps", "Slet noterne, behold brødteksten";
    notes_stale_cancel => "Leave them alone", "Ne rien changer", "Lad dem være";
    notes_adopted => "The notes are the body again", "Les notes sont de nouveau le corps", "Noterne er brødteksten igen";
    notes_discarded => "Notes deleted", "Notes supprimées", "Noter slettet";
    some_requests_unreadable => "Opened, but part of the file could not be read as requests — they are kept as text, press Shift+H to repair one", "Ouvert, mais une partie du fichier n’a pas pu être lue comme des requêtes — elle est conservée telle quelle, appuyez sur Maj+H pour la réparer", "Åbnet, men en del af filen kunne ikke læses som anmodninger — den bevares som tekst, tryk Shift+H for at reparere den";
    cannot_edit_unreadable => "This request was never read from the file, so there are no fields to edit — press Shift+H to repair its Hurl text", "Cette requête n’a jamais été lue depuis le fichier, il n’y a donc aucun champ à modifier — appuyez sur Maj+H pour réparer son texte Hurl", "Denne anmodning blev aldrig læst fra filen, så der er ingen felter at redigere — tryk Shift+H for at reparere dens Hurl-tekst";
    entry_unreadable => "unreadable", "illisible", "ulæselig";
    notes_applied_from_raw => "Your edit to the notes became the body", "Votre modification des notes est devenue le corps", "Din ændring af noterne blev til brødteksten";
    notes_kept_body_won => "The body and its notes were both edited — the body was used, the notes kept", "Le corps et ses notes ont été modifiés tous les deux — le corps a été utilisé, les notes conservées", "Både brødteksten og dens noter blev ændret — brødteksten blev brugt, noterne beholdt";
    gui_notes_stale_headline => "These notes no longer describe this body", "Ces notes ne décrivent plus ce corps", "Disse noter beskriver ikke længere denne brødtekst";
    gui_notes_stale_detail => "The body was edited without them, so they have been kept as plain comments rather than thrown away. Take them back as the body, or delete them.", "Le corps a été modifié sans elles\u{a0}; elles ont donc été conservées comme simples commentaires plutôt que supprimées. Reprenez-les comme corps, ou supprimez-les.", "Brødteksten blev redigeret uden dem, så de er bevaret som almindelige kommentarer i stedet for at blive smidt væk. Tag dem tilbage som brødtekst, eller slet dem.";
    gui_body_mode_raw => "Raw body", "Corps brut", "Rå brødtekst";
    gui_body_mode_form => "Form fields", "Champs de formulaire", "Formularfelter";
    gui_raw_body_hint => "Raw request body (JSON, text, …)", "Corps brut de la requête (JSON, texte, …)", "Rå anmodningstekst (JSON, tekst, …)";
    gui_basic_auth => "Basic authentication", "Authentification basique", "Basisgodkendelse";
    gui_username => "Username", "Nom d'utilisateur", "Brugernavn";
    gui_password => "Password", "Mot de passe", "Adgangskode";
    gui_per_request_options => "Per-request Hurl options (e.g. retry: 3, insecure: true)", "Options Hurl par requête (p. ex. retry: 3, insecure: true)", "Hurl-indstillinger pr. anmodning (f.eks. retry: 3, insecure: true)";
    gui_options_parameters => "Parameters: {} — a report can steer these with USING(…); the value here is the default when nothing does.", "Paramètres\u{a0}: {} — un rapport peut les piloter avec USING(…)\u{a0}; la valeur ici est celle par défaut.", "Parametre: {} — en rapport kan styre disse med USING(…); værdien her er standardværdien, når intet gør det.";
    gui_options_declare_parameter => "Add 'variable: NAME=value' to declare a parameter: the request keeps working on its own with that value, and a report can steer it by name.", "Ajoutez «\u{a0}variable\u{a0}: NOM=valeur\u{a0}» pour déclarer un paramètre\u{a0}: la requête continue de fonctionner seule avec cette valeur, et un rapport peut la piloter par son nom.", "Tilføj 'variable: NAVN=værdi' for at erklære en parameter: forespørgslen virker fortsat alene med den værdi, og en rapport kan styre den ved navn.";
    gui_response_assertions => "Response assertions (Hurl expressions)", "Assertions de réponse (expressions Hurl)", "Svar-assertioner (Hurl-udtryk)";
    gui_expected_status => "Expected status", "Statut attendu", "Forventet status";
    // One line each for the generator functions, shown under the completion
    // list for the highlighted row. A signature says how to *call* a function
    // and nothing about what it does, which is the half a user reaching for
    // `hmac_sha256_b64` already knows. Kept beside each other, and looked up by
    // `Strings::gen_description`, whose match a test holds to the function
    // table so a function added there cannot arrive undescribed.
    gen_desc_timestamp => "Unix time in seconds, optionally offset.", "Temps Unix en secondes, avec décalage facultatif.", "Unix-tid i sekunder, eventuelt forskudt.";
    gen_desc_timestamp_ms => "Unix time in milliseconds.", "Temps Unix en millisecondes.", "Unix-tid i millisekunder.";
    gen_desc_iso8601 => "The current UTC time, ISO 8601.", "L'heure UTC courante, ISO 8601.", "Den aktuelle UTC-tid, ISO 8601.";
    gen_desc_date => "The current UTC time, in a strftime format.", "L'heure UTC courante, au format strftime.", "Den aktuelle UTC-tid i et strftime-format.";
    gen_desc_uuid => "A random UUID (version 4).", "Un UUID aléatoire (version 4).", "Et tilfældigt UUID (version 4).";
    gen_desc_counter => "Counts up from 1, one count per name.", "Compte à partir de 1, un compteur par nom.", "Tæller op fra 1, én tæller pr. navn.";
    gen_desc_random_int => "A random whole number between the two.", "Un entier aléatoire entre les deux bornes.", "Et tilfældigt heltal mellem de to.";
    gen_desc_random_hex => "Random hex digits, that many characters.", "Des chiffres hexadécimaux aléatoires, autant de caractères.", "Tilfældige hex-cifre, så mange tegn.";
    gen_desc_random_alnum => "Random letters and digits, that many characters.", "Des lettres et des chiffres aléatoires, autant de caractères.", "Tilfældige bogstaver og tal, så mange tegn.";
    gen_desc_random_base64 => "That many random bytes, base64-encoded.", "Autant d'octets aléatoires, encodés en base64.", "Så mange tilfældige bytes, base64-kodet.";
    gen_desc_base64 => "Base64-encodes the text.", "Encode le texte en base64.", "Base64-koder teksten.";
    gen_desc_base64_file => "Reads a file and base64-encodes its bytes. Relative paths start at the collection folder.", "Lit un fichier et encode ses octets en base64. Les chemins relatifs partent du dossier de la collection.", "Læser en fil og base64-koder dens bytes. Relative stier starter i samlingens mappe.";
    gen_desc_base64url => "Base64-encodes the text, URL-safe alphabet.", "Encode le texte en base64, alphabet compatible URL.", "Base64-koder teksten med URL-sikkert alfabet.";
    gen_desc_base64_decode => "Decodes base64 back to text.", "Décode du base64 en texte.", "Afkoder base64 tilbage til tekst.";
    gen_desc_hex => "The text's bytes as hex digits.", "Les octets du texte en hexadécimal.", "Tekstens bytes som hex-cifre.";
    gen_desc_urlencode => "Percent-encodes the text for a URL.", "Encode le texte en pourcentage pour une URL.", "Procent-koder teksten til en URL.";
    gen_desc_urldecode => "Decodes percent-encoding back to text.", "Décode l'encodage en pourcentage.", "Afkoder procent-kodning tilbage til tekst.";
    gen_desc_json_string => "Quotes and escapes the text as JSON.", "Met le texte entre guillemets et l'échappe en JSON.", "Sætter teksten i anførselstegn og escaper den som JSON.";
    gen_desc_jsonpath => "Reads one value out of the JSON text at the given JSONPath.", "Lit une valeur dans le texte JSON au chemin JSONPath indiqué.", "Læser én værdi ud af JSON-teksten på den angivne JSONPath.";
    gen_desc_md5 => "MD5 digest of the text, in hex.", "Empreinte MD5 du texte, en hexadécimal.", "MD5-hash af teksten, i hex.";
    gen_desc_md5_b64 => "MD5 digest of the text, base64-encoded.", "Empreinte MD5 du texte, encodée en base64.", "MD5-hash af teksten, base64-kodet.";
    gen_desc_sha1 => "SHA-1 digest of the text, in hex.", "Empreinte SHA-1 du texte, en hexadécimal.", "SHA-1-hash af teksten, i hex.";
    gen_desc_sha1_b64 => "SHA-1 digest of the text, base64-encoded.", "Empreinte SHA-1 du texte, encodée en base64.", "SHA-1-hash af teksten, base64-kodet.";
    gen_desc_sha256 => "SHA-256 digest of the text, in hex.", "Empreinte SHA-256 du texte, en hexadécimal.", "SHA-256-hash af teksten, i hex.";
    gen_desc_sha256_b64 => "SHA-256 digest of the text, base64-encoded.", "Empreinte SHA-256 du texte, encodée en base64.", "SHA-256-hash af teksten, base64-kodet.";
    gen_desc_sha512 => "SHA-512 digest of the text, in hex.", "Empreinte SHA-512 du texte, en hexadécimal.", "SHA-512-hash af teksten, i hex.";
    gen_desc_sha512_b64 => "SHA-512 digest of the text, base64-encoded.", "Empreinte SHA-512 du texte, encodée en base64.", "SHA-512-hash af teksten, base64-kodet.";
    gen_desc_hmac_sha1 => "HMAC-SHA1 of the message with the key, in hex.", "HMAC-SHA1 du message avec la clé, en hexadécimal.", "HMAC-SHA1 af beskeden med nøglen, i hex.";
    gen_desc_hmac_sha1_b64 => "HMAC-SHA1 of the message with the key, base64-encoded.", "HMAC-SHA1 du message avec la clé, encodé en base64.", "HMAC-SHA1 af beskeden med nøglen, base64-kodet.";
    gen_desc_hmac_sha256 => "HMAC-SHA256 of the message with the key, in hex.", "HMAC-SHA256 du message avec la clé, en hexadécimal.", "HMAC-SHA256 af beskeden med nøglen, i hex.";
    gen_desc_hmac_sha256_b64 => "HMAC-SHA256 of the message with the key, base64-encoded.", "HMAC-SHA256 du message avec la clé, encodé en base64.", "HMAC-SHA256 af beskeden med nøglen, base64-kodet.";
    gen_desc_hmac_sha512 => "HMAC-SHA512 of the message with the key, in hex.", "HMAC-SHA512 du message avec la clé, en hexadécimal.", "HMAC-SHA512 af beskeden med nøglen, i hex.";
    gen_desc_hmac_sha512_b64 => "HMAC-SHA512 of the message with the key, base64-encoded.", "HMAC-SHA512 du message avec la clé, encodé en base64.", "HMAC-SHA512 af beskeden med nøglen, base64-kodet.";
    gen_desc_concat => "Joins its arguments into one string.", "Concatène ses arguments en une seule chaîne.", "Sammenføjer argumenterne til én streng.";
    gen_desc_upper => "Upper-cases the text.", "Met le texte en majuscules.", "Gør teksten til store bogstaver.";
    gen_desc_lower => "Lower-cases the text.", "Met le texte en minuscules.", "Gør teksten til små bogstaver.";
    gen_desc_trim => "Removes whitespace from both ends.", "Supprime les espaces aux deux extrémités.", "Fjerner mellemrum i begge ender.";
    gen_desc_method => "The request's method, in capitals.", "La méthode de la requête, en majuscules.", "Anmodningens metode med store bogstaver.";
    gen_desc_url => "The request's full URL, with its variables filled in.", "L'URL complète de la requête, variables remplacées.", "Anmodningens fulde URL med variabler indsat.";
    gen_desc_path => "The path part of the request's URL.", "La partie chemin de l'URL de la requête.", "Stidelen af anmodningens URL.";
    gen_desc_query => "The query string of the request's URL, without the question mark.", "La chaîne de requête de l'URL, sans le point d'interrogation.", "Forespørgselsstrengen i anmodningens URL, uden spørgsmålstegn.";
    gen_desc_header => "The named header of this request, or empty if it has none.", "L'en-tête nommé de cette requête, ou vide s'il n'y en a pas.", "Den navngivne header i denne anmodning, eller tom hvis den ikke findes.";
    gen_desc_body => "This request's body, with its variables filled in.", "Le corps de cette requête, variables remplacées.", "Denne anmodnings brødtekst med variabler indsat.";
    gen_desc_request_name => "This request's name.", "Le nom de cette requête.", "Denne anmodnings navn.";
    gen_desc_md5_b64url => "MD5, as URL-safe Base64 without padding.", "MD5, en Base64 URL sans remplissage.", "MD5 som URL-sikker Base64 uden udfyldning.";
    gen_desc_sha1_b64url => "SHA-1, as URL-safe Base64 without padding.", "SHA-1, en Base64 URL sans remplissage.", "SHA-1 som URL-sikker Base64 uden udfyldning.";
    gen_desc_sha256_b64url => "SHA-256, as URL-safe Base64 without padding — the encoding a JWT uses.", "SHA-256, en Base64 URL sans remplissage — l'encodage des JWT.", "SHA-256 som URL-sikker Base64 uden udfyldning — den kodning en JWT bruger.";
    gen_desc_sha512_b64url => "SHA-512, as URL-safe Base64 without padding.", "SHA-512, en Base64 URL sans remplissage.", "SHA-512 som URL-sikker Base64 uden udfyldning.";
    gen_desc_hmac_sha1_b64url => "HMAC-SHA-1, as URL-safe Base64 without padding.", "HMAC-SHA-1, en Base64 URL sans remplissage.", "HMAC-SHA-1 som URL-sikker Base64 uden udfyldning.";
    gen_desc_hmac_sha256_b64url => "HMAC-SHA-256, as URL-safe Base64 without padding — a JWT's signature.", "HMAC-SHA-256, en Base64 URL sans remplissage — la signature d'un JWT.", "HMAC-SHA-256 som URL-sikker Base64 uden udfyldning — en JWT-signatur.";
    gen_desc_hmac_sha512_b64url => "HMAC-SHA-512, as URL-safe Base64 without padding.", "HMAC-SHA-512, en Base64 URL sans remplissage.", "HMAC-SHA-512 som URL-sikker Base64 uden udfyldning.";
    gen_desc_split => "The nth piece of the text, split on the separator; negative counts from the end.", "La n-ième partie du texte, découpé sur le séparateur\u{a0}; négatif compte depuis la fin.", "Den n'te del af teksten, delt ved separatoren; negativ tæller fra enden.";
    gen_desc_regex => "The first capture group the pattern matches, or the whole match.", "Le premier groupe capturé par le motif, ou la correspondance entière.", "Den første indfangede gruppe i mønsteret, eller hele match'et.";
    gui_generated_var_note => "A variable this expression can read", "Une variable que cette expression peut lire", "En variabel som dette udtryk kan læse";
    gui_generated_expr_hint => "Type to search functions, or Ctrl+Space to list them all", "Tapez pour chercher une fonction, ou Ctrl+Espace pour les lister toutes", "Skriv for at søge efter funktioner, eller Ctrl+Mellemrum for at vise dem alle";
    gui_generated_bad_name => "This name isn't a valid variable, so the row is dropped when you save", "Ce nom n'est pas une variable valide ; la ligne est supprimée à l'enregistrement", "Dette navn er ikke en gyldig variabel, så rækken fjernes når du gemmer";
    gui_generated_faults => "This block won't run as written:", "Ce bloc ne s'exécutera pas tel quel :", "Denne blok kører ikke som skrevet:";
    gui_generated_help => "Values worked out fresh each time the request is sent, used as {{ name }}", "Valeurs générées à chaque envoi de la requête, utilisées comme {{ name }}", "Værdier der genereres hver gang anmodningen sendes, brugt som {{ name }}";
    gui_captures_help => "Capture values from the response for later requests", "Capturer des valeurs de la réponse pour des requêtes ultérieures", "Fang værdier fra svaret til senere anmodninger";
    gui_add_assert => "+ Add assert", "+ Ajouter une assertion", "+ Tilføj assertion";
    gui_add_field => "+ Add field", "+ Ajouter un champ", "+ Tilføj felt";
    gui_base64_prefix => "base64 prefix", "préfixe base64", "base64-præfiks";
    gui_no_requests_editor => "This collection has no requests.", "Cette collection ne contient aucune requête.", "Denne samling har ingen anmodninger.";
    gui_new_request => "New request", "Nouvelle requête", "Ny anmodning";
    gui_new_request_btn => "New request", "Nouvelle requête", "Ny anmodning";
    gui_send => "Send", "Envoyer", "Send";
    gui_kind_text => "Text", "Texte", "Tekst";
    gui_kind_file => "File", "Fichier", "Fil";
    gui_kind_base64 => "Base64", "Base64", "Base64";
    // Field hints.
    gui_hint_key => "key", "clé", "nøgle";
    gui_hint_value => "value", "valeur", "værdi";
    gui_hint_header => "Header", "En-tête", "Header";
    gui_bad_key_warning => "Hurl can't carry this character in a name — the whole collection would fail to load. This row won't be sent until it's renamed.", "Hurl ne peut pas porter ce caractère dans un nom — toute la collection ne se chargerait plus. Cette ligne ne sera pas envoyée tant qu'elle n'est pas renommée.", "Hurl kan ikke bære dette tegn i et navn — hele samlingen ville ikke kunne indlæses. Denne række sendes ikke, før den omdøbes.";
    gui_bad_value_warning => "Value contains unsupported character '{char}' (line break, tab or backslash). This row won't be sent until it's removed.", "La valeur contient le caractère non pris en charge « {char} » (saut de ligne, tabulation ou barre oblique inverse). Cette ligne ne sera pas envoyée tant qu'il n'est pas supprimé.", "Værdien indeholder det ikke-understøttede tegn '{char}' (linjeskift, tabulator eller omvendt skråstreg). Denne række sendes ikke, før tegnet fjernes.";
    gui_hint_name => "name", "nom", "navn";
    gui_hint_query => "query", "requête", "forespørgsel";
    gui_hint_description => "note", "note", "note";
    gui_hint_option => "option", "option", "indstilling";
    gui_suggest_no_matches => "No matching names", "Aucun nom correspondant", "Ingen matchende navne";
    gui_hint_field => "field", "champ", "felt";
    // Example-shaped hints. The URL and the Hurl assertion are literal syntax
    // (a URL, a Hurl expression), so they stay identical across languages;
    // only the file-path placeholder has words to translate.
    gui_hint_url => "https://api.example.com/path", "https://api.example.com/path", "https://api.example.com/path";
    gui_hint_assert => "jsonpath \"$.status\" == \"ok\"", "jsonpath \"$.status\" == \"ok\"", "jsonpath \"$.status\" == \"ok\"";
    gui_hint_file_path => "/path/to/file", "/chemin/vers/fichier", "/sti/til/fil";
    gui_hint_key_upper => "KEY", "CLÉ", "NØGLE";
    // Response viewer.
    gui_error => "Error", "Erreur", "Fejl";
    gui_no_response_yet => "No response yet", "Aucune réponse", "Intet svar endnu";
    gui_no_http_response => "No HTTP response available.", "Aucune réponse HTTP disponible.", "Intet HTTP-svar tilgængeligt.";
    gui_last_received_response => "Showing the last HTTP response received.", "Affichage de la dernière réponse HTTP reçue.", "Viser det senest modtagne HTTP-svar.";
    gui_copy_error => "Copy error", "Copier l'erreur", "Kopiér fejl";
    gui_copy_error_hint => "Copy the full diagnostic. It may contain sensitive information; review before sharing.", "Copier le diagnostic complet. Il peut contenir des informations sensibles ; vérifiez avant de le partager.", "Kopiér hele fejlbeskrivelsen. Den kan indeholde følsomme oplysninger; gennemgå den før deling.";
    gui_copy => "Copy", "Copier", "Kopiér";
    gui_copy_as_curl => "Copy as cURL", "Copier en cURL", "Kopiér som cURL";
    gui_copy_as_curl_hint => "Copy a POSIX-shell command without sending. Includes resolved credentials; computed values are generated now. Hurl assertions and captures are not included.", "Copier une commande pour un shell POSIX sans envoyer la requête. Inclut les identifiants résolus ; les valeurs calculées sont générées maintenant. Les assertions et captures Hurl ne sont pas incluses.", "Kopiér en POSIX-shellkommando uden at sende. Indeholder indlæste legitimationsoplysninger; beregnede værdier genereres nu. Hurl-kontroller og optagelser medtages ikke.";
    gui_curl_unsupported => "Cannot copy as cURL: '{}' is not supported by the exporter.", "Impossible de copier en cURL : « {} » n'est pas pris en charge par l'exportateur.", "Kan ikke kopiere som cURL: '{}' understøttes ikke af eksportøren.";
    gui_curl_invalid_request => "Cannot copy as cURL: fix the invalid request fields or conflicting body and form fields first.", "Impossible de copier en cURL : corrigez les champs invalides ou le conflit entre corps et formulaire.", "Kan ikke kopiere som cURL: ret først ugyldige felter eller konflikten mellem brødtekst og formularfelter.";
    gui_curl_unresolved => "Cannot copy as cURL: unresolved variables: {}.", "Impossible de copier en cURL : variables non résolues : {}.", "Kan ikke kopiere som cURL: uafklarede variabler: {}.";
    gui_curl_expression => "Hurl expression", "expression Hurl", "Hurl-udtryk";
    gui_curl_path => "non-UTF-8 file path", "chemin de fichier non UTF-8", "filsti uden UTF-8";
    gui_curl_head_body => "HEAD with a body", "HEAD avec un corps", "HEAD med brødtekst";
    gui_curl_form_name => "multipart field name containing =, ; or double quotes", "nom de champ multipart contenant =, ; ou des guillemets doubles", "multipart-feltnavn med =, ; eller dobbelte anførselstegn";
    gui_curl_nul => "NUL in text body", "caractère NUL dans le corps texte", "NUL i brødtekst";
    gui_copy_body => "Copy body", "Copier le corps", "Kopiér brødtekst";
    gui_compact => "Compact", "Compact", "Kompakt";
    gui_reveal => "Reveal", "Révéler", "Vis";
    gui_reveal_hint => "Show captured values in the clear (copying always yields the real value)", "Afficher les valeurs capturées en clair (la copie renvoie toujours la vraie valeur)", "Vis opfangede værdier i klartekst (kopiering giver altid den rigtige værdi)";
    gui_no_captures => "This request captured nothing.", "Cette requête n'a rien capturé.", "Denne anmodning opfangede intet.";
    gui_captures_heading => "Captures", "Captures", "Optagelser";
    gui_captures_heading_hint => "Values captured from responses, shared by every request on this tab. Not saved with the environment.", "Valeurs capturées depuis les réponses, partagées par toutes les requêtes de cet onglet. Non enregistrées avec l'environnement.", "Værdier opfanget fra svar, delt af alle anmodninger på denne fane. Gemmes ikke med miljøet.";
    gui_no_captures_yet => "Nothing captured yet.", "Rien de capturé pour l'instant.", "Intet opfanget endnu.";
    gui_compact_hint => "Shorten long string values to a \"head…tail\" overview (copying still yields the full body)", "Raccourcir les longues valeurs de chaîne en un aperçu « début…fin » (la copie renvoie toujours le corps complet)", "Forkort lange strengværdier til et \"start…slut\"-overblik (kopiering giver stadig hele brødteksten)";
    gui_empty_body => "(empty body)", "(corps vide)", "(tom brødtekst)";
    gui_no_headers => "(no headers)", "(aucun en-tête)", "(ingen headere)";
    gui_no_assertions => "No assertions on this request.", "Aucune assertion pour cette requête.", "Ingen assertioner på denne anmodning.";
    // Environments panel.
    gui_environments => "Environments", "Environnements", "Miljøer";
    // The panel's two tabs. The second is labelled with `vars_heading`, which
    // the terminal UI's `v` popup already uses for the same view.
    gui_env_tab_envs_hint => "The environments available, and the variables of the one you pick", "Les environnements disponibles, et les variables de celui que vous choisissez", "De tilgængelige miljøer, og variablerne i det, du vælger";
    gui_env_tab_vars_hint => "Everything a request on this tab will substitute: this tab's environment, overridden by whatever responses have captured", "Tout ce qu'une requête de cet onglet remplacera : l'environnement de cet onglet, remplacé par ce que les réponses ont capturé", "Alt, som en anmodning på denne fane vil indsætte: fanens miljø, overskrevet af det, svarene har opfanget";
    gui_env_group_hint => "The variables of the environment bound to this tab. A capture of the same name wins over these.", "Les variables de l'environnement lié à cet onglet. Une capture du même nom l'emporte sur celles-ci.", "Variablerne i miljøet, der er bundet til denne fane. En optagelse med samme navn vinder over disse.";
    gui_load_ellipsis => "Load…", "Charger…", "Indlæs…";
    gui_load_vars_tooltip => "Load a .vars file", "Charger un fichier .vars", "Indlæs en .vars-fil";
    gui_new_environment => "New environment", "Nouvel environnement", "Nyt miljø";
    gui_no_environments => "No environments. Load a .vars file or add one.", "Aucun environnement. Chargez un fichier .vars ou ajoutez-en un.", "Ingen miljøer. Indlæs en .vars-fil eller tilføj et.";
    gui_env_filter_hint => "Filter environments…", "Filtrer les environnements…", "Filtrér miljøer…";
    gui_env_filter_no_matches => "No environment matches the filter.", "Aucun environnement ne correspond au filtre.", "Intet miljø matcher filteret.";
    gui_request_filter_hint => "Find a request…", "Chercher une requête…", "Find en forespørgsel…";
    gui_request_filter_no_matches => "No request matches the filter.", "Aucune requête ne correspond au filtre.", "Ingen forespørgsel matcher filteret.";
    gui_sort_file => "Sorting: file order", "Tri : ordre du fichier", "Sortering: filens rækkefølge";
    gui_sort_alpha => "Sorting: A-Z", "Tri : A-Z", "Sortering: A-Å";
    gui_sort_reverse => "Sorting: Z-A", "Tri : Z-A", "Sortering: Å-A";
    help_sort_button => "Click to change how the list is ordered: file order, A-Z, Z-A. Display only — the file and Run All always follow the file's order. Requests can only be dragged to a new position in file order.", "Cliquez pour changer l'ordre de la liste : ordre du fichier, A-Z, Z-A. Affichage seulement — le fichier et Tout exécuter suivent toujours l'ordre du fichier. Les requêtes ne peuvent être déplacées que dans l'ordre du fichier.", "Klik for at ændre listens rækkefølge: filens rækkefølge, A-Å, Å-A. Kun visning — filen og Kør alle følger altid filens rækkefølge. Forespørgsler kan kun trækkes til en ny position i filens rækkefølge.";
    gui_env_source_all => "All", "Tous", "Alle";
    gui_env_source_global => "Global", "Global", "Global";
    gui_env_source_workspace => "Workspace", "Workspace", "Workspace";
    gui_env_source_no_matches => "No environments from this source.", "Aucun environnement de cette source.", "Ingen miljøer fra denne kilde.";
    gui_env_goto_active_tooltip => "Go to this tab's environment (clears the filters if they hide it)", "Aller à l'environnement de cet onglet (efface les filtres s'ils le masquent)", "Gå til denne fanes miljø (rydder filtrene, hvis de skjuler det)";
    gui_env_open_workspace_tooltip => "In this workspace — click to open and expand it", "Dans cet espace de travail — cliquez pour l'ouvrir et le développer", "I dette arbejdsområde — klik for at åbne og udvide det";
    gui_ws_revert_request => "Revert request to saved", "Rétablir la requête à la sauvegarde", "Gendan anmodning til gemt";
    gui_ws_revert_file => "Revert file to saved", "Rétablir le fichier à la sauvegarde", "Gendan fil til gemt";
    gui_revert_title => "Revert to saved", "Rétablir à la sauvegarde", "Gendan til gemt";
    gui_revert_go => "Revert", "Rétablir", "Gendan";
    gui_ws_set_active_env => "Set as active environment", "Définir comme environnement actif", "Angiv som aktivt miljø";
    gui_active => "Active", "Actif", "Aktiv";
    gui_active_tooltip => "Use this environment for substitution on this tab", "Utiliser cet environnement pour la substitution sur cet onglet", "Brug dette miljø til substitution på denne fane";
    gui_delete => "Delete", "Supprimer", "Slet";
    gui_save_ellipsis => "Save…", "Enregistrer…", "Gem…";
    gui_env_menu_activate => "Activate", "Activer", "Aktivér";
    gui_env_menu_deactivate => "Deactivate", "Désactiver", "Deaktivér";
    gui_duplicate_env_title => "Duplicate environment: name", "Dupliquer l'environnement : nom", "Dublér miljø: navn";
    gui_duplicate_env_missing => "The environment to duplicate is no longer loaded.", "L'environnement à dupliquer n'est plus chargé.", "Miljøet, der skal kopieres, er ikke længere indlæst.";
    gui_add_variable => "+ Add variable", "+ Ajouter une variable", "+ Tilføj variabel";
    gui_resolving => "resolving…", "résolution…", "løser…";
    gui_unresolved => "unresolved", "non résolu", "uløst";
    // Requests tree.
    gui_add_request => "Add request", "Ajouter une requête", "Tilføj anmodning";
    gui_run_all => "Run All", "Tout exécuter", "Kør alle";
    gui_run_all_tooltip => "Run every request in order", "Exécuter toutes les requêtes dans l'ordre", "Kør alle anmodninger i rækkefølge";
    gui_no_requests_tree => "No requests yet — click Add to create one.", "Aucune requête — cliquez sur Ajouter pour en créer une.", "Ingen anmodninger endnu — klik på Tilføj for at oprette en.";
    gui_untitled_request => "(untitled)", "(sans titre)", "(uden titel)";
    gui_run => "Run", "Exécuter", "Kør";
    gui_rename_ellipsis => "Rename…", "Renommer…", "Omdøb…";
    gui_duplicate => "Duplicate", "Dupliquer", "Dublér";
    gui_edited_request => "Edited — not saved yet", "Modifiée — pas encore enregistrée", "Ændret — endnu ikke gemt";
    gui_edited_collection => "Has unsaved edits", "Contient des modifications non enregistrées", "Har ugemte ændringer";
    gui_undo_delete_request => "Undo Delete Request", "Annuler la suppression de la requête", "Fortryd sletning af anmodning";
    // Shared widgets.
    gui_add => "+ Add", "+ Ajouter", "+ Tilføj";
    gui_remove => "Remove", "Supprimer", "Fjern";
    gui_drag_reorder => "Drag to reorder", "Glisser pour réorganiser", "Træk for at ændre rækkefølgen";
    // Menu bar.
    gui_menu_file => "File", "Fichier", "Fil";
    gui_menu_edit => "Edit", "Édition", "Rediger";
    gui_menu_view => "View", "Affichage", "Vis";
    gui_menu_settings => "Settings", "Paramètres", "Indstillinger";
    // The Alt-key mnemonic for each top-level menu: the letter that opens it
    // after Alt (and the one underlined in its title while Alt is armed).
    //
    // Per language, and *not* derived from the first letter of the title,
    // because the titles are translated and their initials collide: in French,
    // "Fichier" and... nothing else, but in Danish "Fil" and "Vis" are fine
    // while a fourth menu could easily clash. Keeping them in the table means a
    // translator picks a letter that suits their own words (French uses P for
    // "Paramètres", Danish I for "Indstillinger"), and the uniqueness test
    // below catches a collision at build time rather than in the field.
    gui_menu_file_key => "F", "F", "F";
    gui_menu_edit_key => "E", "D", "R";
    gui_menu_view_key => "V", "A", "V";
    gui_menu_settings_key => "S", "P", "I";
    gui_new_collection_ellipsis => "New collection…", "Nouvelle collection…", "Ny samling…";
    gui_menu_open => "Open", "Ouvrir", "Åbn";
    gui_menu_kind_response => "Response", "Réponse", "Svar";
    gui_menu_from_file => "From a file…", "Depuis un fichier…", "Fra en fil…";
    gui_menu_from_folder => "From a folder…", "Depuis un dossier…", "Fra en mappe…";
    gui_menu_from_git => "From Git…", "Depuis Git…", "Fra Git…";
    gui_menu_from_postman => "From a Postman account…", "Depuis un compte Postman…", "Fra en Postman-konto…";
    gui_menu_import => "Import from Postman", "Importer depuis Postman", "Importér fra Postman";
    gui_menu_import_file => "From an exported file (.json)…", "Depuis un fichier exporté (.json)…", "Fra en eksporteret fil (.json)…";
    gui_menu_import_account => "From my Postman account…", "Depuis mon compte Postman…", "Fra min Postman-konto…";
    help_menu_import_file => "A collection or environment you exported from Postman. Nothing but the file is needed.", "Une collection ou un environnement exporté depuis Postman. Rien d'autre que le fichier n'est nécessaire.", "En samling eller et miljø, du har eksporteret fra Postman. Der kræves intet andet end filen.";
    help_menu_import_account => "Connects to Postman with an API key and brings whole workspaces across.", "Se connecte à Postman avec une clé d’API et récupère des workspaces entiers.", "Forbinder til Postman med en API-nøgle og henter hele workspaces.";
    gui_import_postman_button => "Import from Postman…", "Importer depuis Postman…", "Importér fra Postman…";
    gui_menu_to_file => "To a file…", "Vers un fichier…", "Til en fil…";
    gui_menu_to_git => "To Git…", "Vers Git…", "Til Git…";
    gui_menu_save => "Save", "Enregistrer", "Gem";
    gui_menu_save_as => "Save As…", "Enregistrer sous…", "Gem som…";
    gui_shortcut_save => "Ctrl+S", "Ctrl+S", "Ctrl+S";
    help_menu_save => "Write this straight back to the file it came from", "Réécrire directement dans le fichier d'origine", "Skriv direkte tilbage til filen, den kom fra";
    help_menu_save_unsaved => "This has never been saved, so you will be asked where to put it", "Ceci n'a jamais été enregistré\u{a0}; l'emplacement vous sera demandé", "Dette er aldrig blevet gemt, så du bliver spurgt om hvor";
    gui_set_base_url => "Set base URL…", "Définir l'URL de base…", "Angiv basis-URL…";
    gui_close_tab => "Close tab", "Fermer l'onglet", "Luk fane";
    gui_quit => "Quit", "Quitter", "Afslut";
    gui_language => "Language", "Langue", "Sprog";
    gui_theme_menu => "Theme", "Thème", "Tema";
    gui_follow_language => "Follow language", "Suivre la langue", "Følg sproget";
    gui_new_custom_theme => "New custom theme…", "Nouveau thème personnalisé…", "Nyt brugerdefineret tema…";
    gui_edit_current_theme => "Edit current theme…", "Modifier le thème actuel…", "Rediger nuværende tema…";
    gui_preferences => "Preferences", "Préférences", "Præferencer";
    gui_confirm_on_exit => "Confirm on exit", "Confirmer à la sortie", "Bekræft ved afslutning";
    gui_confirm_on_clear => "Confirm on clear", "Confirmer avant de fermer", "Bekræft ved lukning";
    gui_confirm_delete_env => "Confirm closing an environment", "Confirmer la fermeture d’un environnement", "Bekræft lukning af et miljø";
    gui_run_all_batch => "Run All in batch mode", "Tout exécuter en mode batch", "Kør alle i batch-tilstand";
    gui_default_code_hurl => "Default Code view: Hurl", "Vue Code par défaut\u{a0}: Hurl", "Standard Code-visning: Hurl";
    gui_request_response => "Request / Response", "Requête / Réponse", "Anmodning / Svar";
    gui_reports => "Reports", "Rapports", "Rapporter";
    gui_ready_results => "Ready results", "Résultats à consulter", "Resultater klar";
    gui_ready_empty => "No unread results", "Aucun résultat non consulté", "Ingen ulæste resultater";
    gui_ready_hint => "New results. Open this report's Results while PaperBoy is focused to mark them read.", "Nouveaux résultats. Consultez les résultats de ce rapport dans la fenêtre active pour les marquer comme lus.", "Nye resultater. Åbn rapportens resultater, mens PaperBoy er aktiv, for at markere dem som læst.";
    gui_ready_complete => "Completed", "Terminé", "Afsluttet";
    gui_ready_failed => "Completed with errors", "Terminé avec des erreurs", "Afsluttet med fejl";
    gui_ready_partial => "Partial results", "Résultats partiels", "Delvise resultater";
    gui_ready_session => "Session report", "Rapport de session", "Sessionsrapport";
    gui_ready_missing => "These results are no longer available.", "Ces résultats ne sont plus disponibles.", "Disse resultater er ikke længere tilgængelige.";
    gui_send_tooltip => "Send the selected request (Ctrl+Enter / F5)", "Envoyer la requête sélectionnée (Ctrl+Entrée / F5)", "Send den valgte anmodning (Ctrl+Enter / F5)";
    gui_custom => "Custom", "Personnalisé", "Brugerdefineret";
    gui_default_env_name => "Environment", "Environnement", "Miljø";
    // Dialogs.
    gui_open_collection_title => "Open collection", "Ouvrir une collection", "Åbn samling";
    gui_open_environment_title => "Open environment", "Ouvrir un environnement", "Åbn miljø";
    gui_filter_collections => "Collections (Hurl / Postman)", "Collections (Hurl / Postman)", "Samlinger (Hurl / Postman)";
    gui_filter_postman_export => "Postman export (.json)", "Export Postman (.json)", "Postman-eksport (.json)";
    gui_filter_environments => "Environments", "Environnements", "Miljøer";
    gui_filter_all => "All files", "Tous les fichiers", "Alle filer";
    gui_browse => "Browse…", "Parcourir…", "Gennemse…";
    gui_open_workspace_title => "Open workspace folder", "Ouvrir un dossier d'espace de travail", "Åbn workspace-mappe";
    postman_export_open_title => "Open a Postman export", "Ouvrir un export Postman", "Åbn en Postman-eksport";
    gui_not_a_folder => "That path is not a folder.", "Ce chemin n'est pas un dossier.", "Den sti er ikke en mappe.";
    gui_workspace_filter => "Filter", "Filtre", "Filter";
    gui_ws_new => "New", "Nouveau", "Ny";
    gui_ws_new_tooltip => "Add a collection, report or environment to this workspace", "Ajouter une collection, un rapport ou un environnement à cet espace de travail", "Tilføj en samling, rapport eller et miljø til dette arbejdsområde";
    gui_ws_new_collection => "New collection…", "Nouvelle collection…", "Ny samling…";
    gui_ws_new_report => "New report…", "Nouveau rapport…", "Ny rapport…";
    gui_ws_new_environment => "New environment…", "Nouvel environnement…", "Nyt miljø…";
    gui_ws_new_folder => "New folder…", "Nouveau dossier…", "Ny mappe…";
    gui_ws_new_in_folder => "New in this folder", "Nouveau dans ce dossier", "Ny i denne mappe";
    gui_ws_new_in_root => "New in this workspace", "Nouveau dans cet espace de travail", "Ny i dette arbejdsområde";
    gui_ws_new_collection_title => "Name the new collection", "Nommez la nouvelle collection", "Navngiv den nye samling";
    gui_ws_new_folder_title => "Name the new folder", "Nommez le nouveau dossier", "Navngiv den nye mappe";
    gui_ws_new_report_title => "Name the new report", "Nommez le nouveau rapport", "Navngiv den nye rapport";
    gui_ws_new_environment_title => "Name the new environment", "Nommez le nouvel environnement", "Navngiv det nye miljø";
    gui_workspace_filter_tooltip => "Toggle showing only .hurl/.json/.vars/.trail files", "Basculer l'affichage des seuls fichiers .hurl/.json/.vars/.trail", "Skift visning af kun .hurl/.json/.vars/.trail-filer";
    gui_close => "Close", "Fermer", "Luk";
    gui_cancel => "Cancel", "Annuler", "Annuller";
    gui_could_not_parse => "Could not parse that file.", "Impossible d'analyser ce fichier.", "Kunne ikke fortolke den fil.";
    gui_not_postman_export => "That file is not a Postman collection or environment export.", "Ce fichier n'est pas un export de collection ou d'environnement Postman.", "Den fil er ikke en Postman-eksport af en samling eller et miljø.";
    gui_could_not_read => "Could not read file:", "Impossible de lire le fichier\u{a0}:", "Kunne ikke læse filen:";
    gui_could_not_write => "Could not write file:", "Impossible d'écrire le fichier\u{a0}:", "Kunne ikke skrive filen:";
    gui_open_report_title => "Open report", "Ouvrir un rapport", "Åbn rapport";
    gui_save_report_title => "Save report", "Enregistrer le rapport", "Gem rapport";
    gui_filter_reports => "PaperTrail reports", "Rapports PaperTrail", "PaperTrail-rapporter";
    gui_save_collection_title => "Save collection", "Enregistrer la collection", "Gem samling";
    gui_save_environment_title => "Save environment", "Enregistrer l'environnement", "Gem miljø";
    gui_save_response_title => "Save response", "Enregistrer la réponse", "Gem svar";
    gui_save_results_title => "Export report results", "Exporter les résultats du rapport", "Eksportér rapportresultater";
    gui_save_baseline_title => "Save report baseline", "Enregistrer la référence du rapport", "Gem rapport-basislinje";
    gui_unsupported_format => "Unsupported format:", "Format non pris en charge\u{a0}:", "Ikke-understøttet format:";
    gui_save => "Save", "Enregistrer", "Gem";
    gui_nothing_to_save => "Nothing to save.", "Rien à enregistrer.", "Intet at gemme.";
    gui_rename => "Rename", "Renommer", "Omdøb";
    gui_name => "Name", "Nom", "Navn";
    gui_base_url_title => "Base URL", "URL de base", "Basis-URL";
    gui_new_env_name_title => "New environment name", "Nom du nouvel environnement", "Navn på nyt miljø";
    gui_new_collection_name_title => "New collection name", "Nom de la nouvelle collection", "Navn på ny samling";
    gui_ok => "OK", "OK", "OK";
    gui_theme_editor_title => "Theme editor", "Éditeur de thème", "Tema-editor";
    gui_apply => "Apply", "Appliquer", "Anvend";
    // Reports panel.
    gui_close_reports => "Close reports", "Fermer les rapports", "Luk rapporter";
    gui_no_reports => "No reports in this session.", "Aucun rapport dans cette session.", "Ingen rapporter i denne session.";
    gui_new_report => "New report", "Nouveau rapport", "Ny rapport";
    gui_report_path => "Path:", "Chemin\u{a0}:", "Sti:";
    // PaperTrail block editor (report_editor.rs).
    gui_report_run_settings => "Run settings", "Réglages d'exécution", "Kørselsindstillinger";
    gui_report_run_settings_shortcut => "Click, or press p, to change them.", "Cliquez, ou appuyez sur p, pour les modifier.", "Klik, eller tryk p, for at ændre dem.";
    gui_report_view_blocks => "Blocks", "Blocs", "Blokke";
    gui_report_view_source => "Source", "Source", "Kilde";
    gui_report_add_block => "Add block", "Ajouter un bloc", "Tilføj blok";
    gui_report_palette_blocks => "Blocks", "Blocs", "Blokke";
    gui_report_palette_hint => "Drag a block into the report", "Glissez un bloc dans le rapport", "Træk en blok ind i rapporten";
    gui_report_palette_mods => "Modifiers", "Modificateurs", "Modifikatorer";
    gui_report_palette_mods_hint => "Drop onto a block to attach", "Déposez sur un bloc pour l'attacher", "Slip på en blok for at tilføje";
    gui_report_move_up => "Move up", "Monter", "Flyt op";
    gui_report_move_down => "Move down", "Descendre", "Flyt ned";
    gui_report_delete_block => "Delete", "Supprimer", "Slet";
    gui_report_trash => "Trash (drop to delete)", "Corbeille (déposer pour supprimer)", "Papirkurv (slip for at slette)";
    node_request_title => "Configure request", "Configurer la requête", "Konfigurer forespørgsel";
    node_form_name => "Name", "Nom", "Navn";
    node_form_report => "Report", "Rapporter", "Rapportér";
    node_form_report_hint => "Include this request as report columns", "Inclure cette requête comme colonnes de rapport", "Medtag denne forespørgsel som rapportkolonner";
    node_form_response => "Response", "Réponse", "Svar";
    node_form_response_default => "Default", "Défaut", "Standard";
    node_form_alias => "Column name (AS)", "Nom de colonne (AS)", "Kolonnenavn (AS)";
    node_form_show => "Show fields", "Afficher les champs", "Vis felter";
    node_form_using => "Parameters (USING)", "Paramètres (USING)", "Parametre (USING)";
    node_form_using_hint => "Tick the parameters this step steers, so it fails loudly on a collection that doesn't declare them", "Cochez les paramètres pilotés par cette étape, afin qu'elle échoue franchement sur une collection qui ne les déclare pas", "Markér de parametre, dette trin styrer, så det fejler tydeligt på en samling, der ikke erklærer dem";
    node_form_using_none => "This request declares no parameters. Open it in the request editor and use Extract to parameter on the value this report should steer.", "Cette requête ne déclare aucun paramètre. Ouvrez-la dans l'éditeur de requête et utilisez « Extraire en paramètre » sur la valeur que ce rapport doit piloter.", "Denne forespørgsel erklærer ingen parametre. Åbn den i forespørgselseditoren, og brug \"Udtræk til parameter\" på den værdi, rapporten skal styre.";
    node_form_override_hint => "Or patch one field of the request for this call only:", "Ou remplacez un seul champ de la requête, pour cet appel uniquement :", "Eller ret ét felt i forespørgslen, kun for dette kald:";
    node_form_override_target_hint => "multipart.document", "multipart.document", "multipart.document";
    node_form_override_value_hint => "{{FILE}}", "{{FILE}}", "{{FILE}}";
    node_form_override_add => "Add an override", "Ajouter un remplacement", "Tilføj en tilsidesættelse";
    node_form_override_bad_target => "Not a part of a request. Use url, body, header.NAME, query.NAME, form.NAME, multipart.NAME, cookie.NAME, option.NAME, basic_auth.user or basic_auth.pass.", "Ce n'est pas une partie de requête. Utilisez url, body, header.NOM, query.NOM, form.NOM, multipart.NOM, cookie.NOM, option.NOM, basic_auth.user ou basic_auth.pass.", "Ikke en del af en forespørgsel. Brug url, body, header.NAVN, query.NAVN, form.NAVN, multipart.NAVN, cookie.NAVN, option.NAVN, basic_auth.user eller basic_auth.pass.";
    node_form_show_hint => "Ticking every field is the same as showing them all", "Cocher tous les champs revient à tous les afficher", "At markere alle felter svarer til at vise dem alle";
    node_envs_environments => "Environments", "Environnements", "Miljøer";
    node_envs_baseline_show => "SHOW — baseline fields to carry onto every comparison row", "SHOW — champs de référence à reporter sur chaque ligne de comparaison", "SHOW — referencefelter der føres over på hver sammenligningsrække";
    node_envs_baseline_show_hint => "Ticked fields appear beside each comparison as baseline.<field>. Tick nothing for no SHOW clause.", "Les champs cochés apparaissent à côté de chaque comparaison sous la forme baseline.<champ>. Ne rien cocher = aucune clause SHOW.", "Afkrydsede felter vises ved siden af hver sammenligning som baseline.<felt>. Kryds intet af for ingen SHOW-klausul.";
    node_envs_baseline_show_applies => "applies to this baseline only", "s'applique uniquement à cette référence", "gælder kun for denne reference";
    node_envs_add => "Add environment", "Ajouter un environnement", "Tilføj miljø";
    // VARIABLE / LIST / FOLDERS / raw-line node wizards (GUI).
    node_assign_title => "Set variable", "Définir une variable", "Sæt variabel";
    node_form_var => "Variable", "Variable", "Variabel";
    node_form_value => "Value", "Valeur", "Værdi";
    node_list_title => "Configure list", "Configurer la liste", "Konfigurer liste";
    node_form_list_name => "List name", "Nom de la liste", "Listenavn";
    node_form_list_values => "Values (one per line)", "Valeurs (une par ligne)", "Værdier (én pr. linje)";
    node_folders_title => "Configure FOLDERS loop", "Configurer la boucle FOLDERS", "Konfigurer FOLDERS-løkke";
    node_raw_title => "Edit line", "Modifier la ligne", "Redigér linje";
    node_form_raw => "Statement text", "Texte de l'instruction", "Sætningstekst";
    chip_help_begin => "BEGIN — where the report starts. Blocks above it set things up; blocks below it run in order.", "BEGIN — début du rapport. Les blocs au-dessus préparent le terrain ; ceux en dessous s'exécutent dans l'ordre.", "BEGIN — hvor rapporten starter. Blokke over den gør klar; blokke under den køres i rækkefølge.";
    chip_help_hdr_collection => "COLLECTION — the requests this report runs against (its `# collection:` line). Pick one of the open collections; nothing can run until it is set.", "COLLECTION — la collection de requêtes utilisée par ce rapport (ligne `# collection:`). Choisissez une collection ouverte ; rien ne peut s'exécuter sans elle.", "COLLECTION — de forespørgsler rapporten køres mod (linjen `# collection:`). Vælg en åben samling; intet kan køre, før den er sat.";
    chip_help_hdr_output => "OUTPUT — the format the results grid is written in when the report runs: csv, json, html or xlsx. The file itself is named after the report; only the command-line runner's -o flag takes a path.", "OUTPUT — le format dans lequel la grille de résultats est écrite à l'exécution : csv, json, html ou xlsx. Le fichier porte le nom du rapport ; seule l'option -o en ligne de commande accepte un chemin.", "OUTPUT — formatet resultatgitteret skrives i, når rapporten kører: csv, json, html eller xlsx. Selve filen opkaldes efter rapporten; kun kommandolinjens -o-flag tager en sti.";
    chip_help_hdr_environment => "ENVIRONMENT — one loaded Global Environment to run with, instead of whichever is active. For comparing several, use a FOR … IN ENVS loop instead.", "ENVIRONMENT — un environnement global chargé à utiliser, au lieu de celui qui est actif. Pour en comparer plusieurs, utilisez plutôt une boucle FOR … IN ENVS.", "ENVIRONMENT — ét indlæst globalt miljø at køre med i stedet for det aktive. Skal flere sammenlignes, så brug en FOR … IN ENVS-løkke.";
    chip_help_hdr_root => "ROOT — the folder that relative file paths in this report are resolved against. Defaults to the report's own folder.", "ROOT — le dossier auquel les chemins relatifs de ce rapport se rapportent. Par défaut, le dossier du rapport.", "ROOT — mappen som relative filstier i denne rapport slås op i forhold til. Som standard rapportens egen mappe.";
    chip_help_hdr_baseline => "BASELINE — a saved run (`.baseline`) to diff this run against, filling the Result column. Ignored when the flow already compares environments.", "BASELINE — une exécution enregistrée (`.baseline`) à comparer à celle-ci, pour remplir la colonne Résultat. Ignoré si le flux compare déjà des environnements.", "BASELINE — en gemt kørsel (`.baseline`) at sammenligne denne med, som udfylder Resultat-kolonnen. Ignoreres, hvis flowet allerede sammenligner miljøer.";
    chip_help_hdr_labels => "One class of the answers this report scores: a name and the spellings that mean it, as 'Pass = pass, ok, real'.", "Une classe des réponses évaluées par ce rapport : un nom et les orthographes qui le signifient, comme 'Réussi = pass, ok, real'.", "Én klasse af de svar, denne rapport vurderer: et navn og de stavemåder, der betyder det, som 'Bestået = pass, ok, real'.";
    report_add_label_class => "Add label class", "Ajouter une classe d'étiquettes", "Tilføj etiketklasse";
    chip_help_hdr_columns => "COLUMNS — the column order of the results grid, as a comma-separated list of names. Unnamed columns follow in the order they are reported.", "COLUMNS — l'ordre des colonnes de la grille de résultats, sous forme de liste de noms séparés par des virgules. Les colonnes non citées suivent dans leur ordre d'apparition.", "COLUMNS — kolonnerækkefølgen i resultatgitteret, som en kommasepareret liste af navne. Unævnte kolonner følger i den rækkefølge, de rapporteres.";
    report_settings_help => "Report settings — these apply to the whole report rather than running as a step, so they sit above BEGIN and can't be reordered or dragged.", "Réglages du rapport — ils s'appliquent à l'ensemble du rapport au lieu de s'exécuter comme une étape ; ils se placent donc au-dessus de BEGIN et ne peuvent être ni réordonnés ni déplacés.", "Rapportindstillinger — de gælder hele rapporten i stedet for at køre som et trin, så de ligger over BEGIN og kan ikke omarrangeres eller trækkes.";
    gui_report_empty_flow => "No steps yet — drag a block here from the palette.", "Aucune étape pour l'instant — glissez un bloc ici depuis la palette.", "Ingen trin endnu — træk en blok herind fra paletten.";
    report_add_setting => "Add a report setting", "Ajouter un réglage de rapport", "Tilføj en rapportindstilling";
    report_setting_unset => "not set", "non défini", "ikke sat";
    gui_report_collection_filter_no_matches => "No collection matches the filter.", "Aucune collection ne correspond au filtre.", "Ingen samling matcher filteret.";
    gui_report_param_value_hint => "default\u{2026}", "par défaut\u{2026}", "standard\u{2026}";
    gui_report_param_no_default => "No default (ask every run)", "Aucune valeur par défaut (demander à chaque exécution)", "Ingen standardværdi (spørg hver gang)";
    chip_help_param_value => "The value this parameter takes when a run doesn't supply one. Leave it empty to be asked every time.", "La valeur prise par ce paramètre lorsqu'une exécution n'en fournit pas. Laissez vide pour être invité à chaque fois.", "Værdien denne parameter får, når en kørsel ikke angiver en. Lad feltet stå tomt for at blive spurgt hver gang.";
    gui_report_ws_collections => "In this workspace", "Dans cet espace de travail", "I dette arbejdsområde";
    gui_report_other_collections => "Open elsewhere", "Ouvertes ailleurs", "Åbne andre steder";
    gui_report_show_all_collections => "Show collections outside this workspace", "Afficher les collections hors de cet espace de travail", "Vis samlinger uden for dette arbejdsområde";
    gui_report_collection_unsaved => "unsaved", "non enregistrée", "ikke gemt";
    gui_report_no_collections => "No collections here yet — open one, or Browse\u{2026}", "Aucune collection ici pour l'instant — ouvrez-en une, ou Parcourir\u{2026}", "Ingen samlinger her endnu — åbn en, eller Gennemse\u{2026}";
    gui_report_browse => "Browse…", "Parcourir…", "Gennemse…";
    chip_help_flow_end => "END — where the report finishes. Everything between BEGIN and here runs, top to bottom.", "END — fin du rapport. Tout ce qui se trouve entre BEGIN et ici s'exécute, de haut en bas.", "END — hvor rapporten slutter. Alt mellem BEGIN og her køres oppefra og ned.";
    chip_help_comment => "A comment — ignored when the report runs. Kept exactly as written.", "Un commentaire — ignoré à l'exécution du rapport. Conservé tel quel.", "En kommentar — ignoreres når rapporten kører. Bevares præcis som skrevet.";
    chip_help_end => "END — closes the FOR loop above it. Drop blocks between the loop and its END to repeat them.", "END — ferme la boucle FOR au-dessus. Déposez des blocs entre la boucle et son END pour les répéter.", "END — afslutter FOR-løkken ovenfor. Slip blokke mellem løkken og dens END for at gentage dem.";
    chip_help_cleanup => "CLEANUP — a request that undoes something. It is written where it belongs but runs at the end of its block, in reverse dependency order.", "CLEANUP — une requête qui annule quelque chose. Elle s'écrit à sa place logique mais s'exécute à la fin de son bloc, dans l'ordre inverse des dépendances.", "CLEANUP — en forespørgsel, der rydder op. Den skrives, hvor den hører hjemme, men køres til sidst i sin blok, i omvendt afhængighedsrækkefølge.";
    diag_requests_section_empty => "The REQUESTS section declares no requests. {}", "La section REQUESTS ne déclare aucune requête. {}", "REQUESTS-sektionen erklærer ingen forespørgsler. {}";
    diag_requests_name_collision => "'{}' is declared more than once — an embedded request may not share a name with another request, or a reference means either of two things.", "«\u{a0}{}\u{a0}» est déclaré plusieurs fois — une requête intégrée ne peut pas partager son nom avec une autre, sinon une référence désigne deux choses à la fois.", "'{}' er erklæret mere end én gang — en indlejret forespørgsel må ikke dele navn med en anden, ellers betyder en reference to ting.";
    diag_requests_unreferenced => "Embedded request '{}' is never called by this report.", "La requête intégrée «\u{a0}{}\u{a0}» n'est jamais appelée par ce rapport.", "Den indlejrede forespørgsel '{}' kaldes aldrig af denne rapport.";
    chip_help_depends => "DEPENDS — the steps that must run before this one, inside a GRAPH region. It states an order the data doesn't show; edit it in the source view.", "DEPENDS — les étapes qui doivent s'exécuter avant celle-ci, dans une région GRAPH. Elle déclare un ordre que les données ne révèlent pas\u{a0}; modifiez-la dans la vue source.", "DEPENDS — de trin, der skal køre før dette, inde i et GRAPH-område. Det angiver en rækkefølge, som dataene ikke viser; redigér den i kildevisningen.";
    chip_help_using => "USING(…) — the parameters this request must declare, and any per-call field overrides. Tick the parameters in the node form; overrides are edited in the source view.", "USING(…) — les paramètres que cette requête doit déclarer, et les remplacements de champs propres à cet appel. Cochez les paramètres dans le formulaire du nœud\u{a0}; les remplacements se modifient dans la vue source.", "USING(…) — de parametre, denne forespørgsel skal erklære, samt eventuelle felt-overskrivninger for dette kald. Markér parametrene i nodeformularen; overskrivninger redigeres i kildevisningen.";
    chip_help_request => "REQUEST — runs this request from the bound collection. Pick which one from the dropdown.", "REQUEST — exécute cette requête de la collection liée. Choisissez laquelle dans la liste déroulante.", "REQUEST — kører denne forespørgsel fra den tilknyttede samling. Vælg hvilken i rullelisten.";
    chip_help_report => "REPORT — turns the line into report output. Detach it with × to run the request without reporting on it.", "REPORT — transforme la ligne en sortie de rapport. Détachez-le avec × pour exécuter la requête sans la rapporter.", "REPORT — gør linjen til rapportoutput. Fjern det med × for at køre forespørgslen uden at rapportere den.";
    chip_help_response => "RESPONSE — includes the response body as a column. RAW keeps it verbatim, PRETTY re-formats JSON. Click to change.", "RESPONSE — inclut le corps de la réponse comme colonne. RAW le garde tel quel, PRETTY reformate le JSON. Cliquez pour changer.", "RESPONSE — medtager svarets indhold som en kolonne. RAW bevarer det ordret, PRETTY omformaterer JSON. Klik for at ændre.";
    chip_help_show => "SHOW(…) — limits the report to just these fields. Without it every field is reported. Click to choose them.", "SHOW(…) — limite le rapport à ces seuls champs. Sans lui, tous les champs sont rapportés. Cliquez pour les choisir.", "SHOW(…) — begrænser rapporten til netop disse felter. Uden den rapporteres alle felter. Klik for at vælge dem.";
    chip_help_hide => "HIDE(…) — removes these fields from the report, even ones SHOW selected. Click to choose them.", "HIDE(…) — retire ces champs du rapport, même ceux sélectionnés par SHOW. Cliquez pour les choisir.", "HIDE(…) — fjerner disse felter fra rapporten, også dem SHOW valgte. Klik for at vælge dem.";
    chip_help_with => "WITH — the block below adds extra report columns from response queries. Use + to add one.", "WITH — le bloc ci-dessous ajoute des colonnes de rapport issues de requêtes sur la réponse. Utilisez + pour en ajouter une.", "WITH — blokken nedenfor tilføjer ekstra rapportkolonner fra svarforespørgsler. Brug + for at tilføje en.";
    chip_help_alias => "AS — the column heading this appears under in the report. Type a new name to rename it.", "AS — l'en-tête de colonne sous lequel ceci apparaît dans le rapport. Saisissez un nouveau nom pour le renommer.", "AS — kolonneoverskriften dette vises under i rapporten. Skriv et nyt navn for at omdøbe den.";
    chip_help_alias_required => "AS — the column heading for this computed value. It is required, so it can't be detached.", "AS — l'en-tête de colonne de cette valeur calculée. Il est obligatoire et ne peut pas être détaché.", "AS — kolonneoverskriften for denne beregnede værdi. Den er påkrævet og kan ikke fjernes.";
    chip_help_var => "The value reported into the column — a variable set earlier in the flow, or a loop's variable.", "La valeur rapportée dans la colonne — une variable définie plus haut dans le flux, ou la variable d'une boucle.", "Værdien der rapporteres i kolonnen — en variabel sat tidligere i flowet eller en løkkes variabel.";
    chip_help_computed => "A computed column: the quoted template is expanded with {{variables}} and reported under its AS name.", "Une colonne calculée : le modèle entre guillemets est développé avec {{variables}} et rapporté sous son nom AS.", "En beregnet kolonne: den citerede skabelon udvides med {{variabler}} og rapporteres under sit AS-navn.";
    chip_help_assign => "Sets a variable for the rest of the flow. Open it to edit the name and value.", "Définit une variable pour la suite du flux. Ouvrez-le pour modifier le nom et la valeur.", "Sætter en variabel for resten af flowet. Åbn den for at redigere navn og værdi.";
    chip_help_param => "Declares a value the report asks for before it runs, with a default. Read it as {{NAME}} like any other variable.", "Déclare une valeur que le rapport demande avant de s'exécuter, avec une valeur par défaut. Lisez-la comme {{NAME}}, comme toute autre variable.", "Erklærer en værdi, som rapporten beder om, før den kører, med en standardværdi. Læs den som {{NAME}} ligesom enhver anden variabel.";
    chip_help_list => "Declares a named list of values that a FOR loop can iterate over. Open it to edit the entries.", "Déclare une liste nommée de valeurs qu'une boucle FOR peut parcourir. Ouvrez-la pour modifier les entrées.", "Erklærer en navngiven liste af værdier, som en FOR-løkke kan gennemløbe. Åbn den for at redigere posterne.";
    chip_help_for => "FOR — repeats everything up to its END once per item. Open it to change the loop variable and its source.", "FOR — répète tout jusqu'à son END une fois par élément. Ouvrez-le pour changer la variable de boucle et sa source.", "FOR — gentager alt frem til sit END én gang pr. element. Åbn den for at ændre løkkevariablen og dens kilde.";
    chip_help_loop_var => "The loop variable — the name each item is bound to inside the loop.", "La variable de boucle — le nom auquel chaque élément est lié dans la boucle.", "Løkkevariablen — navnet hvert element bindes til inde i løkken.";
    chip_help_loop_dir => "The folder this loop reads from.", "Le dossier dans lequel cette boucle lit.", "Mappen denne løkke læser fra.";
    chip_help_loop_glob => "A filename pattern, like *.json or report-*.csv. The loop skips any file whose name doesn't match it. Leave it blank to use every file in the folder.", "Un motif de nom de fichier, comme *.json ou rapport-*.csv. La boucle ignore tout fichier dont le nom n'y correspond pas. Laissez vide pour utiliser tous les fichiers du dossier.", "Et filnavnsmønster, som *.json eller rapport-*.csv. Løkken springer alle filer over, hvis navn ikke matcher. Lad det stå tomt for at bruge alle filer i mappen.";
    // Short placeholders shown *inside* the empty boxes. Kept to a word or a
    // literal example: the box is a few characters wide, so the full sentence
    // (the `chip_help_*` strings above, now shown on hover) only ever appeared
    // as an unreadable stub like "Only files ...".
    gui_report_loop_var_hint => "name", "nom", "navn";
    gui_report_loop_dir_hint => "folder", "dossier", "mappe";
    gui_report_loop_glob_hint => "*.json", "*.json", "*.json";
    // The folder/file picker button beside a loop's path box.
    chip_help_loop_pick_folder => "Browse for the folder to loop over", "Parcourir pour choisir le dossier à parcourir", "Gennemse efter mappen, der skal løbes igennem";
    chip_help_loop_pick_file => "Browse for the file to read the rows from", "Parcourir pour choisir le fichier dont les lignes seront lues", "Gennemse efter filen, som rækkerne skal læses fra";
    gui_pick_loop_folder => "Choose the folder to loop over", "Choisissez le dossier à parcourir", "Vælg mappen der skal løkkes over";
    gui_pick_loop_file => "Choose the file to loop over", "Choisissez le fichier à parcourir", "Vælg filen der skal løkkes over";
    chip_help_parallel => "PARALLEL — runs the loop's iterations at the same time. Type a number to cap how many run at once; leave it blank to use the default.", "PARALLEL — exécute les itérations de la boucle en même temps. Saisissez un nombre pour limiter combien s'exécutent à la fois ; laissez vide pour la valeur par défaut.", "PARALLEL — kører løkkens gennemløb samtidigt. Skriv et tal for at begrænse hvor mange der kører ad gangen; lad det stå tomt for standarden.";
    // A region is where the declared graph is authoritative — the assertion
    // that licenses both overlapping execution and pruning a run to a subset.
    chip_help_graph => "GRAPH — inside this region, order comes from the dependency graph rather than from the order statements are written in.", "GRAPH — dans cette région, l'ordre provient du graphe de dépendances plutôt que de l'ordre d'écriture des instructions.", "GRAPH — inde i denne region kommer rækkefølgen fra afhængighedsgrafen i stedet for den rækkefølge, sætningerne er skrevet i.";
    chip_help_for_envs => "FOR … IN ENVS — runs everything up to its END once per environment listed, with that environment's variables active. The name after FOR is what each run is labelled with in the report, not a value you set. Open it to choose the environments.", "FOR … IN ENVS — exécute tout jusqu'à son END une fois par environnement listé, avec les variables de cet environnement actives. Le nom après FOR sert d'étiquette à chaque exécution dans le rapport, ce n'est pas une valeur que vous définissez. Ouvrez-le pour choisir les environnements.", "FOR … IN ENVS — kører alt frem til sit END én gang pr. angivet miljø, med det miljøs variabler aktive. Navnet efter FOR er det, hver kørsel navngives med i rapporten, ikke en værdi du sætter. Åbn den for at vælge miljøerne.";
    chip_help_baseline_show => "SHOW — the BASELINE's fields carried onto every comparison row. Belongs to the BASELINE beside it; edit it in the ENVS form.", "SHOW — les champs de la BASELINE reportés sur chaque ligne de comparaison. Appartient à la BASELINE voisine ; modifiable dans le formulaire ENVS.", "SHOW — BASELINE-felterne der føres over på hver sammenligningsrække. Hører til den BASELINE ved siden af; redigér den i ENVS-formularen.";
    chip_help_baseline => "BASELINE — the environment the others are compared against. Pick it from the dropdown.", "BASELINE — l'environnement auquel les autres sont comparés. Choisissez-le dans la liste déroulante.", "BASELINE — det miljø de andre sammenlignes med. Vælg det i rullelisten.";
    chip_help_comparison => "COMPARISON — an environment compared against the baseline. Pick it from the dropdown.", "COMPARISON — un environnement comparé à la référence. Choisissez-le dans la liste déroulante.", "COMPARISON — et miljø der sammenlignes med referencen. Vælg det i rullelisten.";
    chip_help_image => "IMAGE — this column holds a picture, embedded in the report at this size rather than written as a file path. Open the block to change the size.", "IMAGE — cette colonne contient une image, intégrée au rapport à cette taille plutôt qu'écrite comme chemin de fichier. Ouvrez le bloc pour changer la taille.", "IMAGE — denne kolonne indeholder et billede, indlejret i rapporten i denne størrelse i stedet for skrevet som en filsti. Åbn blokken for at ændre størrelsen.";
    chip_help_truth => "TRUTH — the value this column is expected to hold, so the run can be scored right or wrong against it.", "TRUTH — la valeur attendue de cette colonne, afin que l'exécution puisse être jugée correcte ou non.", "TRUTH — den værdi, denne kolonne forventes at have, så kørslen kan bedømmes rigtig eller forkert.";
    chip_help_detail => "DETAIL — keep this column out of the grid and show it in a row's drill-down instead.", "DETAIL — garder cette colonne hors du tableau et l'afficher dans le détail d'une ligne.", "DETAIL — hold denne kolonne uden for tabellen og vis den i rækkens detaljevisning i stedet.";
    chip_help_statistics => "STATISTICS — summary rows (count, mean, …) for this column. Open the block to choose which.", "STATISTICS — lignes de synthèse (comptage, moyenne, …) pour cette colonne. Ouvrez le bloc pour les choisir.", "STATISTICS — opsummeringsrækker (antal, gennemsnit, …) for denne kolonne. Åbn blokken for at vælge hvilke.";
    chip_help_drag_gesture => "Drag this chip out (or click ×) to remove just it · drop it on another line to move it there (Shift to copy) · Ctrl+drag to move the whole line", "Faites glisser cette puce (ou cliquez sur ×) pour ne retirer qu'elle · déposez-la sur une autre ligne pour l'y déplacer (Maj pour copier) · Ctrl+glisser pour déplacer toute la ligne", "Træk denne chip ud (eller klik på ×) for kun at fjerne den · slip den på en anden linje for at flytte den dertil (Shift for at kopiere) · Ctrl+træk for at flytte hele linjen";
    chip_help_roles_fixed => "Environments for the comparison. This form (several environments, or a saved FILE snapshot) is edited in the loop's form — open the block to change it.", "Environnements de la comparaison. Cette forme (plusieurs environnements, ou un instantané FILE enregistré) se modifie dans le formulaire de la boucle — ouvrez le bloc pour la changer.", "Miljøer til sammenligningen. Denne form (flere miljøer eller et gemt FILE-øjebliksbillede) redigeres i løkkens formular — åbn blokken for at ændre den.";
    node_form_hide => "Hide fields", "Masquer des champs", "Skjul felter";
    node_form_hide_hint => "Ticked fields are removed from the report, even if shown above", "Les champs cochés sont retirés du rapport, même s'ils sont affichés ci-dessus", "Markerede felter fjernes fra rapporten, også selvom de vises ovenfor";
    node_form_statistics => "Statistics", "Statistiques", "Statistik";
    node_form_statistics_hint => "Summary rows added under this column", "Lignes de synthèse ajoutées sous cette colonne", "Opsummeringsrækker tilføjet under denne kolonne";
    node_form_parallel_degree => "max", "max", "maks";
    node_form_parallel_degree_label => "Max parallel steps (blank = use the default)", "Étapes parallèles max. (vide = valeur par défaut)", "Maks. parallelle trin (tomt = brug standarden)";
    // WITH-field wizard + inline block-editor helpers (GUI).
    node_with_title => "Report field (WITH)", "Champ de rapport (WITH)", "Rapportfelt (WITH)";
    node_with_name => "Column name", "Nom de colonne", "Kolonnenavn";
    node_with_query => "Query", "Requête", "Forespørgsel";
    node_with_query_hint => "e.g. HttpStatus or jsonpath \"$.field\"", "ex. HttpStatus ou jsonpath \"$.field\"", "f.eks. HttpStatus eller jsonpath \"$.field\"";
    gui_report_with_add => "Add field", "Ajouter un champ", "Tilføj felt";
    gui_report_filter_hint => "Filter…", "Filtrer…", "Filtrér…";
    gui_report_alias_hint => "alias", "alias", "alias";
    gui_report_view_results => "Results", "Résultats", "Resultater";
    gui_report_run => "Run", "Exécuter", "Kør";
    gui_report_resume => "Resume", "Reprendre", "Genoptag";
    gui_report_resume_tooltip => "Run the rows that hadn't come back when the run was stopped, and finish the report", "Exécuter les lignes qui n'étaient pas revenues à l'arrêt, et terminer le rapport", "Kør de rækker, der ikke var kommet tilbage, da kørslen blev stoppet, og gør rapporten færdig";
    confirm_resume_q => "Resume the stopped run where it left off? (y) Resume · (n) Start again from scratch", "Reprendre l'exécution interrompue là où elle s'était arrêtée ? (y) Reprendre · (n) Tout recommencer", "Genoptag den stoppede kørsel, hvor den slap? (y) Genoptag · (n) Start forfra";
    gui_report_stop => "Stop", "Arrêter", "Stop";
    gui_report_export => "Export…", "Exporter…", "Eksportér…";
    gui_report_open_export => "Open", "Ouvrir", "Åbn";
    gui_report_export_go => "Export", "Exporter", "Eksportér";
    gui_report_export_format => "Format:", "Format :", "Format:";
    gui_report_save_baseline => "Baseline…", "Référence…", "Basislinje…";
    gui_report_no_results => "No results yet — press Run to execute this report.", "Aucun résultat pour l'instant — appuyez sur Exécuter pour lancer ce rapport.", "Ingen resultater endnu — tryk på Kør for at køre denne rapport.";
    gui_report_running => "Running…", "Exécution…", "Kører…";
    // `{c}` is substituted with the expander caret *glyph* at draw time: the
    // GUI draws its icons from the Phosphor icon font, which a bare Unicode
    // triangle written here is not in -- it came out as a tofu box.
    gui_report_sort_hint => "Click to sort: ascending, descending, then back to run order", "Cliquez pour trier : croissant, décroissant, puis retour à l'ordre d'exécution", "Klik for at sortere: stigende, faldende og derefter tilbage til kørselsrækkefølgen";
    gui_report_cell_copy_full => "Copy full value", "Copier la valeur complète", "Kopiér fuld værdi";
    // The tooltip on a results column's drag handle. Both gestures are named
    // because the reset — double-click to hand the column back to the automatic
    // fitter — is not something a reader would guess from the handle alone.
    gui_report_col_resize_hint => "Drag to resize this column · double-click to auto-fit", "Glissez pour redimensionner cette colonne · double-cliquez pour l'ajuster automatiquement", "Træk for at ændre kolonnens bredde · dobbeltklik for automatisk tilpasning";
    // The results view's filter bar and metric cards. `RowFilter::label` is
    // deliberately English -- it names buttons in an exported document that has
    // no language -- so the in-app bar labels its own buttons from here.
    report_filter_all => "All", "Tout", "Alle";
    report_filter_failed => "Failed", "Échecs", "Fejlede";
    // The statistics panel beside the confusion matrices: both sides of a
    // comparison's STATISTICS, stated as a pair so the reader can see which
    // way a measurement moved without hunting across the grid's columns.
    report_stats_title => "Statistics", "Statistiques", "Statistik";
    report_stats_comparison => "Comparison", "Comparaison", "Sammenligning";
    report_stats_baseline => "Baseline", "Référence", "Basislinje";
    report_stats_total_time => "Total request time", "Temps de requête total", "Samlet anmodningstid";
    report_filter_differences => "Differences", "Différences", "Forskelle";
    report_filter_correct => "Correct", "Correctes", "Rigtige";
    report_filter_incorrect => "Incorrect", "Incorrect", "Forkerte";
    report_filter_regressions => "Regressions", "Régressions", "Regressioner";
    report_filter_waiting => "Waiting for pair", "En attente de la paire", "Venter på par";
    report_filter_improvements => "Improvements", "Améliorations", "Forbedringer";
    report_find_placeholder => "Find in rows…", "Rechercher dans les lignes…", "Søg i rækker…";
    report_rows_shown => "{shown} of {total} rows", "{shown} lignes sur {total}", "{shown} af {total} rækker";
    // The Source view's Ctrl+F bar. `{n}`/`{total}` count the match the caret is
    // on out of all of them; the hint doubles as the "how do I move" prompt,
    // because a find bar with no visible keys is a find bar people press Enter
    // at and hope.
    source_find_placeholder => "Find in script…", "Rechercher dans le script…", "Søg i scriptet…";
    source_find_position => "{n} of {total}", "{n} sur {total}", "{n} af {total}";
    source_find_none => "No matches", "Aucun résultat", "Ingen match";
    source_find_hint => "Enter / Shift+Enter to step, Esc to close", "Entrée / Maj+Entrée pour naviguer, Échap pour fermer", "Enter / Skift+Enter for at gå videre, Esc for at lukke";
    // The terminal results view's pinned summary: one metric line per scored
    // column, and the filter line `f` cycles. The GUI says the same things in
    // cards and buttons; a terminal has one line to say them in.
    // Sits in the results panel's title bar (not in the grid): it describes the
    // pane, and the key that changes it is named in the title's hint and in the
    // help overlay rather than repeated here on every screen.
    report_filter_title => "Filter: {f}, {r}", "Filtre\u{a0}: {f}, {r}", "Filter: {f}, {r}";
    report_metric_compared => "Compared", "Comparés", "Sammenlignet";
    report_metric_correct => "Correct", "Correctes", "Rigtige";
    report_metric_incorrect => "Incorrect", "Incorrects", "Forkerte";
    report_metric_accuracy => "Accuracy", "Exactitude", "Nøjagtighed";
    // How a run moved against its baseline. Accuracy alone can't tell two 98%
    // runs apart when one of them fixed three rows and broke three others.
    report_metric_movement => "Movement", "Évolution", "Bevægelse";
    report_metric_fixed => "Fixed", "Corrigés", "Rettede";
    report_metric_regressed => "Regressed", "Régressions", "Forværrede";
    report_metric_still_wrong => "Still wrong", "Toujours faux", "Stadig forkerte";
    report_metric_nothing_moved => "Nothing moved", "Rien n'a changé", "Intet flyttede sig";
    report_detail_title => "Row {n} details", "Détails de la ligne {n}", "Detaljer for række {n}";
    report_detail_close => "Close this row's details", "Fermer les détails de cette ligne", "Luk denne rækkes detaljer";
    report_detail_changed => "{c} — changed fields", "{c} — champs modifiés", "{c} — ændrede felter";
    chip_help_hdr_diff_fields => "DIFF_FIELDS — comma-separated field paths to show in differences, e.g. Overall, Raw.checks.face. A parent path includes its children. Omit to show all fields. Does not change report results.", "DIFF_FIELDS — chemins de champs à afficher dans les différences, séparés par des virgules, par ex. Overall, Raw.checks.face. Un chemin parent inclut ses enfants. Omettre pour tout afficher. Ne modifie pas les résultats du rapport.", "DIFF_FIELDS — kommaseparerede feltstier i forskelsvisningen, f.eks. Overall, Raw.checks.face. En overordnet sti inkluderer sine underfelter. Udelad for at vise alle felter. Ændrer ikke rapportresultaterne.";
    diag_diff_fields_empty => "diff_fields requires a comma-separated list of non-empty field paths; remove the setting to show all fields.", "diff_fields exige une liste de chemins de champs non vides séparés par des virgules ; supprimez le réglage pour tout afficher.", "diff_fields kræver en kommasepareret liste af ikke-tomme feltstier; fjern indstillingen for at vise alle felter.";
    report_detail_comparison => "What differed from the baseline", "Différences avec la référence", "Forskelle fra basislinjen";
    report_detail_field => "Field", "Champ", "Felt";
    report_matrix_caption => "Rows: ground truth. Columns: reported value. {n} scored row(s).", "Lignes\u{a0}: vérité terrain. Colonnes\u{a0}: valeur rapportée. {n} ligne(s) évaluée(s).", "Rækker: sandhed. Kolonner: rapporteret værdi. {n} bedømt(e) række(r).";
    report_matrix_all_matched => "Every scored row matched its ground truth.", "Chaque ligne évaluée correspond à sa vérité terrain.", "Alle bedømte rækker matchede deres sandhed.";
    help_report_matrix_cell => "Show the rows this count is made of", "Afficher les lignes qui composent ce total", "Vis de rækker, dette tal består af";
    help_report_filter => "Show only the rows this filter selects", "N'afficher que les lignes sélectionnées par ce filtre", "Vis kun de rækker, dette filter vælger";
    help_report_sort => "Sort the results by the cursor's column: ascending, descending, run order", "Trier les résultats par la colonne du curseur : croissant, décroissant, ordre d'exécution", "Sortér resultaterne efter markørens kolonne: stigende, faldende, kørselsrækkefølge";
    help_report_rerun_row => "Re-run the cursor's row and update it in place (e.g. after a transient failure)", "Relancer la ligne du curseur et la mettre à jour sur place (par ex. après une panne passagère)", "Kør markørens række igen og opdatér den på stedet (f.eks. efter en forbigående fejl)";
    help_report_mark_row => "Mark the cursor's row — a re-run then takes every marked row at once", "Marquer la ligne du curseur — une relance prend alors toutes les lignes marquées d'un coup", "Markér markørens række — en genkørsel tager så alle markerede rækker på én gang";
    help_report_rerun_failed => "Re-run every failed row the grid is showing", "Relancer toutes les lignes en échec affichées", "Kør alle de fejlede rækker, der vises, igen";
    // Git remote flow (used by remote.rs).
    gui_git_repo_url => "Repository URL", "URL du dépôt", "Lager-URL";
    gui_git_token => "Access token (optional)", "Jeton d'accès (facultatif)", "Adgangstoken (valgfrit)";
    gui_git_connect => "Connect", "Se connecter", "Forbind";
    gui_git_branches => "Branches", "Branches", "Grene";
    gui_git_tags => "Tags", "Étiquettes", "Tags";
    gui_git_browse_files => "Browse files", "Parcourir les fichiers", "Gennemse filer";
    gui_git_back => "Back", "Retour", "Tilbage";
    gui_git_next => "Next", "Suivant", "Næste";
    gui_git_tag => "Tag", "Étiquette", "Tag";
    gui_git_existing_branch => "Use an existing branch…", "Utiliser une branche existante…", "Brug en eksisterende gren…";
    gui_git_saved => "Saved to Git.", "Enregistré sur Git.", "Gemt til Git.";
    // -- Postman bulk import ------------------------------------------------
    postman_busy_listing => "Listing your Postman workspaces…", "Liste des espaces de travail Postman…", "Henter dine Postman-workspaces…";
    postman_busy_planning => "Checking what that workspace holds…", "Vérification du contenu de cet espace de travail…", "Undersøger hvad dette workspace indeholder…";
    postman_busy_downloading => "Downloading from Postman…", "Téléchargement depuis Postman…", "Henter fra Postman…";
    postman_err_key_required => "A Postman API key is needed.", "Une clé d'API Postman est nécessaire.", "Der kræves en Postman-API-nøgle.";
    postman_err_key_ref => "Could not resolve that reference. Check it, and that op / aws is installed and signed in.", "Impossible de résoudre cette référence. Vérifiez-la, ainsi que l’installation et la connexion de op / aws.", "Kunne ikke slå referencen op. Tjek den, og at op / aws er installeret og logget ind.";
    postman_err_bad_workspace => "That is not a workspace id or a Postman workspace address.", "Ce n'est ni un identifiant d'espace de travail ni une adresse d'espace de travail Postman.", "Det er hverken et workspace-id eller en Postman-workspace-adresse.";
    postman_err_dest_required => "Choose a folder to import into.", "Choisissez un dossier de destination.", "Vælg en mappe at importere til.";
    postman_err_nothing_selected => "Choose collections, environments, or both.", "Choisissez les collections, les environnements, ou les deux.", "Vælg samlinger, miljøer eller begge dele.";
    postman_err_no_workspace => "No workspace was chosen.", "Aucun espace de travail n'a été choisi.", "Der blev ikke valgt noget workspace.";
    postman_err_no_workspaces => "This key can see no workspaces. A key carries its owner’s access, so check your Postman account is a member.", "Cette clé ne voit aucun espace de travail. Une clé porte les accès de son propriétaire : vérifiez que votre compte Postman en est membre.", "Denne nøgle kan ikke se nogen workspaces. En nøgle bærer ejerens adgang, så tjek at din Postman-konto er medlem.";
    postman_err_worker_ended => "The import stopped unexpectedly.", "L'importation s'est arrêtée de façon inattendue.", "Importen stoppede uventet.";
    postman_word_collection => "collection", "collection", "samling";
    postman_word_collections => "collections", "collections", "samlinger";
    postman_word_environment => "environment", "environnement", "miljø";
    postman_word_environments => "environments", "environnements", "miljøer";
    postman_word_workspace => "workspace", "espace de travail", "workspace";
    postman_word_workspaces => "workspaces", "espaces de travail", "workspaces";
    postman_unit_seconds => "seconds", "secondes", "sekunder";
    postman_unit_minutes => "minutes", "minutes", "minutter";
    postman_title => "Import from Postman", "Importer depuis Postman", "Importér fra Postman";
    postman_connect_hint => "Enter connect · Esc cancel", "Entrée connecter · Échap annuler", "Enter forbind · Esc annuller";
    postman_key_label => "API key", "Clé d’API", "API-nøgle";
    postman_key_source_label => "Key from", "Clé depuis", "Nøgle fra";
    postman_key_source_paste => "Typed here", "Saisie directe", "Indtastet her";
    postman_key_source_op => "1Password", "1Password", "1Password";
    postman_key_source_ssm => "AWS Parameter Store", "AWS Parameter Store", "AWS Parameter Store";
    postman_key_source_env => "Environment variable", "Variable d'environnement", "Miljøvariabel";
    postman_key_label_op => "1Password item", "Élément 1Password", "1Password-element";
    postman_key_label_ssm => "Parameter", "Paramètre", "Parameter";
    postman_key_label_env => "Variable", "Variable", "Variabel";
    postman_key_hint_op => "vault/item/field", "coffre/élément/champ", "boks/element/felt";
    postman_key_hint_ssm => "e.g. /team/postman/api-key", "ex. /team/postman/api-key", "f.eks. /team/postman/api-key";
    postman_key_hint_env => "e.g. POSTMAN_API_KEY", "ex. POSTMAN_API_KEY", "f.eks. POSTMAN_API_KEY";
    postman_key_hint => "PMAK-…", "PMAK-…", "PMAK-…";
    postman_key_help_op => "PaperBoy reads the key from 1Password each time it runs, so no key is kept here. Needs the 1Password CLI (op) installed.", "PaperBoy lit la clé dans 1Password à chaque exécution ; aucune clé n'est conservée ici. Nécessite la CLI 1Password (op).", "PaperBoy læser nøglen fra 1Password ved hver kørsel, så ingen nøgle gemmes her. Kræver 1Password-CLI'en (op) installeret.";
    postman_key_help_ssm => "PaperBoy reads the key from AWS Parameter Store each time it runs, so no key is kept here. Needs the AWS CLI installed.", "PaperBoy lit la clé dans AWS Parameter Store à chaque exécution ; aucune clé n'est conservée ici. Nécessite la CLI AWS.", "PaperBoy læser nøglen fra AWS Parameter Store ved hver kørsel, så ingen nøgle gemmes her. Kræver AWS-CLI'en installeret.";
    postman_key_help_env => "PaperBoy reads the key from this environment variable each time it runs, so no key is kept here.", "PaperBoy lit la clé dans cette variable d'environnement à chaque exécution ; aucune clé n'est conservée ici.", "PaperBoy læser nøglen fra denne miljøvariabel ved hver kørsel, så ingen nøgle gemmes her.";
    postman_key_help_paste => "Used as typed, for this import only. Postman makes these under Settings → API keys.", "Utilisée telle quelle, pour cet import uniquement. Postman les crée dans Paramètres → Clés d'API.", "Bruges som indtastet, kun til denne import. Postman opretter dem under Indstillinger → API-nøgler.";
    postman_workspace_label => "Workspace", "Espace de travail", "Workspace";
    postman_workspace_hint => "leave blank to choose from a list", "laisser vide pour choisir dans une liste", "lad stå tom for at vælge fra en liste";
    postman_base_url_label => "API host", "Hôte de l’API", "API-vært";
    postman_base_url_hint => "api.getpostman.com · EU: api.eu.postman.com", "api.getpostman.com · UE : api.eu.postman.com", "api.getpostman.com · EU: api.eu.postman.com";
    postman_pick_workspace => "Choose a workspace", "Choisissez un espace de travail", "Vælg et workspace";
    postman_pick_workspace_hint => "Type to filter · Enter select · Ctrl+A import all · Esc cancel", "Filtrer en tapant · Entrée choisir · Ctrl+A tout importer · Échap annuler", "Skriv for at filtrere · Enter vælg · Ctrl+A importér alle · Esc annuller";
    postman_all_workspaces => "All workspaces", "Tous les espaces de travail", "Alle workspaces";
    postman_import_all => "Import all", "Tout importer", "Importér alle";
    postman_import_all_note => "Every workspace shown is imported, each into its own folder inside the destination. Listing them all costs two API calls per workspace.", "Chaque espace de travail affiché est importé, chacun dans son propre dossier au sein de la destination. Les lister tous coûte deux appels d'API par espace de travail.", "Hvert viste workspace importeres, hver i sin egen mappe inde i destinationen. At liste dem alle koster to API-kald pr. workspace.";
    postman_ws_skipped => "could not be listed and were skipped", "n'ont pas pu être listés et ont été ignorés", "kunne ikke listes og blev sprunget over";
    postman_include_collections => "Collections", "Collections", "Samlinger";
    postman_include_environments => "Environments", "Environnements", "Miljøer";
    postman_dest_label => "Import into", "Importer dans", "Importér til";
    postman_dest_unset => "(no folder chosen)", "(aucun dossier choisi)", "(ingen mappe valgt)";
    postman_browse => "[Enter to choose…]", "[Entrée pour choisir…]", "[Enter for at vælge…]";
    postman_dest_folder => "Import into", "Importer dans", "Importér til";
    postman_options_hint_dest => "Enter choose folder · Esc back", "Entrée choisir le dossier · Échap retour", "Enter vælg mappe · Esc tilbage";
    postman_options_hint_toggle => "Space toggle · Esc back", "Espace basculer · Échap retour", "Mellemrum slå til/fra · Esc tilbage";
    postman_options_hint_import => "Enter import · Esc back", "Entrée importer · Échap retour", "Enter importér · Esc tilbage";
    postman_format_label => "Format", "Format", "Format";
    postman_format_raw => "Postman JSON (keeps everything)", "JSON Postman (conserve tout)", "Postman-JSON (bevarer alt)";
    postman_format_hurl => "Convert to Hurl (.hurl and .vars)", "Convertir en Hurl (.hurl et .vars)", "Konvertér til Hurl (.hurl og .vars)";
    postman_format_hurl_note => "Anything that could not be converted is listed in a notes file saved with the import.", "Tout ce qui n'a pas pu être converti est listé dans un fichier de notes enregistré avec l'import.", "Alt, der ikke kunne konverteres, listes i en notefil, der gemmes sammen med importen.";
    postman_overwrite => "Replace the folder if it already exists", "Remplacer le dossier s'il existe déjà", "Erstat mappen hvis den allerede findes";
    postman_confirm_title => "Ready to import", "Prêt à importer", "Klar til at importere";
    postman_error_hint => "Esc back", "Échap retour", "Esc tilbage";
    postman_confirm_hint => "Enter import · Esc back", "Entrée importer · Échap retour", "Enter importér · Esc tilbage";
    postman_preview_action => "Preview", "Aperçu", "Forhåndsvis";
    postman_preview_cached => "Preview (already read)", "Aperçu (déjà lu)", "Forhåndsvis (allerede læst)";
    postman_preview_title => "What this collection holds", "Contenu de cette collection", "Hvad denne samling indeholder";
    postman_preview_busy => "Reading the collection…", "Lecture de la collection…", "Læser samlingen…";
    postman_preview_cost => "Reading one costs a single API call; each is remembered once read.", "En lire une coûte un seul appel d'API ; chacune est mémorisée une fois lue.", "At læse én koster ét enkelt API-kald; hver huskes, når den er læst.";
    postman_preview_empty => "This collection has no requests.", "Cette collection ne contient aucune requête.", "Denne samling har ingen forespørgsler.";
    postman_preview_requests => "requests", "requêtes", "forespørgsler";
    postman_preview_notes => "Would not convert exactly:", "Ne se convertirait pas exactement :", "Ville ikke blive konverteret nøjagtigt:";
    postman_preview_hint => "↑↓ choose · p preview · Enter import · Esc back", "↑↓ choisir · p aperçu · Entrée importer · Échap retour", "↑↓ vælg · p forhåndsvis · Enter importér · Esc tilbage";
    postman_preview_close_hint => "↑↓ scroll · Esc close", "↑↓ défiler · Échap fermer", "↑↓ rul · Esc luk";
    postman_preview_untitled => "(untitled)", "(sans titre)", "(uden titel)";
    postman_ws_peek_cost => "Expanding a workspace lists its collections: a single API call, remembered once read.", "Déplier un espace de travail liste ses collections\u{a0}: un seul appel d'API, mémorisé une fois lu.", "At folde et workspace ud viser dets samlinger: ét enkelt API-kald, som huskes, når det er læst.";
    postman_ws_peek_busy => "Reading the workspace…", "Lecture de l'espace de travail…", "Læser workspacet…";
    postman_ws_peek_empty => "This workspace has no collections.", "Cet espace de travail ne contient aucune collection.", "Dette workspace har ingen samlinger.";
    postman_rate_limit_note => "Paced to stay inside Postman’s rate limit.", "Rythme adapté à la limite de débit de Postman.", "Tempo tilpasset Postmans hastighedsgrænse.";
    postman_background => "Importing from Postman", "Import depuis Postman", "Importerer fra Postman";
    postman_background_button => "Continue in the background", "Continuer en arrière-plan", "Fortsæt i baggrunden";
    postman_background_hint => "Put this away and keep working; the import carries on and reappears when it needs you.", "Masquer et continuer à travailler ; l'import se poursuit et réapparaît s'il a besoin de vous.", "Læg denne væk og arbejd videre; importen fortsætter og dukker op igen, når den har brug for dig.";
    postman_background_reveal => "Click to show the import", "Cliquez pour afficher l'import", "Klik for at vise importen";
    postman_estimate => "About", "Environ", "Cirka";
    postman_budget_warning => "This would use a large share of this account's remaining monthly API budget.", "Cela consommerait une grande partie du budget d'API mensuel restant de ce compte.", "Dette ville bruge en stor del af kontoens resterende månedlige API-budget.";
    postman_waiting_paced => "Pausing to stay within Postman's rate limit", "Pause pour respecter la limite de débit de Postman", "Pauser for at holde sig inden for Postmans hastighedsgrænse";
    postman_waiting_limited => "Postman asked us to wait", "Postman nous a demandé d'attendre", "Postman bad os vente";
    postman_remaining => "left", "restant", "tilbage";
    postman_recent_hint => "↓ saved references", "↓ références enregistrées", "↓ gemte referencer";
    postman_recent_pick_hint => "Enter fill · Esc close", "Entrée remplir · Échap fermer", "Enter udfyld · Esc luk";
    postman_budget_label => "Postman allowance", "Quota Postman", "Postman-kvote";
    postman_budget_window => "calls left before reset", "appels restants avant réinitialisation", "kald tilbage før nulstilling";
    postman_budget_month => "left this month", "restants ce mois-ci", "tilbage denne måned";
    postman_budget_pace => "one call every", "un appel toutes les", "ét kald hver";
    postman_done_title => "Import complete", "Importation terminée", "Import fuldført";
    postman_done_opened => "It is open in a new workspace tab — choose a collection on the left to see its requests.", "Il est ouvert dans un nouvel onglet d'espace de travail — choisissez une collection à gauche pour voir ses requêtes.", "Den er åben i en ny arbejdsområdefane — vælg en samling til venstre for at se dens forespørgsler.";
    postman_done_saved_to => "Saved to", "Enregistré dans", "Gemt i";
    postman_skipped => "could not be fetched and were skipped", "n'ont pas pu être récupérés et ont été ignorés", "kunne ikke hentes og blev sprunget over";
    postman_notes_written => "Some things could not be converted to Hurl — see CONVERSION-NOTES.md in the imported folder.", "Certains éléments n'ont pas pu être convertis en Hurl — voir CONVERSION-NOTES.md dans le dossier importé.", "Nogle ting kunne ikke konverteres til Hurl — se CONVERSION-NOTES.md i den importerede mappe.";
    postman_start => "Import", "Importer", "Importér";
    gui_git_filter => "Filter", "Filtrer", "Filter";
    gui_git_load => "Load", "Charger", "Indlæs";
    gui_git_save => "Save", "Enregistrer", "Gem";
    gui_git_branch => "Branch", "Branche", "Gren";
    gui_git_path => "Path in repo", "Chemin dans le dépôt", "Sti i lageret";
    gui_git_commit_message => "Commit message", "Message de commit", "Commit-besked";
    gui_git_show_all_files => "Show all files", "Afficher tous les fichiers", "Vis alle filer";
    gui_git_pick_ref => "Pick a branch or tag", "Choisir une branche ou une étiquette", "Vælg en gren eller et tag";
    gui_git_load_title => "Load from Git", "Charger depuis Git", "Indlæs fra Git";
    gui_git_save_collection_title => "Save collection to Git", "Enregistrer la collection sur Git", "Gem samling til Git";
    gui_git_save_workspace_title => "Save workspace to Git", "Enregistrer l'espace de travail sur Git", "Gem workspace til Git";
    gui_git_save_report_title => "Save report to Git", "Enregistrer le rapport sur Git", "Gem rapport til Git";
    gui_git_fetched_at => "Fetched at", "Récupéré à", "Hentet ved";
    gui_git_no_files => "No .hurl or .vars files match. Enable “Show all files” to browse everything.", "Aucun fichier .hurl ou .vars ne correspond. Activez « Afficher tous les fichiers » pour tout parcourir.", "Ingen .hurl- eller .vars-filer matcher. Slå “Vis alle filer” til for at gennemse alt.";
    gui_git_checkout_gone => "The temporary checkout was cleaned up. Go Back and Browse files again to retry.", "L'extraction temporaire a été nettoyée. Revenez en arrière et parcourez à nouveau les fichiers pour réessayer.", "Den midlertidige udtjekning blev ryddet op. Gå tilbage og gennemse filer igen for at prøve igen.";
    gui_git_err_no_file => "No file was selected.", "Aucun fichier n'a été sélectionné.", "Ingen fil blev valgt.";
    gui_git_err_no_ref => "No branch or tag was selected.", "Aucune branche ou étiquette n'a été sélectionnée.", "Ingen gren eller tag blev valgt.";
    gui_git_err_not_env => "The selected file is not a valid .vars environment.", "Le fichier sélectionné n'est pas un environnement .vars valide.", "Den valgte fil er ikke et gyldigt .vars-miljø.";
    gui_git_err_not_collection => "The selected file is not a valid collection.", "Le fichier sélectionné n'est pas une collection valide.", "Den valgte fil er ikke en gyldig samling.";
    gui_git_err_collection_missing => "Collection not found.", "Collection introuvable.", "Samling ikke fundet.";
    gui_git_err_collection_closed => "Collection was closed before the save finished.", "La collection a été fermée avant la fin de l'enregistrement.", "Samlingen blev lukket, før lagringen var færdig.";
    gui_git_err_url_required => "Repository URL is required.", "L'URL du dépôt est requise.", "Lager-URL er påkrævet.";
    gui_git_err_pick_ref_first => "Choose a branch or tag first.", "Choisissez d'abord une branche ou une étiquette.", "Vælg først en gren eller et tag.";
    gui_git_err_browse_again => "Browse files again before loading.", "Parcourez à nouveau les fichiers avant de charger.", "Gennemse filer igen før indlæsning.";
    gui_git_err_pick_file => "Choose a file to load.", "Choisissez un fichier à charger.", "Vælg en fil at indlæse.";
    gui_git_err_path_required => "Path in repository is required.", "Le chemin dans le dépôt est requis.", "Sti i lageret er påkrævet.";
    gui_git_err_path_relative => "Path must be relative and must not contain “..”.", "Le chemin doit être relatif et ne doit pas contenir « .. ».", "Stien skal være relativ og må ikke indeholde “..”.";
    gui_git_load_report_title => "Load report from Git", "Charger un rapport depuis Git", "Indlæs rapport fra Git";
    gui_git_load_workspace_title => "Load workspace from Git", "Charger un espace de travail depuis Git", "Indlæs workspace fra Git";
    gui_git_ws_pick_filter => "Choose which files to download. Nothing else in the repository is ever fetched.", "Choisissez les fichiers à télécharger. Rien d'autre dans le dépôt n'est jamais récupéré.", "Vælg hvilke filer der skal hentes. Intet andet i lageret bliver nogensinde hentet.";
    gui_git_ws_match_count => "{n} of {total} files match", "{n} fichiers sur {total} correspondent", "{n} af {total} filer matcher";
    gui_git_ws_download => "Download", "Télécharger", "Hent";
    gui_git_ws_storage_title => "Keep this workspace?", "Conserver cet espace de travail ?", "Behold dette workspace?";
    gui_git_ws_folder_name => "Folder name", "Nom du dossier", "Mappenavn";
    gui_git_err_ws_no_matches => "No files in this repository matched that filter.", "Aucun fichier de ce dépôt ne correspond à ce filtre.", "Ingen filer i dette lager matchede det filter.";
    gui_git_err_ws_name_required => "A folder name is required.", "Un nom de dossier est requis.", "Et mappenavn er påkrævet.";
    gui_git_err_ws_exists => "That folder already exists — choose another name.", "Ce dossier existe déjà — choisissez un autre nom.", "Den mappe findes allerede — vælg et andet navn.";
    gui_close_git_workspace_title => "Close downloaded workspace", "Fermer l'espace de travail téléchargé", "Luk downloadet workspace";
    gui_workspace_reload_title => "Workspace files are missing", "Les fichiers de l'espace de travail sont introuvables", "Workspace-filer mangler";
    gui_workspace_reload_yes => "Redownload", "Retélécharger", "Hent igen";
    gui_workspace_reload_no => "Leave it empty", "Le laisser vide", "Lad den være tom";

    // ── Report validation ────────────────────────────────────────────────
    // These read in the terms of whatever front-end is showing them (a
    // "collection setting", not a `# collection:` header), because the block
    // editor never shows the source syntax the directive is written in.
    // `{}` placeholders are filled in order by `fill`.
    diag_collection_unset => "No collection chosen — a report has nothing to run against until one is set.", "Aucune collection choisie — un rapport n'a rien à exécuter tant qu'aucune n'est définie.", "Ingen samling valgt — en rapport har intet at køre mod, før en er sat.";
    diag_output_unsupported => "Unsupported output format '{}' — supported formats are {}.", "Format de sortie '{}' non pris en charge — les formats acceptés sont {}.", "Outputformatet '{}' understøttes ikke — de understøttede formater er {}.";
    diag_duplicate_column => "Two columns are both headed '{}' — give each one a distinct name with AS.", "Deux colonnes portent le même titre '{}' — donnez à chacune un nom distinct avec AS.", "To kolonner har begge overskriften '{}' — giv hver af dem et særskilt navn med AS.";
    diag_labels_malformed => "The label setting '{}' declares nothing — write it as 'Name = synonym, synonym'.", "Le réglage d'étiquettes '{}' ne déclare rien — écrivez-le sous la forme 'Nom = synonyme, synonyme'.", "Etiketindstillingen '{}' erklærer ingenting — skriv den som 'Navn = synonym, synonym'.";
    diag_labels_conflict => "'{}' is claimed by both '{}' and '{}' — it counts as '{}'.", "'{}' est revendiqué à la fois par '{}' et '{}' — il compte comme '{}'.", "'{}' hævdes af både '{}' og '{}' — den tælles som '{}'.";
    diag_branch_truth_conflict => "Column '{}' has conflicting conditional TRUTH declarations. Use the same truth template everywhere, or report outside IF/TRY.", "La colonne '{}' a des déclarations TRUTH conditionnelles incompatibles. Utilisez le même modèle partout ou placez REPORT hors de IF/TRY.", "Kolonnen '{}' har modstridende betingede TRUTH-deklarationer. Brug samme skabelon overalt, eller placer REPORT uden for IF/TRY.";
    diag_truth_empty => "Column '{}' has an empty ground truth, so it will never be scored.", "La colonne '{}' a une vérité terrain vide, elle ne sera donc jamais évaluée.", "Kolonnen '{}' har en tom grundsandhed, så den bliver aldrig vurderet.";
    diag_truth_on_image => "Column '{}' is shown as a picture, so its ground truth compares the address of the picture rather than what it shows.", "La colonne '{}' est affichée comme une image, sa vérité terrain compare donc l'adresse de l'image plutôt que son contenu.", "Kolonnen '{}' vises som et billede, så dens grundsandhed sammenligner billedets adresse frem for det, det viser.";
    diag_environment_unset => "The environment setting is empty — either name an environment or remove the setting.", "Le réglage d'environnement est vide — nommez un environnement ou supprimez le réglage.", "Miljøindstillingen er tom — navngiv et miljø, eller fjern indstillingen.";
    diag_environment_not_loaded => "Environment '{}' is not loaded.", "L'environnement '{}' n'est pas chargé.", "Miljøet '{}' er ikke indlæst.";
    diag_baseline_ignored => "The baseline setting is ignored, because this report already compares a BASELINE environment with COMPARISON environments.", "Le réglage baseline est ignoré, car ce rapport compare déjà un environnement BASELINE à des environnements COMPARISON.", "Baseline-indstillingen ignoreres, fordi denne rapport allerede sammenligner et BASELINE-miljø med COMPARISON-miljøer.";
    diag_baseline_missing => "The baseline snapshot '{}' was not found at {}.", "L'instantané baseline '{}' est introuvable à {}.", "Baseline-øjebliksbilledet '{}' blev ikke fundet på {}.";
    diag_no_columns => "This report emits no columns, so it will produce an empty table — attach REPORT to a request to make it one.", "Ce rapport ne produit aucune colonne, il donnera donc un tableau vide — attachez REPORT à une requête pour en créer une.", "Denne rapport udsender ingen kolonner, så den giver en tom tabel — sæt REPORT på en forespørgsel for at lave en.";
    diag_collection_not_loaded => "The collection isn't loaded, so request names can't be checked yet.", "La collection n'est pas chargée, les noms de requêtes ne peuvent donc pas encore être vérifiés.", "Samlingen er ikke indlæst, så forespørgselsnavne kan ikke tjekkes endnu.";
    report_environment_missing => "Environment '{}' is not loaded or available in an open workspace.", "L'environnement '{}' n'est ni chargé ni disponible dans un espace de travail ouvert.", "Miljøet '{}' er ikke indlæst eller tilgængeligt i et åbent arbejdsområde.";
    report_environment_ambiguous => "Environment '{}' matches several files: {}. Open the intended file in the Environments panel before running.", "L'environnement '{}' correspond à plusieurs fichiers : {}. Ouvrez le fichier voulu dans le panneau Environnements avant l'exécution.", "Miljøet '{}' matcher flere filer: {}. Åbn den ønskede fil i miljøpanelet før kørsel.";
    report_environment_unreadable => "Cannot read environment '{}' from '{}': {}", "Impossible de lire l'environnement '{}' depuis '{}' : {}", "Kan ikke læse miljøet '{}' fra '{}': {}";
    report_environment_unresolved => "Environment '{}' has unresolved provider values: {}. Resolve them before running.", "L'environnement '{}' contient des valeurs de fournisseur non résolues : {}. Résolvez-les avant l'exécution.", "Miljøet '{}' har uafklarede udbyderværdier: {}. Hent dem før kørsel.";
    diag_list_shadowed => "LIST '{}' hides an earlier list of the same name.", "LIST '{}' masque une liste antérieure du même nom.", "LIST '{}' skjuler en tidligere liste med samme navn.";
    run_conditional_undefined => "IF references undefined variable '{}'.", "IF référence la variable non définie « {} ».", "IF henviser til den udefinerede variabel '{}'.";
    run_rethrow_outside => "RETHROW requires an active RECOVER block.", "RETHROW nécessite un bloc RECOVER actif.", "RETHROW kræver en aktiv RECOVER-blok.";
    run_branch_shape => "IF/TRY bodies must be row-local: requests, reports, assignments, CACHE, CLEANUP, or nested IF/TRY.", "Les blocs IF/TRY doivent rester dans une ligne : requêtes, rapports, affectations, CACHE, CLEANUP ou IF/TRY imbriqués.", "IF/TRY skal blive inden for én række: forespørgsler, rapporter, tildelinger, CACHE, CLEANUP eller indlejret IF/TRY.";
    cache_error => "Cache {}: {}", "Cache {} : {}", "Cache {}: {}";
    cache_event => "Cache {}: {}", "Cache {} : {}", "Cache {}: {}";
    cache_hit => "hit", "réutilisé", "genbrugt";
    cache_prepared => "prepared", "préparé", "forberedt";
    cache_refreshed => "refreshed", "actualisé", "opdateret";
    cache_invalidated => "invalidated", "invalidé", "ugyldiggjort";
    cache_interrupted => "Cache operation interrupted.", "Opération de cache interrompue.", "Cachehandlingen blev afbrudt.";
    diag_cache_duplicate => "Cache name '{}' is already declared in this scope.", "Le cache '{}' est déjà déclaré dans cette portée.", "Cachenavnet '{}' er allerede erklæret i dette område.";
    diag_cache_unknown => "Cache '{}' must be declared and evaluated before this operation.", "Le cache '{}' doit être déclaré et évalué avant cette opération.", "Cache '{}' skal erklæres og evalueres før denne handling.";
    diag_cache_shape => "Cache '{}' preparation permits only requests, assignments, IF/TRY and RETHROW.", "La préparation du cache '{}' autorise uniquement les requêtes, affectations, IF/TRY et RETHROW.", "Forberedelse af cache '{}' tillader kun forespørgsler, tildelinger, IF/TRY og RETHROW.";
    diag_cache_persist => "Cache '{}' requires distinct PERSIST identifiers and a valid cache name.", "Le cache '{}' exige des identifiants PERSIST distincts et un nom de cache valide.", "Cache '{}' kræver forskellige PERSIST-identifikatorer og et gyldigt cachenavn.";
    diag_failure_selector => "Invalid recovery selector '{{{}}}'. Use message, http_status, headers.<name> or body.<field>.", "Sélecteur de récupération '{{{}}}' invalide. Utilisez message, http_status, headers.<nom> ou body.<champ>.", "Ugyldig gendannelsesvælger '{{{}}}'. Brug message, http_status, headers.<navn> eller body.<felt>.";
    run_recovered => "Recovered: {}", "Erreur traitée : {}", "Håndteret fejl: {}";
    diag_image_max_edge_invalid => "PRELUDE_IMAGE_MAX_EDGE is '{}', which is not a whole number of pixels of at least {}; the built-in default is used instead.", "PRELUDE_IMAGE_MAX_EDGE vaut « {} », qui n'est pas un nombre entier de pixels d'au moins {} ; la valeur par défaut intégrée est utilisée à la place.", "PRELUDE_IMAGE_MAX_EDGE er '{}', hvilket ikke er et helt antal pixels på mindst {}; den indbyggede standardværdi bruges i stedet.";
    diag_image_quality_invalid => "PRELUDE_IMAGE_QUALITY is '{}', which is not a whole number between 1 and 100; the built-in default is used instead.", "PRELUDE_IMAGE_QUALITY vaut « {} », qui n'est pas un nombre entier entre 1 et 100 ; la valeur par défaut intégrée est utilisée à la place.", "PRELUDE_IMAGE_QUALITY er '{}', hvilket ikke er et helt tal mellem 1 og 100; den indbyggede standardværdi bruges i stedet.";
    diag_env_ref_not_in_scope => "ENVS names an environment through '{}', but nothing in scope where the clause is written binds it — declare a PARAM, use a loop variable, or name the environment outright ('{}').", "ENVS désigne un environnement via « {} », mais rien dans la portée où la clause est écrite ne le définit — déclarez un PARAM, utilisez une variable de boucle, ou nommez l'environnement directement (« {} »).", "ENVS navngiver et miljø via '{}', men intet i det omfang, hvor sætningen står, binder det — erklær en PARAM, brug en løkkevariabel, eller navngiv miljøet direkte ('{}').";
    diag_env_ref_default_not_loaded => "ENVS names '{}', which currently means '{}' — an environment that isn't loaded.", "ENVS désigne « {} », qui signifie actuellement « {} » — un environnement qui n'est pas chargé.", "ENVS navngiver '{}', som i øjeblikket betyder '{}' — et miljø, der ikke er indlæst.";
    param_pick_path => "Pick a value for this parameter…", "Choisissez une valeur pour ce paramètre…", "Vælg en værdi til denne parameter…";
    param_row_required => "needs a value", "doit être renseigné", "kræver en værdi";
    param_blocked_hint => "Fill in the values marked above before running.", "Renseignez les valeurs signalées ci-dessus avant de lancer.", "Udfyld de markerede værdier ovenfor, før du kører.";
    param_run_settings_first => "This report asks for some values — check them, then run again to start.", "Ce rapport demande des valeurs : vérifiez-les, puis relancez pour démarrer.", "Denne rapport beder om nogle værdier — tjek dem, og kør igen for at starte.";
    param_none_declared => "This report doesn't ask for anything before it runs.", "Ce rapport ne demande rien avant de s'exécuter.", "Denne rapport beder ikke om noget, før den kører.";
    param_view_title => "Run settings", "Paramètres d'exécution", "Kørselsindstillinger";
    param_view_lead => "Set the values this run will use.", "Définissez les valeurs utilisées par cette exécution.", "Angiv de værdier, denne kørsel skal bruge.";
    param_view_hint => "Enter set  r run  d preview  Esc cancel", "Entrée définir  r exécuter  d aperçu  Échap annuler", "Enter angiv  r kør  d forhåndsvis  Esc annullér";
    param_summary_prefix => "Run settings", "Paramètres d'exécution", "Kørselsindstillinger";
    param_summary_hint => "p to change", "p pour modifier", "p for at ændre";
    param_changed_since_run => "changed since this run", "modifié depuis cette exécution", "ændret siden denne kørsel";
    param_previewed_with => "Previewed with", "Aperçu avec", "Forhåndsvist med";
    param_result_ran_with => "The table below was run with {}.", "Le tableau ci-dessous a été exécuté avec {}.", "Tabellen nedenfor blev kørt med {}.";
    param_value_unset => "(not set)", "(non renseigné)", "(ikke angivet)";
    param_open_hint => "p run settings", "p paramètres d'exécution", "p kørselsindstillinger";
    param_required => "'{}' has no value and no default — set it before running (--param {}=…).", "« {} » n'a ni valeur ni valeur par défaut — renseignez-le avant d'exécuter (--param {}=…).", "'{}' har hverken en værdi eller en standardværdi — angiv den før kørslen (--param {}=…).";
    param_not_a_choice => "'{}' was given '{}', which isn't one of its choices ({}).", "« {} » a reçu « {} », qui ne fait pas partie de ses choix ({}).", "'{}' fik '{}', som ikke er et af dens valg ({}).";
    param_not_a_number => "'{}' was given '{}', which isn't a number.", "« {} » a reçu « {} », qui n'est pas un nombre.", "'{}' fik '{}', som ikke er et tal.";
    diag_param_not_in_prelude => "PARAM '{}' comes too late to be offered before the run — move it above the first step.", "Le PARAM '{}' arrive trop tard pour être proposé avant l'exécution — placez-le au-dessus de la première étape.", "PARAM '{}' kommer for sent til at kunne tilbydes før kørslen — flyt den op over det første trin.";
    diag_param_duplicate => "PARAM '{}' is declared more than once.", "Le PARAM '{}' est déclaré plusieurs fois.", "PARAM '{}' er erklæret mere end én gang.";
    diag_param_prompt_clash => "Two parameters both ask for '{}' — give one of them a LABEL of its own.", "Deux paramètres demandent tous deux « {} » — donnez à l'un d'eux un LABEL qui lui soit propre.", "To parametre beder begge om '{}' — giv den ene sit eget LABEL.";
    diag_param_no_choices => "PARAM '{}' is a CHOICE with nothing to choose from.", "Le PARAM '{}' est un CHOICE sans aucun choix.", "PARAM '{}' er et CHOICE uden noget at vælge imellem.";
    diag_param_bad_choice => "PARAM '{}' has default '{}', which isn't one of its choices ({}).", "Le PARAM '{}' a la valeur par défaut '{}', qui ne fait pas partie de ses choix ({}).", "PARAM '{}' har standardværdien '{}', som ikke er et af dens valg ({}).";
    diag_param_not_a_number => "PARAM '{}' has default '{}', which isn't a number.", "Le PARAM '{}' a la valeur par défaut '{}', qui n'est pas un nombre.", "PARAM '{}' har standardværdien '{}', som ikke er et tal.";
    diag_param_env_not_loaded => "PARAM '{}' defaults to environment '{}', which isn't loaded — pick another before running.", "Le PARAM '{}' utilise par défaut l'environnement '{}', qui n'est pas chargé — choisissez-en un autre avant d'exécuter.", "PARAM '{}' bruger som standard miljøet '{}', som ikke er indlæst — vælg et andet før kørslen.";
    diag_show_unknown => "SHOW field '{}' on request '{}' isn't a field that request produces, so it will be ignored.", "Le champ SHOW '{}' de la requête '{}' n'est pas un champ produit par cette requête, il sera donc ignoré.", "SHOW-feltet '{}' på forespørgslen '{}' er ikke et felt, den forespørgsel producerer, så det ignoreres.";
    diag_show_hide_conflict => "Field '{}' is in both SHOW and HIDE — these conflict.", "Le champ '{}' figure à la fois dans SHOW et HIDE — ces clauses sont contradictoires.", "Feltet '{}' er både i SHOW og HIDE — de er i konflikt.";
    diag_hide_unknown => "HIDE field '{}' on request '{}' isn't a field that request produces.", "Le champ HIDE '{}' de la requête '{}' n'est pas un champ produit par cette requête.", "HIDE-feltet '{}' på forespørgslen '{}' er ikke et felt, den forespørgsel producerer.";
    diag_request_ambiguous_title => "Request '{}' is ambiguous — {} requests share that title.", "La requête '{}' est ambiguë — {} requêtes portent ce titre.", "Forespørgslen '{}' er tvetydig — {} forespørgsler deler den titel.";
    // A *step* is one execution of a request, and its name is the unit of
    // identity: what a dependency clause refers to and what qualifies a capture
    // reference. Step names are therefore identifiers, while request names stay
    // path-like — hence a rule that a request name does not have to satisfy.
    diag_step_name_invalid => "Step name '{}' isn't a valid name — it must start with a letter or underscore, then letters, digits or underscores.", "Le nom d'étape '{}' n'est pas valide — il doit commencer par une lettre ou un tiret bas, puis des lettres, chiffres ou tirets bas.", "Trinnavnet '{}' er ikke gyldigt — det skal begynde med et bogstav eller en understreg og derefter kun indeholde bogstaver, tal eller understreger.";
    diag_step_name_duplicate => "Step name '{}' is used {} times — every step needs a name of its own.", "Le nom d'étape '{}' est utilisé {} fois — chaque étape doit avoir son propre nom.", "Trinnavnet '{}' bruges {} gange — hvert trin skal have sit eget navn.";
    diag_step_name_ambiguous => "Request '{}' is run {} times, so 'AS <step>' is needed to tell the runs apart.", "La requête '{}' est exécutée {} fois : 'AS <étape>' est nécessaire pour les distinguer.", "Forespørgslen '{}' køres {} gange, så 'AS <trin>' er nødvendigt for at skelne dem.";
    diag_step_name_not_identifier => "Request '{}' can't name its own step — add 'AS <step>' with a name that starts with a letter or underscore.", "La requête '{}' ne peut pas nommer son étape — ajoutez 'AS <étape>' avec un nom commençant par une lettre ou un tiret bas.", "Forespørgslen '{}' kan ikke navngive sit eget trin — tilføj 'AS <trin>' med et navn, der begynder med et bogstav eller en understreg.";
    // A qualified reference, `{{step.var}}`, names the producer it means. Both
    // halves are checked: an unknown step, and a step that doesn't produce the
    // value asked of it, are the two ways the reference can quietly resolve to
    // somebody else's copy at run time.
    diag_step_ref_in_hurl => "Request '{}' writes '{}' in its own Hurl, where a step-qualified name means nothing — Hurl has no dotted path. Move it into a USING(…) override in the report.", "La requête « {} » écrit « {} » dans son propre Hurl, où un nom qualifié par étape n'a aucun sens — Hurl n'a pas de chemin pointé. Déplacez-le dans un remplacement USING(…) du rapport.", "Forespørgslen '{}' skriver '{}' i sin egen Hurl, hvor et trin-kvalificeret navn intet betyder — Hurl har ingen punkteret sti. Flyt det til en USING(…)-tilsidesættelse i rapporten.";
    diag_step_ref_unknown => "'{}' refers to step '{}', which isn't a step in scope here.", "« {} » fait référence à l'étape « {} », qui n'est pas une étape visible ici.", "'{}' henviser til trinnet '{}', som ikke er et trin i omfang her.";
    diag_step_ref_no_capture => "Step '{}' runs request '{}', which doesn't capture '{}'.", "L'étape « {} » exécute la requête « {} », qui ne capture pas « {} ».", "Trinnet '{}' kører forespørgslen '{}', som ikke fanger '{}'.";
    // A `GRAPH` region's diagnostics. All are errors: inside a region the
    // declared graph is the whole specification of order, so an inconsistency
    // in it has no defensible fallback — picking one would be inventing an
    // edge the author never wrote.
    diag_graph_cycle => "These steps depend on one another in a cycle: {}.", "Ces étapes dépendent les unes des autres en cycle : {}.", "Disse trin afhænger af hinanden i en cyklus: {}.";
    diag_graph_ambiguous_capture => "Step '{}' reads '{}', which {} steps in this region capture ({}) — qualify it, as '<step>.{}'.", "L'étape « {} » lit « {} », que {} étapes de cette région capturent ({}) — qualifiez-la, par « <étape>.{} ».", "Trinnet '{}' læser '{}', som {} trin i denne region fanger ({}) — kvalificér den som '<trin>.{}'.";
    diag_graph_only_requests => "'{}' can't appear inside a GRAPH region — only requests can. Hoist it above the region.", "« {} » ne peut pas figurer dans une région GRAPH — seules les requêtes le peuvent. Placez-la avant la région.", "'{}' kan ikke stå inde i en GRAPH-region — kun forespørgsler kan. Flyt den op over regionen.";
    diag_graph_nested => "A GRAPH region can't contain another one — a region is where the graph is authoritative, and that can't be true twice over.", "Une région GRAPH ne peut pas en contenir une autre — une région est l'endroit où le graphe fait autorité, ce qui ne peut pas être vrai deux fois.", "En GRAPH-region kan ikke indeholde en anden — en region er der, hvor grafen er autoritativ, og det kan ikke gælde to gange.";
    diag_graph_in_loop => "A GRAPH region can't appear inside a FOR loop yet.", "Une région GRAPH ne peut pas encore figurer dans une boucle FOR.", "En GRAPH-region kan endnu ikke stå inde i en FOR-løkke.";
    diag_graph_loop_inside => "A FOR loop can't appear inside a GRAPH region yet.", "Une boucle FOR ne peut pas encore figurer dans une région GRAPH.", "En FOR-løkke kan endnu ikke stå inde i en GRAPH-region.";
    diag_cleanup_in_graph => "A CLEANUP can't appear inside a GRAPH region. A region orders the steps that do the work; teardown runs after them, so it belongs after the region.", "Un CLEANUP ne peut pas figurer dans une région GRAPH. Une région ordonne les étapes qui font le travail ; le démontage vient après, il doit donc être placé après la région.", "En CLEANUP kan ikke stå inde i en GRAPH-region. En region ordner de trin, der udfører arbejdet; oprydning sker bagefter og hører derfor til efter regionen.";
    run_cleanup_skipped => "CLEANUP '{}' skipped — '{}' didn't succeed, so there is nothing to tear down.", "Le CLEANUP « {} » est ignoré — « {} » n'a pas réussi, il n'y a donc rien à démonter.", "CLEANUP '{}' sprunget over — '{}' lykkedes ikke, så der er intet at rydde op efter.";
    run_cleanup_cycle => "These teardowns depend on one another in a cycle, so none of them could run and whatever they cover has been left behind: {}.", "Ces démontages dépendent les uns des autres en cycle : aucun n'a donc pu s'exécuter et ce qu'ils couvrent a été laissé en place : {}.", "Disse oprydninger afhænger af hinanden i en cyklus, så ingen af dem kunne køre, og det, de dækker, er efterladt: {}.";
    run_cleanup_failed => "CLEANUP '{}' failed: {}. The run's verdict is unchanged, but something may have been left behind.", "Le CLEANUP « {} » a échoué : {}. Le verdict de l'exécution est inchangé, mais quelque chose a pu rester en place.", "CLEANUP '{}' mislykkedes: {}. Kørslens resultat er uændret, men noget kan være efterladt.";
    run_step_skipped => "skipped — '{}' didn't succeed", "ignorée — « {} » n'a pas réussi", "sprunget over — '{}' lykkedes ikke";
    diag_graph_depends_unknown => "Step '{}' depends on '{}', which isn't a step in this region. DEPENDS names a step the graph orders, and only a region's own steps are ordered.", "L'étape « {} » dépend de « {} », qui n'est pas une étape de cette région. DEPENDS nomme une étape ordonnée par le graphe, et seules les étapes propres à une région le sont.", "Trinnet '{}' afhænger af '{}', som ikke er et trin i denne region. DEPENDS navngiver et trin, grafen ordner, og kun en regions egne trin ordnes.";
    diag_graph_depends_self => "Step '{}' depends on itself.", "L'étape « {} » dépend d'elle-même.", "Trinnet '{}' afhænger af sig selv.";
    diag_depends_outside_graph => "'{}' uses DEPENDS, but it isn't inside a GRAPH region. Outside a region statements run in the order they are written, so there is no ordering for DEPENDS to change.", "« {} » utilise DEPENDS sans être dans une région GRAPH. Hors d'une région, les instructions s'exécutent dans l'ordre d'écriture ; DEPENDS n'a donc aucun ordre à modifier.", "'{}' bruger DEPENDS, men står ikke i en GRAPH-region. Uden for en region køres sætninger i den rækkefølge, de er skrevet, så DEPENDS har ingen rækkefølge at ændre.";
    diag_step_ref_cleanup => "'{}' reads a capture made by '{}', which is a CLEANUP. Teardown runs after the steps in its block, so its captures are never available to them — only another cleanup in the same block can read one.", "« {} » lit une capture faite par « {} », qui est un CLEANUP. Le démontage s'exécute après les étapes de son bloc, ses captures ne leur sont donc jamais accessibles — seul un autre nettoyage du même bloc peut en lire une.", "'{}' læser en opsamling fra '{}', som er en CLEANUP. Oprydning kører efter trinnene i sin blok, så dens opsamlinger er aldrig tilgængelige for dem — kun en anden oprydning i samme blok kan læse en.";
    diag_cleanup_depends_outer => "'{}' depends on '{}', a cleanup in an enclosing block. That block unwinds after this one, so '{}' can never have run in time — move it, or depend on the step it tears down.", "« {} » dépend de « {} », un nettoyage d'un bloc englobant. Ce bloc se termine après celui-ci, donc « {} » ne peut jamais avoir été exécuté à temps — déplacez-le, ou dépendez de l'étape qu'il démonte.", "'{}' afhænger af '{}', en oprydning i en omsluttende blok. Den blok afvikles efter denne, så '{}' kan aldrig nå at have kørt — flyt den, eller afhæng af det trin, den rydder op efter.";
    diag_graph_target_strands => "'{}' refers to '{}', which the chosen targets leave out of the run. Name it as a target too, or stop referring to it.", "« {} » fait référence à « {} », que les cibles choisies excluent de l'exécution. Nommez-le aussi comme cible, ou cessez d'y faire référence.", "'{}' refererer til '{}', som de valgte mål udelader fra kørslen. Angiv det også som mål, eller lad være med at referere til det.";
    diag_graph_unknown_target => "'{}' isn't a step inside a GRAPH region, so it can't be a target — only a region promises the complete graph a target needs.", "« {} » n'est pas une étape dans une région GRAPH ; ce ne peut donc pas être une cible — seule une région garantit le graphe complet qu'une cible exige.", "'{}' er ikke et trin inde i en GRAPH-region, så det kan ikke være et mål — kun en region lover den komplette graf, et mål kræver.";
    report_add_helper_collection => "HELPER COLLECTION…", "COLLECTION D'APPOINT…", "HJÆLPESAMLING…";
    report_alias_unset => "alias", "alias", "alias";
    // The two halves of a `# labels:` class. The hints are examples rather than
    // descriptions: the whole point of splitting the directive into two fields
    // is to show what goes where, and "Low Risk" teaches that faster than
    // "canonical label" does.
    report_label_class_unset => "Low Risk", "Risque faible", "Lav risiko";
    report_label_synonyms_unset => "real, genuine, pass", "réel, authentique, succès", "ægte, autentisk, bestået";
    report_label_synonyms_help => "Other spellings that mean this label. A truth of \"real\" and a response of \"Low Risk\" score as a match when both are listed here.", "Autres formulations qui désignent cette étiquette. Une vérité « real » et une réponse « Low Risk » comptent comme identiques si les deux figurent ici.", "Andre stavemåder, der betyder denne etiket. En sandhed \"real\" og et svar \"Low Risk\" tæller som ens, når begge står her.";
    report_helper_collection_help => "Another collection whose requests this report can call, written 'path AS alias'. Its requests are then used as 'alias/request'. Handy for a request that supports the report but isn't part of the API being tested — it stays out of Run All.", "Une autre collection dont ce rapport peut appeler les requêtes, écrite 'chemin AS alias'. Ses requêtes s'utilisent alors comme 'alias/requête'. Pratique pour une requête qui sert au rapport sans faire partie de l'API testée : elle reste hors de « Tout exécuter ».", "En anden samling, hvis forespørgsler denne rapport kan kalde, skrevet 'sti AS alias'. Dens forespørgsler bruges så som 'alias/forespørgsel'. Nyttigt til en forespørgsel, der understøtter rapporten uden at være en del af den API, der testes — den holdes uden for Kør alle.";
    diag_collection_primary_alias => "The first '# collection:' is the report's own collection, so it takes no 'AS' alias. Aliases name the extra helper collections below it.", "La première '# collection:' est la collection du rapport : elle ne prend pas d'alias 'AS'. Les alias nomment les collections d'appoint qui la suivent.", "Den første '# collection:' er rapportens egen samling og tager derfor ikke et 'AS'-alias. Aliasser navngiver de ekstra hjælpesamlinger under den.";
    diag_collection_alias_missing => "Helper collection '{}' needs an alias: write '# collection: {} AS name'. Its requests are then used as 'name/request'.", "La collection d'appoint '{}' a besoin d'un alias : écrivez '# collection: {} AS nom'. Ses requêtes s'utilisent alors comme 'nom/requête'.", "Hjælpesamlingen '{}' mangler et alias: skriv '# collection: {} AS navn'. Dens forespørgsler bruges så som 'navn/forespørgsel'.";
    diag_collection_alias_invalid => "'{}' is not a usable collection alias. Use letters, digits and underscores, starting with a letter or underscore.", "'{}' n'est pas un alias de collection utilisable. Utilisez des lettres, des chiffres et des tirets bas, en commençant par une lettre ou un tiret bas.", "'{}' kan ikke bruges som samlingsalias. Brug bogstaver, tal og understregninger, og begynd med et bogstav eller en understregning.";
    diag_collection_alias_duplicate => "Two helper collections are both called '{}'. Give each one its own alias so 'alias/request' names exactly one request.", "Deux collections d'appoint s'appellent '{}'. Donnez à chacune son propre alias pour que 'alias/requête' désigne une seule requête.", "To hjælpesamlinger hedder begge '{}'. Giv hver sit eget alias, så 'alias/forespørgsel' peger på præcis én forespørgsel.";
    diag_collection_alias_shadows_folder => "The alias '{}' is also a folder in the bound collection, so '{}/…' could mean either. Rename the alias.", "L'alias '{}' est aussi un dossier de la collection liée : '{}/…' devient ambigu. Renommez l'alias.", "Aliasset '{}' er også en mappe i den bundne samling, så '{}/…' kan betyde begge dele. Omdøb aliasset.";
    diag_collection_helper_not_open => "it lives on a git remote, so open it as a collection first", "elle se trouve sur un dépôt git distant : ouvrez-la d'abord comme collection", "den ligger på en git-fjernserver, så åbn den som samling først";
    diag_collection_helper_unreadable => "Helper collection '{}' could not be read: {}", "Impossible de lire la collection d'appoint '{}' : {}", "Hjælpesamlingen '{}' kunne ikke læses: {}";
    diag_request_not_found => "Request '{}' was not found in the bound collection.", "La requête '{}' est introuvable dans la collection liée.", "Forespørgslen '{}' blev ikke fundet i den bundne samling.";
    diag_request_ambiguous_leaf => "Request '{}' is ambiguous — {} requests end with that name; qualify it with its folder path.", "La requête '{}' est ambiguë — {} requêtes se terminent par ce nom\u{a0}; qualifiez-la avec son chemin de dossier.", "Forespørgslen '{}' er tvetydig — {} forespørgsler slutter med det navn; kvalificér den med dens mappesti.";
    diag_using_undeclared => "Request '{}' does not declare a parameter '{}' (declares: {}). Add 'variable: {}=…' to its [Options] section.", "La requête '{}' ne déclare pas de paramètre '{}' (déclare\u{a0}: {}). Ajoutez 'variable: {}=…' à sa section [Options].", "Forespørgslen '{}' erklærer ikke en parameter '{}' (erklærer: {}). Tilføj 'variable: {}=…' til dens [Options]-sektion.";
    diag_using_no_such_field => "Request '{}' has no {} field '{}' ({}).", "La requête '{}' n'a pas de champ {} nommé '{}' ({}).", "Forespørgslen '{}' har intet {}-felt '{}' ({}).";
    diag_using_body_form_conflict => "Overriding the body of '{}' would give it both a body and Form/Multipart fields, which cannot be sent together.", "Remplacer le corps de '{}' lui donnerait à la fois un corps et des champs Form/Multipart, qui ne peuvent pas être envoyés ensemble.", "At overskrive brødteksten i '{}' ville give den både en brødtekst og Form-/Multipart-felter, som ikke kan sendes sammen.";
    diag_using_parameter_not_required => "Request '{}' declares parameter(s) {} — name them in USING(…) so this statement fails loudly on a collection that doesn't.", "La requête '{}' déclare le(s) paramètre(s) {} — nommez-les dans USING(…) pour que cette instruction échoue franchement sur une collection qui ne les déclare pas.", "Forespørgslen '{}' erklærer parameteren/parametrene {} — navngiv dem i USING(…), så denne sætning fejler tydeligt på en samling, der ikke gør.";
    diag_using_none => "none", "aucun", "ingen";
    diag_using_no_fields => "it has no form fields", "elle n'a aucun champ de formulaire", "den har ingen formularfelter";
    diag_using_has_fields => "it has: {}", "elle a\u{a0}: {}", "den har: {}";
    diag_envs_empty => "This ENVS loop has no environments to run over.", "Cette boucle ENVS n'a aucun environnement à parcourir.", "Denne ENVS-løkke har ingen miljøer at køre over.";
    diag_baseline_multiple => "At most one BASELINE environment is allowed.", "Un seul environnement BASELINE est autorisé.", "Højst ét BASELINE-miljø er tilladt.";
    diag_comparison_missing => "A BASELINE needs at least one COMPARISON environment to be compared against.", "Une BASELINE a besoin d'au moins un environnement COMPARISON auquel se comparer.", "En BASELINE har brug for mindst ét COMPARISON-miljø at blive sammenlignet med.";
    diag_pattern_before_rest => "The pattern binds {} names before '...' but the producer yields only {}.", "Le motif lie {} noms avant '...' alors que le producteur n'en fournit que {}.", "Mønstret binder {} navne før '...', men produceren giver kun {}.";
    diag_pattern_arity => "The pattern binds {} name(s) but the producer yields {} per item — use '_' to discard one or '...' to absorb the extras.", "Le motif lie {} nom(s) alors que le producteur en fournit {} par élément — utilisez '_' pour en ignorer un ou '...' pour absorber le reste.", "Mønstret binder {} navn(e), men produceren giver {} pr. element — brug '_' til at kassere et eller '...' til at opsamle resten.";
    diag_unknown_list => "Unknown list '{}' — declare it with LIST {} = … before using it.", "Liste '{}' inconnue — déclarez-la avec LIST {} = … avant de l'utiliser.", "Ukendt liste '{}' — erklær den med LIST {} = … før du bruger den.";
    diag_list_arity => "The list elements have inconsistent arity — a mix of scalars and tuples of different sizes.", "Les éléments de la liste ont une arité incohérente — un mélange de scalaires et de tuples de tailles différentes.", "Listens elementer har inkonsistent aritet — en blanding af skalarer og tupler af forskellig størrelse.";
    diag_concat_arity => "The CONCAT inputs have inconsistent arity — every input must yield the same number of values per item.", "Les entrées de CONCAT ont une arité incohérente — chaque entrée doit fournir le même nombre de valeurs par élément.", "CONCAT-inputtene har inkonsistent aritet — hvert input skal give det samme antal værdier pr. element.";
    diag_var_maybe_undefined => "Request '{}' uses {} which may not be set at this point in the flow — add it to the environment, or assign it before this request.", "La requête '{}' utilise {} qui pourrait ne pas être défini à ce stade du flux — ajoutez-le à l'environnement ou affectez-le avant cette requête.", "Forespørgslen '{}' bruger {}, som måske ikke er sat på dette punkt i forløbet — føj den til miljøet, eller tildel den før denne forespørgsel.";
    // --- GUI keyboard, delete-request confirmation, Run All confirmation and
    // the F1 shortcuts overlay. Appended together at the end of the table so a
    // concurrent edit elsewhere in it doesn't collide. ---
    gui_shortcut_save_as => "Ctrl+Shift+S", "Ctrl+Shift+S", "Ctrl+Shift+S";
    gui_shortcut_close_tab_key => "Ctrl+W", "Ctrl+W", "Ctrl+W";
    gui_shortcut_undo_delete => "Ctrl+Z", "Ctrl+Z", "Ctrl+Z";
    gui_confirm_delete_request => "Confirm deleting a request", "Confirmer la suppression d'une requête", "Bekræft sletning af en anmodning";
    gui_delete_request_title => "Delete request", "Supprimer la requête", "Slet anmodning";
    confirm_delete_request_q => "Delete \"{r}\"? You can bring it back with Undo Delete Request (Ctrl+Z).", "Supprimer «\u{a0}{r}\u{a0}»\u{a0}? Vous pouvez la récupérer avec «\u{a0}Annuler la suppression de la requête\u{a0}» (Ctrl+Z).", "Slet «{r}»? Du kan hente den tilbage med Fortryd sletning af anmodning (Ctrl+Z).";
    gui_run_all_confirm_title => "Run All", "Tout exécuter", "Kør alle";
    confirm_run_all_q => "Run all {n} requests? {m} of them are not GET and may change data on the server.", "Exécuter les {n} requêtes\u{a0}? {m} d'entre elles ne sont pas des GET et pourraient modifier des données sur le serveur.", "Kør alle {n} anmodninger? {m} af dem er ikke GET og kan ændre data på serveren.";
    gui_shortcuts_title => "Keyboard Shortcuts", "Raccourcis clavier", "Tastaturgenveje";
    gui_shortcuts_group_panels => "Panels", "Panneaux", "Paneler";
    gui_shortcuts_group_list => "Request list", "Liste des requêtes", "Anmodningsliste";
    gui_shortcuts_group_run => "Requests & files", "Requêtes et fichiers", "Anmodninger og filer";
    gui_shortcuts_group_report => "Report editor", "Éditeur de rapport", "Rapporteditor";
    gui_shortcuts_group_help => "Help", "Aide", "Hjælp";
    gui_shortcut_cycle_panels => "Tab / Shift+Tab", "Tab / Maj+Tab", "Tab / Skift+Tab";
    gui_shortcut_run => "Ctrl+Enter / F5", "Ctrl+Entrée / F5", "Ctrl+Enter / F5";
    // Spelled out rather than "↑ / ↓": egui ships Ubuntu-Light plus two emoji
    // fonts, none of which covers U+2191/U+2193, so the arrows rendered as
    // tofu boxes. Words also match the rest of this table, which names its keys
    // ("Tab", "Home / End") rather than drawing them.
    gui_shortcut_list_move => "Up / Down", "Haut / Bas", "Op / Ned";
    gui_shortcut_list_ends => "Home / End", "Début / Fin", "Home / End";
    gui_shortcut_list_run => "Enter", "Entrée", "Enter";
    gui_shortcut_list_rename => "F2", "F2", "F2";
    gui_shortcut_list_delete => "Delete", "Suppr", "Delete";
    gui_shortcut_find => "Ctrl+F", "Ctrl+F", "Ctrl+F";
    gui_shortcut_help => "F1", "F1", "F1";
    gui_shortcut_escape => "Esc", "Échap", "Esc";
    gui_shortcut_cycle_panels_desc => "Move focus between panels", "Déplacer le focus entre les panneaux", "Flyt fokus mellem paneler";
    gui_shortcut_run_desc => "Run the current request", "Exécuter la requête courante", "Kør den aktuelle anmodning";
    gui_shortcut_save_desc => "Save the current document", "Enregistrer le document courant", "Gem det aktuelle dokument";
    gui_shortcut_save_as_desc => "Save to a new file", "Enregistrer dans un nouveau fichier", "Gem i en ny fil";
    gui_shortcut_close_tab_desc => "Close the active tab", "Fermer l'onglet actif", "Luk den aktive fane";
    gui_shortcut_undo_delete_desc => "Restore the last deleted request", "Restaurer la dernière requête supprimée", "Gendan den senest slettede anmodning";
    gui_shortcut_list_move_desc => "Move the selection up or down", "Déplacer la sélection vers le haut ou le bas", "Flyt markeringen op eller ned";
    gui_shortcut_list_ends_desc => "Jump to the first or last request", "Aller à la première ou à la dernière requête", "Hop til den første eller sidste anmodning";
    gui_shortcut_list_run_desc => "Run the selected request", "Exécuter la requête sélectionnée", "Kør den valgte anmodning";
    gui_shortcut_list_rename_desc => "Rename the selected request", "Renommer la requête sélectionnée", "Omdøb den valgte anmodning";
    gui_shortcut_list_delete_desc => "Delete the selected request", "Supprimer la requête sélectionnée", "Slet den valgte anmodning";
    gui_shortcut_find_desc => "Find in the report source", "Rechercher dans la source du rapport", "Søg i rapportens kilde";
    gui_shortcut_help_desc => "Show this shortcuts overlay", "Afficher cet aperçu des raccourcis", "Vis denne genvejsoversigt";
    gui_shortcut_escape_desc => "Close a dialog or overlay", "Fermer une boîte de dialogue ou un aperçu", "Luk en dialog eller oversigt";
    gui_menu_help => "Help", "Aide", "Hjælp";
    gui_menu_help_key => "H", "I", "H";
    // Workspace-tree Rename / Delete of a file or folder (graphical UI). Kept
    // apart from the request Rename/Delete labels because these act on a file on
    // disk, not on a request inside one, and both raise a dialog first (a rename
    // box, a delete confirmation), hence the ellipsis on each.
    gui_ws_rename => "Rename…", "Renommer…", "Omdøb…";
    gui_ws_delete => "Delete…", "Supprimer…", "Slet…";
    gui_ws_delete_title => "Delete from disk", "Supprimer du disque", "Slet fra disken";
    confirm_delete_ws_file_q => "Delete '{name}' from disk? Deleting a file from disk can't be undone.", "Supprimer «\u{a0}{name}\u{a0}» du disque\u{a0}? La suppression d'un fichier du disque est irréversible.", "Slet '{name}' fra disken? Sletning af en fil fra disken kan ikke fortrydes.";
    confirm_delete_ws_folder_q => "Delete the folder '{name}' and the {n} files inside it from disk? Deleting a folder from disk can't be undone.", "Supprimer le dossier «\u{a0}{name}\u{a0}» et les {n} fichiers qu'il contient du disque\u{a0}? La suppression d'un dossier du disque est irréversible.", "Slet mappen '{name}' og de {n} filer i den fra disken? Sletning af en mappe fra disken kan ikke fortrydes.";
    confirm_delete_ws_unsaved => "There are unsaved edits here that will be lost.", "Des modifications non enregistrées ici seront perdues.", "Der er ugemte ændringer her, som vil gå tabt.";
    ws_item_renamed => "Renamed to '{name}'.", "Renommé en «\u{a0}{name}\u{a0}».", "Omdøbt til '{name}'.";
    ws_item_rename_exists => "There is already a '{name}' — nothing renamed.", "Il y a déjà un «\u{a0}{name}\u{a0}» — rien n'a été renommé.", "Der er allerede en '{name}' — intet omdøbt.";
    ws_item_deleted => "Deleted '{name}'.", "«\u{a0}{name}\u{a0}» supprimé.", "'{name}' slettet.";
    ws_item_delete_root => "The workspace folder itself can't be deleted.", "Le dossier de l'espace de travail lui-même ne peut pas être supprimé.", "Selve arbejdsområdemappen kan ikke slettes.";
}

impl Strings {
    /// The English strings as a shared static.
    ///
    /// For the places that have no language of their own to consult — the
    /// headless runner, and test fixtures that care about *which* diagnostic
    /// fired rather than how it reads.
    pub fn english() -> &'static Strings {
        static EN: std::sync::OnceLock<Strings> = std::sync::OnceLock::new();
        EN.get_or_init(|| Strings::for_language(&Language::English))
    }

    /// The one-line description of a generator function, by name.
    ///
    /// A match rather than a map: the compiler then checks every arm names a
    /// real string, and a test checks every function in
    /// [`crate::generators::FUNCTIONS`] has an arm.
    ///
    /// Only the desktop completion list shows these today, so the terminal-only
    /// build would otherwise warn about it.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub fn gen_description(&self, name: &str) -> &'static str {
        match name {
            "timestamp" => self.gen_desc_timestamp,
            "timestamp_ms" => self.gen_desc_timestamp_ms,
            "iso8601" => self.gen_desc_iso8601,
            "date" => self.gen_desc_date,
            "uuid" => self.gen_desc_uuid,
            "counter" => self.gen_desc_counter,
            "random_int" => self.gen_desc_random_int,
            "random_hex" => self.gen_desc_random_hex,
            "random_alnum" => self.gen_desc_random_alnum,
            "random_base64" => self.gen_desc_random_base64,
            "base64" => self.gen_desc_base64,
            "base64_file" => self.gen_desc_base64_file,
            "base64url" => self.gen_desc_base64url,
            "base64_decode" => self.gen_desc_base64_decode,
            "hex" => self.gen_desc_hex,
            "urlencode" => self.gen_desc_urlencode,
            "urldecode" => self.gen_desc_urldecode,
            "json_string" => self.gen_desc_json_string,
            "jsonpath" => self.gen_desc_jsonpath,
            "md5" => self.gen_desc_md5,
            "md5_b64" => self.gen_desc_md5_b64,
            "sha1" => self.gen_desc_sha1,
            "sha1_b64" => self.gen_desc_sha1_b64,
            "sha256" => self.gen_desc_sha256,
            "sha256_b64" => self.gen_desc_sha256_b64,
            "sha512" => self.gen_desc_sha512,
            "sha512_b64" => self.gen_desc_sha512_b64,
            "hmac_sha1" => self.gen_desc_hmac_sha1,
            "hmac_sha1_b64" => self.gen_desc_hmac_sha1_b64,
            "hmac_sha256" => self.gen_desc_hmac_sha256,
            "hmac_sha256_b64" => self.gen_desc_hmac_sha256_b64,
            "hmac_sha512" => self.gen_desc_hmac_sha512,
            "hmac_sha512_b64" => self.gen_desc_hmac_sha512_b64,
            "concat" => self.gen_desc_concat,
            "upper" => self.gen_desc_upper,
            "lower" => self.gen_desc_lower,
            "trim" => self.gen_desc_trim,
            "method" => self.gen_desc_method,
            "url" => self.gen_desc_url,
            "path" => self.gen_desc_path,
            "query" => self.gen_desc_query,
            "header" => self.gen_desc_header,
            "body" => self.gen_desc_body,
            "request_name" => self.gen_desc_request_name,
            "md5_b64url" => self.gen_desc_md5_b64url,
            "sha1_b64url" => self.gen_desc_sha1_b64url,
            "sha256_b64url" => self.gen_desc_sha256_b64url,
            "sha512_b64url" => self.gen_desc_sha512_b64url,
            "hmac_sha1_b64url" => self.gen_desc_hmac_sha1_b64url,
            "hmac_sha256_b64url" => self.gen_desc_hmac_sha256_b64url,
            "hmac_sha512_b64url" => self.gen_desc_hmac_sha512_b64url,
            "split" => self.gen_desc_split,
            "regex" => self.gen_desc_regex,
            _ => "",
        }
    }
}

/// Fill the `{}` placeholders of a translated template, in order.
///
/// `format!` needs a literal, so a translated string with runtime values in it
/// can't go through it. Extra placeholders are left as-is and extra arguments
/// are ignored, so a mistranslation that drops or adds a `{}` degrades to odd
/// text rather than a panic — a validation message is not worth crashing over.
pub fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    for arg in args {
        match rest.split_once("{}") {
            Some((before, after)) => {
                out.push_str(before);
                out.push_str(arg);
                rest = after;
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// A language-independent status / notification message. It stores *what*
/// happened, not the translated text, so [`Status::text`] can render it in the
/// current language — the message re-translates when the language changes.
#[derive(Clone, Debug)]
pub enum Status {
    Saved,
    /// A bulk save wrote this many files -- the answer to "Save all changes"
    /// on the quit dialog, which spans however many collections were holding
    /// edits rather than the single file `Saved` speaks for.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    SavedFiles(usize),
    Loaded,
    Cleared,
    NoResponse,
    NotCollection,
    NotEnvironment,
    /// A picker was given the *other* kind of Postman export -- a collection
    /// where an environment was asked for, or the reverse -- and PaperBoy
    /// followed the file rather than the menu entry. Said out loud because the
    /// result lands on a different shelf than the one the user was looking at.
    OpenedAsCollection,
    OpenedAsEnvironment,
    /// The active tab isn't a report, so a report-only action (Save Report,
    /// BIND) can't proceed.
    NotReport,
    /// A report was (re)bound to a loaded collection; holds the collection's
    /// display name.
    ReportBound(String),
    /// BIND was invoked with no collections open (nothing to bind to).
    ReportBindNoCollections,
    /// Text was copied to the clipboard (a selection or a whole-panel copy).
    Copied,
    /// An `[Asserts]` line was built from the response and added to the
    /// request; holds the line, so the confirmation shows what was written
    /// rather than just that something was.
    ProbeAssertAdded(String),
    /// The expected status was taken from the response; holds the code.
    ProbeStatusSet(u16),
    /// A `[Captures]` row was built from the response; holds the variable name.
    ProbeCaptureAdded(String),
    /// The assert or capture chosen is already on the request, so nothing was
    /// added. Said out loud: silently doing nothing reads as a broken key.
    ProbeAlreadyThere,
    /// The JSON body was laid out afresh.
    BodyPrettified,
    /// The body was already laid out that way, so the keystroke changed
    /// nothing. Said out loud rather than passed over in silence: a key that
    /// appears to do nothing reads as a broken one.
    BodyAlreadyTidy,
    /// The body isn't JSON (GraphQL, XML, plain text — or JSON half-typed), so
    /// there is nothing that can be laid out without risking mangling it.
    BodyNotJson,
    /// `a` was pressed before the request had been sent. Distinct from
    /// `NoResponse` (a *save* with nothing to write): the palette's problem is
    /// not that a file is missing but that there is nothing to build from yet,
    /// and saying so is the difference between a dead key and an instruction.
    ProbeNoResponse,
    /// A response arrived but offered no subjects -- an empty body with no
    /// headers worth asserting on.
    ProbeNothingToProbe,
    /// The active collection has no remembered git origin, so "Save to Git"
    /// can't be opened.
    NoGitOrigin,
    /// A Postman import converted to Hurl and had to leave something behind;
    /// the details are in `CONVERSION-NOTES.md` in the imported folder.
    PostmanNotes,
    /// A Postman import finished, but this many items could not be fetched.
    /// Reported rather than swallowed: a workspace that silently arrived two
    /// collections short is worse than one that says so.
    PostmanSkipped(usize),
    /// A collection (and optionally its environment) was successfully pushed
    /// to git.
    GitSaved,
    /// Secrets the request is waiting on (their variable names).
    WaitingSecrets(Vec<String>),
    /// The request was sent with variables nothing defines (their names). Not a
    /// refusal to send — Hurl will happily put `{{ tokn }}` on the wire — but
    /// the resulting failure arrives as an unexplained 401 several steps later,
    /// so the cause is named at the moment it is introduced.
    ///
    /// `in_envs` names any loaded Global Environment that defines one of them
    /// but is not active on this tab: the difference between a typo and a
    /// file the user loaded and assumed was in use.
    UndefinedVars {
        keys: Vec<String>,
        in_envs: Vec<String>,
    },
    /// The run was refused because these requests carry both a raw body and
    /// form fields, which Hurl sends as neither (the body silently replaces the
    /// form). Blocking rather than advisory: the request would otherwise appear
    /// to succeed.
    BodyFormConflict(Vec<String>),
    /// The run was refused because these placeholders don't mean on the wire
    /// what they say on the screen: Hurl reads a variable name only as far as
    /// the first character outside `A-Z a-z 0-9 _ -`, and drops the remainder
    /// without complaint. Each string is `{{written}} → name` (or just the
    /// placeholder, when Hurl can't read a name from it at all).
    ///
    /// Blocking, like [`Status::BodyFormConflict`] and unlike
    /// [`Status::UndefinedVars`]: the request would otherwise be sent, be
    /// answered, and be wrong.
    TruncatedPlaceholders(Vec<String>),
    /// The request's `# [Gen]` block didn't fully evaluate, so the names it was
    /// meant to compute are unbound and their `{{…}}` will be sent literally.
    ///
    /// Reported, not blocking: an unbound value fails loudly at the server, so
    /// this is the [`Status::UndefinedVars`] situation rather than the
    /// [`Status::BodyFormConflict`] one. Said all the same, because "401" is a
    /// poor way to learn that a function name was misspelled.
    GeneratorErrors(Vec<crate::generators::GenError>),
    /// A batch "Run All" is about to give two requests one value for a name
    /// they each compute. Carries the colliding names.
    GeneratorCollisions(Vec<String>),
    /// A batch "Run All" is about to leave an environment value in place where a
    /// request's `# [Gen]` block meant to override it — batch shares one value
    /// set, so the computed value would rewrite requests above the generator too
    /// and is dropped instead. Carries the shadowed names.
    GeneratorShadows(Vec<String>),
    /// Several pre-flight warnings at once. A run-all can trip more than one --
    /// a broken generator *and* a batch collision, say -- and the old chain of
    /// `else if`s showed the first and hid the rest, so fixing the one you were
    /// told about surfaced another and the run failed twice for what was
    /// always one problem set. Kept as a list of the real statuses so each
    /// still renders its own wording.
    PreflightWarnings(Vec<Status>),
    /// The user asked to retry a single previously-failed Environment panel
    /// variable (env var / 1Password / SSM); names the variable being retried.
    EnvVarReloading(String),
    /// A Global Environment was activated/deactivated (names it).
    EnvActivated(String),
    EnvDeactivated(String),
    /// "Run All" (Alt+F5) finished running every request in the collection.
    CollectionRunSummary {
        passed: usize,
        failed: usize,
        total: usize,
    },
    /// A streaming "Run All" started: warns that Hurl's automatic cookie jar
    /// isn't carried between requests in streaming mode (switch to batch mode
    /// in Preferences if the collection relies on that).
    RunAllStreamingCookies,
    /// A restored Workspace tab's root folder no longer exists on disk (e.g.
    /// it was a git-downloaded temp folder and the OS cleared it since) —
    /// names the affected tab. The tab itself has already been reset to a
    /// plain, empty "no collection chosen" tab by the time this is shown.
    WorkspaceFolderMissing(String),
    /// A missing Workspace was successfully redownloaded from git, pinned to
    /// the exact commit it was last at (see
    /// `TuiApp::poll_workspace_redownload_updates`). Always paired with a
    /// hint to save the Workspace locally if the user wants to guarantee it
    /// persists, regardless of this having worked.
    WorkspaceReloaded,
    /// A Workspace redownload attempt failed — holds the (token-redacted)
    /// git error, most often because the exact recorded commit is no longer
    /// reachable on the remote (history rewritten, branch/tag deleted).
    /// Also paired with the "save locally" hint.
    WorkspaceReloadFailed(String),
    /// "Save Workspace…" was invoked while the active tab isn't
    /// Workspace-bound (that action is only ever offered for such tabs).
    NotWorkspace,
    /// "Save Workspace…" finished copying the files to their new, permanent
    /// location.
    WorkspaceSaved,
    /// "Save Workspace…" couldn't complete — holds a raw (non-translatable)
    /// detail (a filesystem error, or the chosen destination already
    /// existing / overlapping the source).
    WorkspaceSaveFailed(String),
    /// A brand-new (in-memory, not yet written) collection was created inside
    /// a Workspace — names the relative file path so the user knows where the
    /// just-added request landed and that it still needs saving.
    WorkspaceCollectionCreated(String),
    WorkspaceReportCreated(String),
    /// A "New Report" destination was refused because, once symlinks are
    /// resolved, it lands outside the workspace root (holds the relative path
    /// that was attempted). See [`crate::tui::reports`]'s containment guard.
    WorkspaceReportEscaped(String),
    /// A new workspace file was created (graphical front-end).
    WsItemCreated(String),
    /// The destination for a new workspace file resolved outside the root.
    WsItemEscaped(String),
    /// A file of that name is already there.
    WsItemExists(String),
    /// The name typed doesn't say which of the three kinds it should be.
    WsItemUnknownKind(String),
    /// A workspace file or folder was dragged into another folder.
    WsItemMoved(String),
    /// The destination folder already holds something of that name.
    WsItemMoveExists(String),
    /// A folder was dropped on itself or one of its own descendants.
    WsItemMoveIntoItself,
    /// A workspace file or folder was renamed. Holds its new relative path.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    WsItemRenamed(String),
    /// A rename was refused because the new name is already taken.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    WsItemRenameExists(String),
    /// A workspace file or folder was deleted. Holds the relative path that was.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    WsItemDeleted(String),
    /// A delete was refused because the target resolved to the workspace root.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    WsItemDeleteRoot,
    /// The "New Request" wizard was submitted (F2 / Ctrl+Enter) with an empty
    /// URL, which is the one field a request can't be saved without — the
    /// wizard is kept open (focused on the URL field) instead of silently
    /// discarding everything the user typed.
    NewRequestUrlRequired,
    /// The wizard was submitted with a Headers/Cookies/Queries/Options/Form row
    /// whose name starts with `[`. Such a row serialises to a line Hurl reads
    /// as a section header, which makes the *whole file* unparseable (see
    /// [`key_breaks_hurl_parsing`](crate::hurl::key_breaks_hurl_parsing)), so
    /// the wizard stays open focused on the offending cell. Holds the key.
    NewRequestBracketKey(String),
    /// The wizard was submitted with a row that has no name at all.
    NewRequestKeyEmpty,
    /// …or whose name holds a character Hurl's row grammar can't carry. Holds
    /// the name and the offending character.
    NewRequestKeyChar(String, char),
    /// …or whose *value* holds one (a newline, tab or backslash). Holds the
    /// row's name and the offending character.
    NewRequestValueChar(String, char),
    /// A request was deleted from a collection (`x` / delete). Holds the HTTP
    /// method so the message can name it, and always pairs with the "press u
    /// to restore" hint since deletions are easy to trigger by accident.
    RequestDeleted(String),
    /// A collection tab was closed (`x` / Ctrl+W). Pairs with the "press u to
    /// reopen" hint, mirroring [`Status::RequestDeleted`].
    TabClosed,
    /// A Global Environment was deleted (`x`, or auto-confirmed). Holds its
    /// name and pairs with the "press u to reopen" hint.
    EnvDeleted(String),
    /// A deleted Global Environment was reopened (`u`); names it.
    EnvReopened(String),
    /// A request was moved to another collection file in the workspace. Holds
    /// the HTTP method and the destination file's display name.
    RequestMoved(String, String),
    /// The selected request was moved a place up or down its collection,
    /// changing the order `Run All` follows.
    RequestMovedInList,
    /// `Alt+↑`/`Alt+↓` was pressed while the Requests list was filtered, where
    /// a move would step over requests that aren't on screen.
    ReorderNeedsUnfilteredList,
    /// A request was copied to another collection file in the workspace (as
    /// [`Status::RequestMoved`], but the original is left in place).
    RequestCopied(String, String),
    /// A request was duplicated in place. Holds the HTTP method and the title
    /// the copy was given — which is never the original's (see
    /// [`crate::collection::unique_entry_title`]), so saying it is the only
    /// way to know what to look for in the list.
    RequestDuplicated(String, String),
    /// A collection save was refused because a `[Multipart]` file field has no
    /// file path: it would serialize to an invalid `file,;` line that
    /// PaperBoy's own parser rejects, so the file couldn't be reloaded. Holds
    /// the request title and the offending field key.
    SaveUnreadableEmptyFile {
        req: String,
        field: String,
    },
    /// A theme was saved (created or updated) from the Theme editor; names it.
    ThemeSaved(String),
    /// A custom theme was deleted from the Theme editor; names it.
    ThemeDeleted(String),
    /// Save was pressed in the Theme editor with an empty name.
    ThemeNameRequired,
    /// Save was pressed in the Theme editor with a name that clashes with a
    /// built-in preset (presets can't be overwritten).
    ThemeNameReserved,
    /// Delete was pressed in the Theme editor on Automatic or a built-in preset.
    ThemeCannotDelete,
    /// The "New theme" popup was confirmed with a name already in use.
    ThemeNameTaken,
    /// An edit was attempted on a read-only preset (or Automatic) in the editor.
    ThemePresetReadonly,
    /// A raw (non-translatable) error detail, shown after a translated prefix.
    Error(String),
    /// A report run finished (synchronously): how many rows it produced and how
    /// many run-level errors were collected (0 → success).
    ReportRunDone {
        rows: usize,
        errors: usize,
    },
    /// A report couldn't be run or exported; holds an already-translated reason
    /// (built from [`Strings`] at the call site).
    ReportRunBlocked(String),
    /// Run was pressed on a report that asks for values: the run settings were
    /// opened instead, and Run again starts the run.
    ReportRunSettingsFirst,
    /// A structural node edit was reverted with Ctrl+Z (node-editor undo).
    ReportNodeUndone(String),
    /// Ctrl+Z was pressed in the node editor with an empty undo stack.
    ReportNodeNothingToUndo(String),
    /// `a` was pressed on the node editor's settings section when every
    /// optional header directive is already present.
    /// Enter was pressed on a settings row whose picker has nothing to offer —
    /// only reachable for `environment:` with no environments loaded.
    ReportSettingNoChoices,
    /// The report source was re-indented.
    ReportReformatted,
    /// Reformat was asked for on a report that is already correctly indented.
    ReportAlreadyTidy,
    /// Reformat declined; holds the reason (a parse error, or the safety check
    /// that compares the re-indented AST with the original's).
    ReportReformatFailed(String),
    /// A report's results were written to a CSV file; holds its path.
    ReportExported(String),
    /// A report's last run was saved as a `.baseline` snapshot; holds its path.
    ReportBaselineSaved(String),
    /// An exported report was handed to the desktop's opener; holds its path.
    ReportOpened(String),
    /// The column picker was opened without a prior run (columns unknown).
    ReportColumnsNeedRun,
    /// The column picker was applied with nothing selected.
    ReportColumnsNoneSelected,
    /// The column picker's selection was written to the flow's `columns:`.
    ReportColumnsApplied,
    /// A report run has been started on a background thread (non-blocking); the
    /// app stays responsive while it runs. Cleared by the completion status.
    ReportRunning,
    /// Live streaming progress of a background report run: how many of the
    /// projected rows have completed so far. Updated as each row streams in.
    ReportRunProgress {
        done: usize,
        total: usize,
    },
    /// A running report was stopped by the user before it finished. Completed
    /// rows are retained in the results grid; unstarted rows remain as skeleton
    /// placeholders. The user can view, save, or export the partial output.
    ReportRunStopped,
    /// One row of a finished report is being re-run in the background.
    ReportRowRerunning,
    /// Several rows of a finished report are being re-run in the background.
    ReportRowsRerunning {
        rows: usize,
    },
    /// The set of rows picked out for the next re-run changed; `rows` is how
    /// many are in it now (0 = the selection was cleared).
    ReportRowsSelected {
        rows: usize,
    },
    /// A row re-run finished and its fresh result replaced the old one;
    /// `errors` is how many errors the fresh row carries (0 = it succeeded).
    ReportRowRerunDone {
        errors: usize,
    },
    /// A row re-run finished but produced no row matching the one asked for,
    /// so nothing was replaced.
    ReportRowRerunLost,
    /// A row re-run was refused; holds the (translated) reason.
    ReportRowRerunBlocked(String),
    /// The queue of rows to re-run as soon as the re-run in flight lands
    /// changed; `rows` is how many are on it now.
    ReportRowRerunQueued {
        rows: usize,
    },
    /// The selected request was reverted to its last-saved on-disk version,
    /// discarding its in-memory edits. Holds the HTTP method for the message.
    RequestReverted(String),
    /// A whole workspace collection file was reverted to its on-disk version,
    /// discarding every in-memory edit to it. Holds the file name.
    FileReverted(String),
    /// A Global Environment's unsaved edits were discarded, restoring the
    /// last-saved values (added vars dropped, modified ones restored). Names it.
    EnvReverted(String),
    /// A revert (`Ctrl+R`) had nothing to do: the item has no on-disk version
    /// to revert to (a scratch collection / never-saved env), or no unsaved
    /// changes.
    NothingToRevert,
    /// `Ctrl+R` on a request that has no saved version to go back to: one just
    /// added to a saved collection but never written, or a duplicate that still
    /// shares its original's identity. Distinct from [`Self::NothingToRevert`]
    /// so the message can say *why* rather than offering — then failing — a
    /// confirmation the request can't honour.
    RequestHasNoSavedVersion,
    /// Leftover `# [Body]` notes were taken back as the request's body.
    NotesAdopted,
    /// Leftover `# [Body]` notes were deleted, leaving the body as it was.
    NotesDiscarded,
    /// A Raw Mode edit changed only the `# [Body]` notes, so the body was
    /// derived from them rather than the file's own copy winning.
    NotesAppliedFromRaw,
    /// A collection opened, but some of it could not be read as requests. The
    /// count is how many pieces of the file are being carried as text, and the
    /// reason is the parser's own explanation of the first failure — which is
    /// the only place the user is told *why* without opening Raw Mode.
    SomeRequestsUnreadable(usize, Option<String>),
    /// The user tried to edit, in fields, a request that was never parsed.
    CannotEditUnreadable,
    /// A Raw Mode edit changed the body *and* its notes. Two edits can't be
    /// merged into one body, so the body won and the notes were kept.
    NotesKeptBodyWon,
    /// The Workspace tree's extension filter was toggled (`Ctrl+F`). `true`
    /// shows only the workspace's own file types (`.hurl/.json/.vars/.trail`);
    /// `false` shows every file.
    WorkspaceTreeFilter(bool),
}

/// Fold the pre-flight warnings a run tripped into one status.
///
/// A run can trip several at once, and reporting only the first meant fixing
/// what you were told about surfaced the next one — the same run failing twice
/// over one problem set. One warning still reports as itself so the wording
/// (and the tests that read it) is unchanged.
pub fn preflight_status(warnings: Vec<Status>) -> Option<Status> {
    match warnings.len() {
        0 => None,
        1 => warnings.into_iter().next(),
        _ => Some(Status::PreflightWarnings(warnings)),
    }
}

impl Status {
    /// "A re-run is going", worded for one row or for several — the two
    /// front-ends both start batches, and a message saying "row" over
    /// fourteen of them reads as a bug.
    pub fn rerunning(rows: usize) -> Status {
        if rows > 1 {
            Status::ReportRowsRerunning { rows }
        } else {
            Status::ReportRowRerunning
        }
    }

    /// Whether this represents a successful outcome (green) vs a problem (red).
    pub fn is_ok(&self) -> bool {
        match self {
            Status::CollectionRunSummary { failed, .. } => *failed == 0,
            Status::ReportRunDone { errors, .. } => *errors == 0,
            _ => matches!(
                self,
                Status::Saved
                    | Status::Loaded
                    | Status::OpenedAsCollection
                    | Status::OpenedAsEnvironment
                    | Status::Cleared
                    | Status::GitSaved
                    | Status::Copied
                    | Status::EnvActivated(_)
                    | Status::EnvDeactivated(_)
                    | Status::WorkspaceReloaded
                    | Status::WorkspaceSaved
                    | Status::RequestMoved(_, _)
                    | Status::RequestMovedInList
                    | Status::ReorderNeedsUnfilteredList
                    | Status::RequestCopied(_, _)
                    | Status::RequestDuplicated(_, _)
                    | Status::ThemeSaved(_)
                    | Status::ThemeDeleted(_)
                    | Status::EnvReopened(_)
                    | Status::ReportExported(_)
                    | Status::ReportOpened(_)
                    | Status::ReportBaselineSaved(_)
                    | Status::ReportColumnsApplied
                    | Status::ReportBound(_)
                    | Status::ReportNodeUndone(_)
                    | Status::RequestReverted(_)
                    | Status::FileReverted(_)
                    | Status::EnvReverted(_)
                    | Status::WorkspaceTreeFilter(_)
                    | Status::ReportRunSettingsFirst
                    | Status::BodyPrettified
                    | Status::BodyAlreadyTidy
            ),
        }
    }

    /// Render the message in the given language.
    pub fn text(&self, s: &Strings) -> String {
        match self {
            Status::Saved => s.file_saved.to_string(),
            Status::SavedFiles(n) => s.gui_saved_n_files.replace("{n}", &n.to_string()),
            Status::Loaded => s.file_loaded.to_string(),
            Status::Cleared => s.clear_all_done.to_string(),
            Status::Copied => s.copied_to_clipboard.to_string(),
            Status::ProbeAssertAdded(line) => format!("{} {line}", s.probe_assert_added),
            Status::ProbeStatusSet(code) => format!("{} {code}", s.probe_status_set),
            Status::ProbeCaptureAdded(name) => format!("{} {name}", s.probe_capture_added),
            Status::ProbeAlreadyThere => s.probe_already_there.to_string(),
            Status::BodyPrettified => s.body_prettified.to_string(),
            Status::BodyAlreadyTidy => s.body_already_tidy.to_string(),
            Status::BodyNotJson => s.body_not_json.to_string(),
            Status::ProbeNoResponse => s.probe_no_response.to_string(),
            Status::ProbeNothingToProbe => s.probe_nothing_to_probe.to_string(),
            Status::NoResponse => s.file_no_response.to_string(),
            Status::NotCollection => s.file_not_collection.to_string(),
            Status::NotEnvironment => s.file_not_environment.to_string(),
            Status::OpenedAsCollection => s.file_opened_as_collection.to_string(),
            Status::OpenedAsEnvironment => s.file_opened_as_environment.to_string(),
            Status::NotReport => s.status_not_report.to_string(),
            Status::ReportBound(name) => format!("{} {name}", s.report_bound_status),
            Status::ReportBindNoCollections => s.report_bind_no_collections.to_string(),
            Status::NoGitOrigin => s.git_no_origin.to_string(),
            Status::PostmanNotes => s.postman_notes_written.to_string(),
            Status::PostmanSkipped(n) => format!("{n} {}", s.postman_skipped),
            Status::GitSaved => s.git_save_success.to_string(),
            Status::WaitingSecrets(keys) => {
                format!("{} {}", s.env_waiting_secrets, keys.join(", "))
            }
            Status::UndefinedVars { keys, in_envs } => {
                let mut out = format!("{} {}", s.env_undefined_vars, keys.join(", "));
                if !in_envs.is_empty() {
                    out.push(' ');
                    out.push_str(
                        &s.env_undefined_in_loaded_env
                            .replace("{envs}", &in_envs.join(", ")),
                    );
                }
                out
            }
            Status::BodyFormConflict(names) => {
                format!("{} {}", s.body_form_conflict_status, names.join(", "))
            }
            // Summarised, not listed: this is one line on a status bar, and a
            // block whose rows all read one broken row would otherwise fill it
            // with seven ways of saying "something else went wrong".
            Status::GeneratorErrors(errors) => {
                format!(
                    "{} {}",
                    s.gen_status,
                    summarise_gen_errors(s, errors).join("; ")
                )
            }
            Status::GeneratorCollisions(names) => names
                .iter()
                .map(|n| s.gen_collision.replace("{name}", n))
                .collect::<Vec<_>>()
                .join("; "),
            // Joined with a separator rather than newlines: the status line is
            // one line, and the wrapping it already does is per-line.
            Status::PreflightWarnings(list) => list
                .iter()
                .map(|st| st.text(s))
                .collect::<Vec<_>>()
                .join(" · "),
            Status::GeneratorShadows(names) => names
                .iter()
                .map(|n| s.gen_shadow.replace("{name}", n))
                .collect::<Vec<_>>()
                .join("; "),
            Status::TruncatedPlaceholders(items) => {
                format!(
                    "{} {} — {}",
                    s.truncated_placeholder_status,
                    items.join(", "),
                    s.truncated_placeholder_hint
                )
            }
            Status::EnvVarReloading(key) => format!("{} {key}…", s.env_reloading_var),
            Status::EnvActivated(name) => format!("{} {name}", s.env_activated),
            Status::EnvDeactivated(name) => format!("{} {name}", s.env_deactivated),
            Status::WorkspaceFolderMissing(name) => {
                s.workspace_folder_missing.replace("{name}", name)
            }
            Status::WorkspaceReloaded => {
                format!(
                    "{} {}",
                    s.workspace_reload_success, s.workspace_reload_save_hint
                )
            }
            Status::WorkspaceReloadFailed(e) => {
                format!(
                    "{} {}",
                    s.workspace_reload_failed.replace("{e}", e),
                    s.workspace_reload_save_hint
                )
            }
            Status::NotWorkspace => s.file_not_workspace.to_string(),
            Status::WorkspaceSaved => s.workspace_save_success.to_string(),
            Status::WorkspaceSaveFailed(e) => s.workspace_save_failed.replace("{e}", e),
            Status::WorkspaceCollectionCreated(name) => {
                s.workspace_collection_created.replace("{name}", name)
            }
            Status::WorkspaceReportCreated(name) => {
                s.workspace_report_created.replace("{name}", name)
            }
            Status::WorkspaceReportEscaped(name) => {
                s.workspace_report_escaped.replace("{name}", name)
            }
            Status::WsItemCreated(name) => s.ws_item_created.replace("{name}", name),
            Status::WsItemEscaped(name) => s.ws_item_escaped.replace("{name}", name),
            Status::WsItemExists(name) => s.ws_item_exists.replace("{name}", name),
            Status::WsItemUnknownKind(name) => s.ws_item_unknown_kind.replace("{name}", name),
            Status::WsItemMoved(name) => s.ws_item_moved.replace("{name}", name),
            Status::WsItemMoveExists(name) => s.ws_item_move_exists.replace("{name}", name),
            Status::WsItemMoveIntoItself => s.ws_item_move_into_itself.to_string(),
            Status::WsItemRenamed(name) => s.ws_item_renamed.replace("{name}", name),
            Status::WsItemRenameExists(name) => s.ws_item_rename_exists.replace("{name}", name),
            Status::WsItemDeleted(name) => s.ws_item_deleted.replace("{name}", name),
            Status::WsItemDeleteRoot => s.ws_item_delete_root.to_string(),
            Status::NewRequestUrlRequired => s.new_request_url_required.to_string(),
            Status::NewRequestBracketKey(k) => s.new_request_bracket_key.replace("{name}", k),
            Status::NewRequestKeyEmpty => s.new_request_key_empty.to_string(),
            Status::NewRequestKeyChar(k, c) => s
                .new_request_key_char
                .replace("{char}", &c.escape_debug().to_string())
                .replace("{name}", k),
            Status::NewRequestValueChar(k, c) => s
                .new_request_value_char
                .replace("{char}", &c.escape_debug().to_string())
                .replace("{name}", k),
            Status::RequestDeleted(method) => s.request_deleted.replace("{m}", method),
            Status::TabClosed => s.tab_closed.to_string(),
            Status::EnvDeleted(name) => s.env_deleted.replace("{n}", name),
            Status::EnvReopened(name) => s.env_reopened.replace("{n}", name),
            Status::RequestMovedInList => s.request_moved_in_list.to_string(),
            Status::ReorderNeedsUnfilteredList => s.reorder_needs_unfiltered_list.to_string(),
            Status::RequestMoved(method, dest) => s
                .request_moved
                .replace("{m}", method)
                .replace("{dest}", dest),
            Status::RequestCopied(method, dest) => s
                .request_copied
                .replace("{m}", method)
                .replace("{dest}", dest),
            Status::RequestDuplicated(method, name) => s
                .request_duplicated
                .replace("{m}", method)
                .replace("{name}", name),
            Status::SaveUnreadableEmptyFile { req, field } => s
                .save_unreadable_empty_file
                .replace("{field}", field)
                .replace("{req}", req),
            Status::ThemeSaved(name) => format!("{} {name}", s.theme_saved),
            Status::ThemeDeleted(name) => format!("{} {name}", s.theme_deleted),
            Status::ThemeNameRequired => s.theme_name_required.to_string(),
            Status::ThemeNameReserved => s.theme_name_reserved.to_string(),
            Status::ThemeCannotDelete => s.theme_cannot_delete.to_string(),
            Status::ThemeNameTaken => s.theme_name_taken.to_string(),
            Status::ThemePresetReadonly => s.theme_preset_readonly.to_string(),
            Status::CollectionRunSummary {
                passed,
                failed,
                total,
            } => format!(
                "{}: {passed}  {}: {failed}  {}: {total}",
                s.run_summary_passed, s.run_summary_failed, s.run_summary_total
            ),
            Status::RunAllStreamingCookies => s.run_all_streaming_cookies.to_string(),
            Status::Error(e) => format!("{} {e}", s.file_error_prefix),
            Status::ReportRunDone { rows, errors } => {
                if *errors == 0 {
                    format!("{} {rows} {}", s.report_run_complete, s.report_status_rows)
                } else {
                    format!(
                        "{} {rows} {}, {errors} {}",
                        s.report_run_complete, s.report_status_rows, s.report_status_errors
                    )
                }
            }
            Status::ReportRunBlocked(reason) => reason.clone(),
            Status::ReportRunSettingsFirst => s.param_run_settings_first.to_string(),
            Status::ReportNodeUndone(msg) => msg.clone(),
            Status::ReportNodeNothingToUndo(msg) => msg.clone(),
            Status::ReportReformatted => s.report_reformatted.to_string(),
            Status::ReportAlreadyTidy => s.report_already_tidy.to_string(),
            Status::ReportReformatFailed(why) => {
                format!("{} {why}", s.report_reformat_failed_prefix)
            }
            Status::ReportSettingNoChoices => s.report_setting_no_choices.to_string(),
            Status::ReportExported(path) => format!("{} {path}", s.report_exported_prefix),
            Status::ReportOpened(path) => format!("{} {path}", s.report_opened_prefix),
            Status::ReportBaselineSaved(path) => {
                format!("{} {path}", s.report_baseline_saved_prefix)
            }
            Status::ReportColumnsNeedRun => s.report_columns_need_run.to_string(),
            Status::ReportColumnsNoneSelected => s.report_columns_none_selected.to_string(),
            Status::ReportColumnsApplied => s.report_columns_applied.to_string(),
            Status::ReportRunning => s.report_running.to_string(),
            Status::ReportRunProgress { done, total } => s
                .report_running_progress
                .replace("{done}", &done.to_string())
                .replace("{total}", &total.to_string()),
            Status::ReportRunStopped => s.report_run_stopped.to_string(),
            Status::ReportRowRerunning => s.report_row_rerunning.to_string(),
            Status::ReportRowsRerunning { rows } => {
                s.report_rows_rerunning.replace("{n}", &rows.to_string())
            }
            Status::ReportRowsSelected { rows } => {
                s.report_rows_selected.replace("{n}", &rows.to_string())
            }
            Status::ReportRowRerunDone { errors: 0 } => s.report_row_rerun_done.to_string(),
            Status::ReportRowRerunDone { errors } => s
                .report_row_rerun_still_failing
                .replace("{n}", &errors.to_string()),
            Status::ReportRowRerunLost => s.report_row_rerun_lost.to_string(),
            Status::ReportRowRerunBlocked(why) => format!("{} {why}", s.report_row_rerun_blocked),
            Status::ReportRowRerunQueued { rows } => {
                s.report_rerun_queued_next.replace("{n}", &rows.to_string())
            }
            Status::RequestReverted(method) => format!("{method} {}", s.status_request_reverted),
            Status::FileReverted(name) => format!("{} {name}", s.status_file_reverted),
            Status::EnvReverted(name) => format!("{} {name}", s.status_env_reverted),
            Status::NothingToRevert => s.status_nothing_to_revert.to_string(),
            Status::RequestHasNoSavedVersion => s.status_request_no_saved_version.to_string(),
            Status::NotesAdopted => s.notes_adopted.to_string(),
            Status::NotesDiscarded => s.notes_discarded.to_string(),
            Status::NotesAppliedFromRaw => s.notes_applied_from_raw.to_string(),
            Status::SomeRequestsUnreadable(n, why) => match why {
                Some(why) => format!("{} ({n}): {why}", s.some_requests_unreadable),
                None => format!("{} ({n})", s.some_requests_unreadable),
            },
            Status::CannotEditUnreadable => s.cannot_edit_unreadable.to_string(),
            Status::NotesKeptBodyWon => s.notes_kept_body_won.to_string(),
            Status::WorkspaceTreeFilter(on) => {
                if *on {
                    s.workspace_tree_filter_on.to_string()
                } else {
                    s.workspace_tree_filter_off.to_string()
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every function the completion list can offer needs a description in
    /// every language: a missing arm falls through to the catch-all and shows
    /// nothing, which reads as a function that does nothing rather than as a
    /// gap in the translation table.
    #[test]
    fn every_generator_function_is_described_in_every_language() {
        for lang in [Language::English, Language::French, Language::Danish] {
            let s = Strings::for_language(&lang);
            for f in crate::generators::FUNCTIONS {
                let desc = s.gen_description(f.name);
                assert!(
                    !desc.is_empty(),
                    "{:?} has no description for {}",
                    lang,
                    f.name
                );
            }
        }
    }

    /// A run can trip more than one pre-flight warning at once. Reporting only
    /// the first meant fixing what you were told about surfaced the next one,
    /// so the same run failed twice over one problem set.
    #[test]
    fn several_preflight_warnings_are_reported_together() {
        let en = Strings::for_language(&Language::English);
        let collisions = Status::GeneratorCollisions(vec!["nonce".into()]);
        let shadows = Status::GeneratorShadows(vec!["token".into()]);
        let both = preflight_status(vec![collisions.clone(), shadows.clone()]).unwrap();
        let text = both.text(&en);
        assert!(text.contains("nonce"), "{text}");
        assert!(text.contains("token"), "{text}");
        // A single warning still reports as itself, unchanged.
        assert_eq!(
            preflight_status(vec![shadows.clone()]).unwrap().text(&en),
            shadows.text(&en)
        );
        assert!(preflight_status(Vec::new()).is_none());
        // Warnings are problems, so the line stays red.
        assert!(!both.is_ok());
    }

    #[test]
    fn status_text_follows_the_current_language() {
        let en = Strings::for_language(&Language::English);
        let fr = Strings::for_language(&Language::French);
        let da = Strings::for_language(&Language::Danish);

        // The same Status renders differently per language (re-translates).
        let st = Status::NotCollection;
        assert_ne!(st.text(&en), st.text(&fr));
        assert!(st.text(&en).starts_with("Not"));
        assert!(st.text(&fr).starts_with("Fichier"));
        assert!(st.text(&da).starts_with("Ikke"));

        // Success vs problem classification.
        assert!(Status::Loaded.is_ok());
        assert!(!Status::NotEnvironment.is_ok());

        // Dynamic parts are preserved and prefixed/translated.
        assert!(Status::Error("boom".into()).text(&en).contains("boom"));
        assert!(
            Status::WaitingSecrets(vec!["TOKEN".into()])
                .text(&en)
                .contains("TOKEN")
        );
    }

    #[test]
    fn danish_strings_are_present_and_distinct() {
        let da = Strings::for_language(&Language::Danish);
        assert_eq!(da.lang_danish, "Dansk");
        // A few representative strings are actually translated, not left English.
        assert_eq!(da.file_menu, "Fil");
        assert_eq!(da.response_heading, "Svar");
        assert_eq!(da.new_request, "\u{FF0B} Ny anmodning");
    }
}

/// The same failures with the knock-on rows collapsed into a single sentence.
///
/// One undefined name at the top of a block fails every row that reads it, and
/// every row that reads *those*: eight rows, one mistake, and seven sentences
/// saying only that something else went wrong first. That is a wall of text
/// whose one useful line is buried in the middle of it. Only the rows that
/// actually broke are described; the rest are counted.
///
/// When *everything* failed that way there is nothing else to say, so they are
/// all described rather than reporting a count of nothing.
pub fn summarise_gen_errors(s: &Strings, errors: &[crate::generators::GenError]) -> Vec<String> {
    use crate::generators::GenError as G;
    let (knock_on, causes): (Vec<_>, Vec<_>) = errors
        .iter()
        .cloned()
        .partition(|e| matches!(e, G::FailedDependency { .. }));
    if causes.is_empty() {
        return describe_gen_errors(s, errors);
    }
    let mut out = describe_gen_errors(s, &causes);
    // One row is not "1 row(s)": a count written as a form is a count the
    // reader has to translate back into a sentence.
    match knock_on.len() {
        0 => {}
        1 => out.push(s.gen_err_cascade_one.to_string()),
        n => out.push(s.gen_err_cascade.replace("{n}", &n.to_string())),
    }
    out
}

/// Render `# [Gen]` failures in the active language, one string per failing row.
///
/// Shared by the status line and the headless runner: the block is evaluated by
/// both, and a user who has learned "there is no function called `hmac_sha526`"
/// from the UI should meet the same sentence from the CLI.
pub fn describe_gen_errors(s: &Strings, errors: &[crate::generators::GenError]) -> Vec<String> {
    use crate::generators::GenError as G;
    errors
        .iter()
        .map(|e| match e {
            G::Empty { name } => s.gen_err_empty.replace("{row}", name),
            G::Syntax { name, detail } => s
                .gen_err_syntax
                .replace("{row}", name)
                .replace("{detail}", detail),
            G::NoRequest { name, function } => s
                .gen_err_no_request
                .replace("{row}", name)
                .replace("{function}", function),
            G::UnknownFunction { name, function } => s
                .gen_err_unknown
                .replace("{row}", name)
                .replace("{function}", function),
            G::Arity {
                name,
                function,
                expected,
                got,
            } => s
                .gen_err_arity
                .replace("{row}", name)
                .replace("{function}", function)
                .replace("{expected}", expected)
                .replace("{got}", &got.to_string()),
            G::BadArgument {
                name,
                function,
                detail,
            } => s
                .gen_err_argument
                .replace("{row}", name)
                .replace("{function}", function)
                .replace("{detail}", detail),
            G::UndefinedReference { name, reference } => s
                .gen_err_undefined
                .replace("{row}", name)
                .replace("{reference}", reference),
            G::FailedDependency { name, reference } => s
                .gen_err_failed_dep
                .replace("{row}", name)
                .replace("{reference}", reference),
            G::Cycle { name } => s.gen_err_cycle.replace("{row}", name),
            G::NameMissing => s.gen_err_name_missing.to_string(),
            G::NameInvalid { name } => s.gen_err_name_invalid.replace("{row}", name),
            G::NameDuplicate { name } => s.gen_err_name_duplicate.replace("{row}", name),
        })
        .collect()
}

#[cfg(test)]
mod cascade_tests {
    use super::*;
    use crate::generators::GenError as G;

    /// One undefined name at the top of a block fails every row that reads it,
    /// and every row that reads those. Eight rows, one mistake -- and the
    /// report used to be eight sentences, seven of which said only that
    /// something else had gone wrong first, with the one that named the fault
    /// buried among them.
    #[test]
    fn a_cascade_is_reported_as_its_cause_and_a_count() {
        let english = Strings::for_language(&Language::English);
        let mut errors = vec![G::UndefinedReference {
            name: "message".into(),
            reference: "session_nonce".into(),
        }];
        for row in [
            "as_hex",
            "as_b64",
            "as_b64url",
            "digest_hex",
            "digest_b64",
            "sig_hex",
            "sig_b64",
        ] {
            errors.push(G::FailedDependency {
                name: row.into(),
                reference: "message".into(),
            });
        }
        let said = summarise_gen_errors(&english, &errors);
        assert_eq!(said.len(), 2, "the cause, and how far it spread: {said:?}");
        assert!(
            said[0].contains("session_nonce"),
            "the cause is named first: {said:?}"
        );
        assert!(
            said[1].contains('7'),
            "and the rows it took with it are counted: {said:?}"
        );
        // The status line is built from the same summary, so it fits.
        let line = Status::GeneratorErrors(errors).text(&english);
        assert!(line.len() < 140, "a status line has to be one line: {line}");
    }

    /// When every row failed that way there is no cause among them to report --
    /// the block reads something defined elsewhere -- so counting them would
    /// leave nothing at all. They are described instead.
    #[test]
    fn knock_on_rows_with_no_cause_beside_them_are_still_described() {
        let english = Strings::for_language(&Language::English);
        let errors = vec![
            G::FailedDependency {
                name: "a".into(),
                reference: "gone".into(),
            },
            G::FailedDependency {
                name: "b".into(),
                reference: "gone".into(),
            },
        ];
        let said = summarise_gen_errors(&english, &errors);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said.iter().all(|l| l.contains("gone")), "{said:?}");
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;

    /// `fill` substitutes `{}` and nothing else, so a row written with the
    /// numbered form of the same idea renders the placeholder to the user:
    /// "{0} headers" is what the assert palette said for a while.
    #[test]
    fn no_string_uses_a_numbered_placeholder() {
        let mut bad = Vec::new();
        for (name, en, fr, da) in Strings::table() {
            for text in [en, fr, da] {
                if (0..10).any(|i| text.contains(&format!("{{{i}}}"))) {
                    bad.push(format!("{name}: {text}"));
                }
            }
        }
        assert!(
            bad.is_empty(),
            "these rows use {{0}}-style placeholders, which `fill` leaves in the text:\n{}",
            bad.join("\n")
        );
    }

    /// A translation that drops a `{}` drops the value it was carrying -- the
    /// French reader is simply told "headers" -- and one that adds a `{}` gets
    /// a stray brace. Neither shows up until someone runs in that language.
    #[test]
    fn every_language_of_a_row_takes_the_same_values() {
        let count = |t: &str| t.matches("{}").count();
        let mut bad = Vec::new();
        for (name, en, fr, da) in Strings::table() {
            if count(en) != count(fr) || count(en) != count(da) {
                bad.push(format!(
                    "{name}: en {}, fr {}, da {}",
                    count(en),
                    count(fr),
                    count(da)
                ));
            }
        }
        assert!(
            bad.is_empty(),
            "these rows disagree on how many values they take:\n{}",
            bad.join("\n")
        );
    }
}
