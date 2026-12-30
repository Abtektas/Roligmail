//! Filters: what happens by itself to new mail in the Inbox.
//!
//! They run here, when the sync finds new mail, and not on the mail server:
//! neither IMAP nor the permissions we ask for reach the filters there. What
//! they do goes through the queue of actions, as if the user had done it.
//!
//! The text of a mail comes after its headers, so a filter that looks at the
//! text runs a little later than the others: [`run_waiting`].

use crate::gmail::labels;
use crate::search::fold;
use crate::store::{Applied, OpKind, Store};
use crate::{AccountId, CoreError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Where the filters of an account are kept, as JSON.
const KEY: &str = "filters";
/// The mails that wait for their text, as a JSON list.
const WAITING_KEY: &str = "filters_waiting";
/// Most mails that wait; the oldest are forgotten first.
const WAITING_MAX: usize = 5000;
/// Longest text to look for, in characters.
const TEXT_MAX: usize = 200;

/// Every text that is not empty has to be in the mail, as whole words; upper
/// and lower case and accents do not matter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Filter {
    /// 0: not saved yet.
    pub id: u32,
    /// In the name or the address of the sender.
    pub from: String,
    /// In one of the recipients, Cc too.
    pub to: String,
    pub subject: String,
    /// In the text of the mail.
    pub text: String,
    /// A label to put on; at Microsoft 365 the folder to move to. Empty: none.
    pub label: String,
    /// Out of the Inbox.
    pub archive: bool,
    pub read: bool,
    pub star: bool,
}

/// What a filter looks at.
pub(crate) struct Headers {
    pub from: String,
    pub to: Vec<String>,
    pub subject: String,
}

impl Filter {
    /// Tidied, or the reason why it cannot be one. `folders`: at Microsoft 365.
    pub fn checked(mut self, folders: bool) -> Result<Filter> {
        let refused = |why: &str| Err(CoreError::Refused(why.into()));
        let texts = [
            &mut self.from,
            &mut self.to,
            &mut self.subject,
            &mut self.text,
        ];
        for text in texts {
            *text = text.trim().to_owned();
            if text.chars().count() > TEXT_MAX {
                return refused("a text to look for is too long");
            }
            if !text.is_empty() && !text.contains(char::is_alphanumeric) {
                return refused("a text to look for needs a letter or a digit");
            }
        }
        self.label = match (self.label.trim(), folders) {
            ("", _) => String::new(),
            (name, true) => labels::checked_folder(name)?,
            (name, false) => labels::checked_name(name)?,
        };
        if folders && !self.label.is_empty() {
            self.archive = false; // The move takes it out of the Inbox.
        }
        if [&self.from, &self.to, &self.subject, &self.text]
            .iter()
            .all(|t| t.is_empty())
        {
            return refused("say which mail the filter is for");
        }
        if self.label.is_empty() && !self.archive && !self.read && !self.star {
            return refused("say what the filter does");
        }
        Ok(self)
    }

    /// Whether it is for this mail, as far as the headers tell.
    fn matches(&self, mail: &Headers) -> bool {
        has_words(&mail.from, &self.from)
            && (self.to.is_empty() || mail.to.iter().any(|t| has_words(t, &self.to)))
            && has_words(&mail.subject, &self.subject)
    }

    /// The Inbox last: the others look for the mail there.
    fn does(&self, folders: bool) -> Vec<(OpKind, Option<&str>)> {
        let mut out = Vec::new();
        if self.read {
            out.push((OpKind::SetSeen(true), None));
        }
        if self.star {
            out.push((OpKind::SetStarred(true), None));
        }
        if !self.label.is_empty() {
            let kind = match folders {
                true => OpKind::Move,
                false => OpKind::SetLabel(true),
            };
            out.push((kind, Some(self.label.as_str())));
        }
        if self.archive {
            out.push((OpKind::Archive, None));
        }
        out
    }
}

/// Whether `text` has `words` with no letter or digit right before or after.
/// An empty `words` is in every text.
fn has_words(text: &str, words: &str) -> bool {
    if words.is_empty() {
        return true;
    }
    let (text, words) = (fold(text), fold(words));
    // "ann@x.no" is not the end of "mary.ann@x.no".
    let address = words.contains('@') && !words.starts_with('@');
    let inside = |c: Option<char>| {
        c.is_some_and(|c| c.is_alphanumeric() || (address && matches!(c, '.' | '-' | '_' | '+')))
    };
    // "@x.no" starts between two words by itself.
    let starts = words.starts_with(char::is_alphanumeric);
    let ends = words.ends_with(char::is_alphanumeric);
    text.match_indices(&words).any(|(at, found)| {
        let before = text[..at].chars().next_back();
        let after = text[at + found.len()..].chars().next();
        (!starts || !inside(before)) && (!ends || !inside(after))
    })
}

/// The filters of an account, in the order they were made.
pub fn list(store: &Store) -> Result<Vec<Filter>> {
    let kept = store.kv_get(KEY)?;
    // Unreadable counts as none: the mail then stays where it is.
    Ok(kept
        .and_then(|l| serde_json::from_str(&l).ok())
        .unwrap_or_default())
}

pub fn save(store: &mut Store, filters: &[Filter]) -> Result<()> {
    let list = serde_json::to_string(filters).map_err(|e| CoreError::Parse(e.to_string()))?;
    store.kv_set(KEY, &list)
}

/// Follows a label that got the name `to`, or that was deleted, with those
/// `below` it: a filter that would make it again goes too.
pub(crate) fn follow_label(
    store: &mut Store,
    from: &str,
    to: Option<&str>,
    below: bool,
) -> Result<()> {
    let before = list(store)?;
    let mut after = before.clone();
    match to {
        Some(to) => {
            for f in &mut after {
                if let Some(new) = labels::renamed(&f.label, from, to) {
                    f.label = new;
                }
            }
        }
        None => after.retain(|f| {
            f.label != from && !(below && labels::renamed(&f.label, from, "").is_some())
        }),
    }
    match after == before {
        true => Ok(()),
        false => save(store, &after),
    }
}

/// Does what the filters say to those of the new messages `ids` that are in
/// the Inbox. Returns the threads that changed. The actions wait in the queue.
pub(crate) fn run(
    store: &mut Store,
    acct: AccountId,
    ids: &[u64],
    folders: bool,
) -> Result<Vec<u64>> {
    let filters = match ids.is_empty() {
        true => return Ok(Vec::new()),
        false => list(store)?,
    };
    if filters.is_empty() {
        return Ok(Vec::new());
    }
    let mut waiting = Vec::new();
    let mut out = Vec::new();
    for id in store.with_label(acct, ids, "\\Inbox")? {
        let (threads, waits) = use_on(store, acct, id, &filters, folders)?;
        out.push(threads);
        if waits {
            waiting.push(id);
        }
    }
    if !waiting.is_empty() {
        let mut all = self::waiting(store)?;
        all.retain(|id| !waiting.contains(id));
        all.extend(waiting);
        all.drain(..all.len().saturating_sub(WAITING_MAX));
        save_waiting(store, &all)?;
    }
    Ok(changed(out))
}

/// Does what the filters on the text say to the mails whose text came since
/// [`run`]. Returns the threads that changed.
pub(crate) fn run_waiting(store: &mut Store, acct: AccountId, folders: bool) -> Result<Vec<u64>> {
    let before = waiting(store)?;
    if before.is_empty() {
        return Ok(Vec::new());
    }
    let mut filters = list(store)?;
    filters.retain(|f| !f.text.is_empty());
    let mut after = Vec::new();
    let mut out = Vec::new();
    for id in &before {
        // Another filter may have archived it. A folder takes mail from the
        // Inbox only.
        if filters.is_empty() || !store.can_filter(acct, *id, folders)? {
            continue;
        }
        let (threads, waits) = use_on(store, acct, *id, &filters, folders)?;
        out.push(threads);
        if waits {
            after.push(*id);
        }
    }
    if after != before {
        save_waiting(store, &after)?;
    }
    Ok(changed(out))
}

fn waiting(store: &Store) -> Result<Vec<u64>> {
    let kept = store.kv_get(WAITING_KEY)?;
    Ok(kept
        .and_then(|l| serde_json::from_str(&l).ok())
        .unwrap_or_default())
}

fn save_waiting(store: &mut Store, ids: &[u64]) -> Result<()> {
    let list = serde_json::to_string(ids).map_err(|e| CoreError::Parse(e.to_string()))?;
    store.kv_set(WAITING_KEY, &list)
}

/// The threads that changed, for each mail.
fn changed(mails: Vec<Vec<u64>>) -> Vec<u64> {
    let count = mails.iter().filter(|t| !t.is_empty()).count();
    if count > 0 {
        tracing::info!(count, "new mail filtered");
    }
    let mut threads = mails.concat();
    threads.sort_unstable();
    threads.dedup();
    threads
}

/// Uses `filters` on one mail. Returns the threads that changed, and whether
/// one of them needs its text, which is not here yet.
fn use_on(
    store: &mut Store,
    acct: AccountId,
    id: u64,
    filters: &[Filter],
    folders: bool,
) -> Result<(Vec<u64>, bool)> {
    let Some(mail) = store.headers(acct, id)? else {
        return Ok((Vec::new(), false));
    };
    let mut waits = false;
    let mut does: Vec<(OpKind, Option<&str>)> = Vec::new();
    for f in filters.iter().filter(|f| f.matches(&mail)) {
        match store.text_has(acct, id, &f.text)? {
            Some(true) => {}
            Some(false) => continue,
            None => {
                waits = true;
                continue;
            }
        }
        for (kind, label) in f.does(folders) {
            // A mail has one folder: that of the first filter.
            let again = match kind {
                OpKind::SetLabel(_) => does.contains(&(kind, label)),
                _ => does.iter().any(|(k, _)| *k == kind),
            };
            if !again {
                does.push((kind, label));
            }
        }
    }
    if folders && does.iter().any(|(k, _)| *k == OpKind::Move) {
        does.retain(|(k, _)| *k != OpKind::Archive);
    }
    does.sort_by_key(|(k, _)| *k == OpKind::Archive);
    let threads = match does.is_empty() {
        true => Vec::new(),
        false => store.apply_filtered(acct, id, &does)?,
    };
    Ok((threads, waits))
}

/// Messages in one entry of the queue.
const CHUNK: usize = 100;

/// Does what `filter` says to the mail that is in the Inbox already. Returns
/// what changed and the number of mails. The ops are in the order to undo them.
pub(crate) fn sort_inbox(
    store: &mut Store,
    acct: AccountId,
    filter: &Filter,
    folders: bool,
) -> Result<(Applied, u32)> {
    let mut mails = Vec::new();
    for id in store.all_with_label(acct, "\\Inbox")? {
        if store.headers(acct, id)?.is_some_and(|m| filter.matches(&m))
            && store.text_has(acct, id, &filter.text)? == Some(true)
        {
            mails.push(id);
        }
    }
    let mut out = Applied::default();
    let mut changed = BTreeSet::new();
    for part in mails.chunks(CHUNK) {
        let (applied, ids) = store.apply_to_many(acct, part, &filter.does(folders))?;
        out.ops.extend(applied.ops);
        out.threads.extend(applied.threads);
        changed.extend(ids);
    }
    out.ops.reverse();
    out.threads.sort_unstable();
    out.threads.dedup();
    Ok((out, changed.len() as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_found_whole() {
        for (text, words) in [
            ("Anna Berg <anna@x.no>", "anna"),
            ("Anna Berg <anna@x.no>", "berg <anna"),
            ("Anna Berg <anna@x.no>", "ANNA@X.NO"),
            ("anna@x.no", "@x.no"),
            ("news@mail.example.com", "example.com"),
            ("Invoice #12: paid", "#12"),
            ("ISTANBUL'da toplantı", "istanbul"),
            ("Şirket yemeği", "sirket"),
            ("anything", ""),
        ] {
            assert!(has_words(text, words), "{text} {words}");
        }
        for (text, words) in [
            ("joanna@x.no", "anna"),
            ("mary.ann@x.no", "ann@x.no"),
            ("ann@x.no.example", "ann@x.no"),
            ("Invoices", "invoice"),
            ("a b", "b a"),
        ] {
            assert!(!has_words(text, words), "{text} {words}");
        }
    }

    #[test]
    fn a_filter_needs_a_text_and_an_action() {
        let f = |from: &str, label: &str, read| Filter {
            from: from.into(),
            label: label.into(),
            read,
            ..Filter::default()
        };
        assert!(f(" ", "Work", true).checked(false).is_err());
        assert!(f("@", "Work", true).checked(false).is_err());
        assert!(f("a", " ", false).checked(false).is_err());
        assert!(f("a", "Inbox", false).checked(false).is_err());
        let ok = f(" a ", " Work / A", false).checked(false).unwrap();
        assert_eq!((ok.from.as_str(), ok.label.as_str()), ("a", "Work/A"));
    }
}
