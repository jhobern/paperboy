//! Source comparisons shared by both front ends. Resolved environment values
//! never enter this model: temporary secret overrides are separate UI actions.

use std::collections::BTreeSet;

use similar::{ChangeTag, TextDiff};

use crate::{hurl::HurlEntry, i18n::Strings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
    pub old: Option<usize>,
    pub new: Option<usize>,
}

impl Line {
    pub fn prefix(&self) -> char {
        match self.kind {
            Kind::Context => ' ',
            Kind::Added => '+',
            Kind::Removed => '-',
        }
    }
}

#[derive(Clone, Debug)]
pub struct Review {
    pub baseline: Option<String>,
    pub current: String,
    pub lines: Vec<Line>,
    pub selected: BTreeSet<usize>,
    pub cursor: usize,
    pub error: Option<String>,
}

impl Review {
    pub fn new(baseline: Option<String>, current: String) -> Self {
        let lines = baseline
            .as_ref()
            .map(|old| {
                TextDiff::configure()
                    .timeout(std::time::Duration::from_secs(1))
                    .diff_lines(old, &current)
                    .iter_all_changes()
                    .map(|change| Line {
                        kind: match change.tag() {
                            ChangeTag::Equal => Kind::Context,
                            ChangeTag::Insert => Kind::Added,
                            ChangeTag::Delete => Kind::Removed,
                        },
                        text: change.value().to_string(),
                        old: change.old_index().map(|i| i + 1),
                        new: change.new_index().map(|i| i + 1),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            baseline,
            current,
            lines,
            selected: BTreeSet::new(),
            cursor: 0,
            error: None,
        }
    }

    pub fn changed(&self) -> bool {
        self.lines.iter().any(|line| line.kind != Kind::Context)
    }

    pub fn toggle(&mut self, index: usize) {
        if !self
            .lines
            .get(index)
            .is_some_and(|l| l.kind != Kind::Context)
        {
            return;
        }
        let paired = self.replacement_pair(index);
        if self.selected.contains(&index) {
            self.selected.remove(&index);
            if let Some(paired) = paired {
                self.selected.remove(&paired);
            }
        } else {
            self.selected.insert(index);
            if let Some(paired) = paired {
                self.selected.insert(paired);
            }
        }
    }

    pub(crate) fn replacement_pair(&self, index: usize) -> Option<usize> {
        if self.lines.get(index)?.kind == Kind::Context {
            return None;
        }
        let start = self.lines[..index]
            .iter()
            .rposition(|l| l.kind == Kind::Context)
            .map_or(0, |i| i + 1);
        let end = self.lines[index..]
            .iter()
            .position(|l| l.kind == Kind::Context)
            .map_or(self.lines.len(), |i| index + i);
        let removed: Vec<_> = (start..end)
            .filter(|i| self.lines[*i].kind == Kind::Removed)
            .collect();
        let added: Vec<_> = (start..end)
            .filter(|i| self.lines[*i].kind == Kind::Added)
            .collect();
        // A balanced replacement has corresponding old/new positions. For a
        // mixed insertion/deletion block there is no unambiguous pairing.
        if removed.len() != added.len() {
            return None;
        }
        removed
            .iter()
            .position(|i| *i == index)
            .map(|i| added[i])
            .or_else(|| added.iter().position(|i| *i == index).map(|i| removed[i]))
    }

    pub fn select_all(&mut self) {
        self.selected = self
            .lines
            .iter()
            .enumerate()
            .filter_map(|(i, line)| (line.kind != Kind::Context).then_some(i))
            .collect();
    }

    pub fn check_current(
        &self,
        baseline: Option<&str>,
        current: &str,
        s: &Strings,
    ) -> Result<(), String> {
        if self.baseline.as_deref() != baseline || self.current != current {
            return Err(s.changes_stale.to_string());
        }
        Ok(())
    }

    pub fn candidate(&self, s: &Strings) -> Result<String, String> {
        if self.baseline.is_none() {
            return Err(s.changes_unavailable.to_string());
        }
        if self.selected.is_empty() {
            return Err(s.changes_select_lines.to_string());
        }
        let mut result = String::new();
        let mut position = 0;
        while position < self.lines.len() {
            if self.lines[position].kind == Kind::Context {
                result.push_str(&self.lines[position].text);
                position += 1;
                continue;
            }
            let start = position;
            while position < self.lines.len() && self.lines[position].kind != Kind::Context {
                position += 1;
            }
            let removed: Vec<_> = (start..position)
                .filter(|i| self.lines[*i].kind == Kind::Removed)
                .collect();
            let added: Vec<_> = (start..position)
                .filter(|i| self.lines[*i].kind == Kind::Added)
                .collect();
            // A unified replacement lists ALL removals before ALL additions.
            // Simply filtering that script would restore a header above an
            // unrelated edited method line. Interleave replacement positions,
            // keeping each side's order, before validating the whole document.
            for offset in 0..removed.len().max(added.len()) {
                if let Some(i) = removed.get(offset).filter(|i| self.selected.contains(i)) {
                    result.push_str(&self.lines[*i].text);
                }
                if let Some(i) = added.get(offset).filter(|i| !self.selected.contains(i)) {
                    result.push_str(&self.lines[*i].text);
                }
            }
        }
        Ok(result)
    }

    pub fn refresh(&mut self, baseline: Option<String>, current: String) {
        let cursor = self.cursor;
        *self = Self::new(baseline, current);
        self.cursor = cursor.min(self.lines.len().saturating_sub(1));
    }
}

pub fn request_baseline(entry: &HurlEntry) -> Option<String> {
    if entry.user_added || (entry.uid == 0 && entry.baseline.is_none()) {
        Some(String::new())
    } else {
        entry.baseline.clone()
    }
}

/// A partial revert must not use the parser's recovery mode: that mode can
/// return an unreadable request, or recover a different number of entries.
pub fn apply_request(entry: &mut HurlEntry, text: &str, s: &Strings) -> Result<(), String> {
    if let Some(error) = crate::hurl::parse_hurl_error(text) {
        return Err(format!("{}: {error}", s.changes_invalid));
    }
    let mut parsed = crate::hurl::parse_hurl(text);
    if parsed.len() != 1 || parsed[0].is_unreadable() {
        return Err(s.changes_one_request.to_string());
    }
    let mut replacement = parsed.remove(0);
    replacement.baseline = entry.baseline.clone();
    replacement.uid = entry.uid;
    replacement.user_added = entry.user_added;
    replacement.last_run = entry.last_run;
    replacement.last_response = entry.last_response.clone();
    replacement.retry_attempt = entry.retry_attempt;
    replacement.mark_edited();
    *entry = replacement;
    Ok(())
}

pub fn validate_report(text: &str, s: &Strings) -> Result<(), String> {
    crate::report::parser::parse_flow(text)
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", s.changes_invalid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;

    fn strings() -> Strings {
        Strings::for_language(&Language::English)
    }

    #[test]
    fn changes_selective_revert_preserves_other_edits_and_repeated_lines() {
        let mut r = Review::new(
            Some("same\nold\nsame\nkeep\n".into()),
            "same\nnew\nsame\nedited\n".into(),
        );
        for i in 0..r.lines.len() {
            if r.lines[i].text == "new\n" {
                r.toggle(i);
            }
        }
        assert_eq!(
            r.candidate(&strings()).unwrap(),
            "same\nold\nsame\nedited\n"
        );
    }

    #[test]
    fn changes_revert_all_preserves_line_endings_and_missing_final_newline() {
        for (old, new) in [("a\r\nb", "a\r\nc\n"), ("", "new\n"), ("old", "")] {
            let mut r = Review::new(Some(old.into()), new.into());
            r.select_all();
            assert_eq!(r.candidate(&strings()).unwrap(), old);
        }
    }

    #[test]
    fn changes_partial_replacement_stays_after_other_changed_lines() {
        let mut r = Review::new(
            Some("GET https://example.test/old\nX-Test: before\n".into()),
            "GET https://example.test/new\nX-Test: after\n".into(),
        );
        for i in 0..r.lines.len() {
            if r.lines[i].kind == Kind::Added && r.lines[i].text.starts_with("X-Test:") {
                r.toggle(i);
            }
        }
        assert_eq!(
            r.candidate(&strings()).unwrap(),
            "GET https://example.test/new\nX-Test: before\n"
        );
    }

    #[test]
    fn changes_missing_baseline_and_stale_documents_are_explicit_errors() {
        let s = strings();
        let r = Review::new(None, "edited".into());
        assert_eq!(r.candidate(&s), Err(s.changes_unavailable.into()));
        let r = Review::new(Some("a".into()), "b".into());
        assert!(r.check_current(Some("a"), "c", &s).is_err());
        assert!(r.check_current(Some("b"), "b", &s).is_err());
    }

    #[test]
    fn changes_reverting_either_side_of_a_replacement_restores_the_original() {
        for kind in [Kind::Added, Kind::Removed] {
            let mut review = Review::new(Some("A=old\nB=old\n".into()), "A=new\nB=new\n".into());
            let index = review
                .lines
                .iter()
                .position(|l| l.kind == kind && l.text.starts_with("A="))
                .unwrap();
            review.toggle(index);
            assert_eq!(review.selected.len(), 2);
            assert_eq!(review.candidate(&strings()).unwrap(), "A=old\nB=new\n");
            let other = review
                .selected
                .iter()
                .copied()
                .find(|i| *i != index)
                .unwrap();
            review.toggle(other);
            assert!(review.selected.is_empty(), "either side deselects the pair");
        }
    }

    #[test]
    fn changes_pure_additions_deletions_and_unequal_blocks_remain_independent() {
        for (old, new, selected, expected) in [
            ("keep\n", "keep\nadded\n", "added\n", "keep\n"),
            ("removed\nkeep\n", "keep\n", "removed\n", "removed\nkeep\n"),
            ("old\n", "new\nextra\n", "extra\n", "new\n"),
        ] {
            let mut review = Review::new(Some(old.into()), new.into());
            let index = review
                .lines
                .iter()
                .position(|l| l.text == selected)
                .unwrap();
            review.toggle(index);
            assert_eq!(review.selected.len(), 1);
            assert_eq!(review.candidate(&strings()).unwrap(), expected);
        }
    }

    #[test]
    fn changes_request_invalid_partial_revert_is_atomic() {
        let s = strings();
        let mut entry = crate::hurl::parse_hurl("GET https://example.test\n").remove(0);
        entry.set_baseline();
        let before = entry.to_hurl();
        assert!(apply_request(&mut entry, "not a request\n", &s).is_err());
        assert_eq!(entry.to_hurl(), before);
        assert!(apply_request(&mut entry, "", &s).is_err());
        apply_request(&mut entry, "POST https://example.test\n", &s).unwrap();
        assert!(entry.modified);
        apply_request(&mut entry, &before, &s).unwrap();
        assert!(!entry.modified);
    }
}
