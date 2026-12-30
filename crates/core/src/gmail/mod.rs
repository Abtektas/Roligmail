//! Gmail over IMAP: the operations sync needs, and the real session.

pub mod labels;
pub(crate) mod parse;
pub(crate) use parse::{format_mailbox, is_plain_address, read_sender, trusted_sender};
mod patience;
mod session;

pub use session::GmailSession;

use crate::Result;
use crate::store::{Flags, MessageMeta};
use std::future::Future;
use std::ops::RangeInclusive;

/// The folders we use, found by their special-use attribute (RFC 6154),
/// never by their localised name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpecialUse {
    /// `[Gmail]/All Mail`: every message except Spam and Trash.
    All,
    Junk,
    Trash,
    /// Only to append drafts and look them up: not in [`SpecialUse::SYNCED`],
    /// because every draft is in All Mail too.
    Drafts,
}

impl SpecialUse {
    /// Initial sync order: everything first, then Spam and Trash.
    pub const SYNCED: [SpecialUse; 3] = [SpecialUse::All, SpecialUse::Junk, SpecialUse::Trash];

    pub fn from_attr(attr: &str) -> Option<SpecialUse> {
        SpecialUse::SYNCED.into_iter().find(|f| f.attr() == attr)
    }

    pub fn attr(self) -> &'static str {
        match self {
            SpecialUse::All => "\\All",
            SpecialUse::Junk => "\\Junk",
            SpecialUse::Trash => "\\Trash",
            SpecialUse::Drafts => "\\Drafts",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectInfo {
    pub uidvalidity: u32,
    pub uidnext: u32,
    pub highestmodseq: u64,
    pub exists: u32,
}

/// Mutable state of a message that changed since a MODSEQ.
#[derive(Debug, Clone, PartialEq)]
pub struct FlagUpdate {
    pub uid: u32,
    pub flags: Flags,
    pub labels: Vec<String>,
    pub modseq: u64,
}

/// What the sync engine needs from an IMAP connection. Every method works
/// on the folder chosen by the last `select`.
pub trait ImapOps {
    fn select(&mut self, folder: SpecialUse) -> impl Future<Output = Result<SelectInfo>> + Send;
    fn fetch_meta(
        &mut self,
        uids: RangeInclusive<u32>,
    ) -> impl Future<Output = Result<Vec<MessageMeta>>> + Send;
    fn fetch_changed(
        &mut self,
        since_modseq: u64,
        uids: RangeInclusive<u32>,
    ) -> impl Future<Output = Result<Vec<FlagUpdate>>> + Send;
    fn search_all_uids(&mut self) -> impl Future<Output = Result<Vec<u32>>> + Send;
    /// `UID SEARCH X-GM-RAW`, Gmail's own search syntax.
    fn search_raw(&mut self, gmail_query: &str) -> impl Future<Output = Result<Vec<u32>>> + Send;
    /// [`ImapOps::search_raw`] among `uids` only.
    fn search_raw_in(
        &mut self,
        uids: RangeInclusive<u32>,
        gmail_query: &str,
    ) -> impl Future<Output = Result<Vec<u32>>> + Send;
    /// The whole RFC 822 message (`BODY.PEEK[]`).
    fn fetch_raw(&mut self, uid: u32) -> impl Future<Output = Result<Vec<u8>>> + Send;
    /// `UID STORE ±X-GM-LABELS`, without `.SILENT`. Returns the UIDs the
    /// server answered for; a UID that is gone is simply absent.
    fn store_labels(
        &mut self,
        uids: &[u32],
        add: bool,
        labels: &[&str],
    ) -> impl Future<Output = Result<Vec<u32>>> + Send;
    /// Makes a label, by its name as we store it; at Microsoft 365 a folder,
    /// and those above it. One that is there already
    /// is no error, and neither is a name the server does not want: putting
    /// the label on a message then says so.
    fn create_label(&mut self, name: &str) -> impl Future<Output = Result<()>> + Send;
    /// Gives a label another name, and with it the labels below it.
    fn rename_label(&mut self, from: &str, to: &str) -> impl Future<Output = Result<()>> + Send;
    /// Deletes a label. Its mail stays, and so do the labels below it. A folder
    /// of Microsoft 365 goes to Trash, with all that is in it.
    fn delete_label(&mut self, name: &str) -> impl Future<Output = Result<()>> + Send;
    /// The labels of the user; at Microsoft 365 the folders, by the names of
    /// their labels. Also those without mail.
    fn folder_names(&mut self) -> impl Future<Output = Result<Vec<String>>> + Send;
    /// Puts messages in the folder with this label: `\Inbox`, `\Sent`, one of
    /// [`ImapOps::folder_names`], or the archive if it is empty. Returns the UIDs
    /// that are there now.
    fn move_to_folder(
        &mut self,
        uids: &[u32],
        folder: &str,
    ) -> impl Future<Output = Result<Vec<u32>>> + Send;
    /// `UID STORE ±FLAGS`, without `.SILENT`. Returns the UIDs answered for.
    fn store_flags(
        &mut self,
        uids: &[u32],
        add: bool,
        flags: Flags,
    ) -> impl Future<Output = Result<Vec<u32>>> + Send;
    /// `UID MOVE` to another folder. Returns `(old_uid, new_uid)` pairs from
    /// `COPYUID`; empty if the server sent none.
    fn move_uids(
        &mut self,
        uids: &[u32],
        to: SpecialUse,
    ) -> impl Future<Output = Result<Vec<(u32, u32)>>> + Send;
    /// `UID STORE +FLAGS (\Deleted)` then `UID EXPUNGE`. Callers make sure
    /// the selected folder is Trash or Junk: in All Mail this would be
    /// irreversible.
    fn expunge_uids(&mut self, uids: &[u32]) -> impl Future<Output = Result<()>> + Send;
    /// `UID SEARCH X-GM-MSGID <id>` in the selected folder.
    fn search_msgid(&mut self, gm_msgid: u64) -> impl Future<Output = Result<Option<u32>>> + Send;
    /// `UID SEARCH X-GM-THRID <id>` in the selected folder.
    fn search_thrid(&mut self, gm_thrid: u64) -> impl Future<Output = Result<Vec<u32>>> + Send;
    /// UIDs in the selected folder whose Message-ID header is `id` (without
    /// angle brackets). Plain IMAP, not Gmail's search index, which lags.
    fn search_message_id(&mut self, id: &str) -> impl Future<Output = Result<Vec<u32>>> + Send;
    /// Appends a raw draft to the Drafts folder, marked as read. Find it by
    /// its Message-ID, in All Mail too: the server's APPENDUID is lost in
    /// `async-imap`. After any error the draft may or may not be there; the
    /// connection is unusable unless the error is [`CoreError::Rejected`].
    fn append_draft(&mut self, raw: &[u8]) -> impl Future<Output = Result<()>> + Send;
}

/// Result of one IDLE round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleOutcome {
    /// The server reported a change (new mail, expunge, flags).
    Changed,
    /// `max` passed without news; IDLE should be re-issued.
    Timeout,
}

/// IMAP IDLE on the selected folder.
pub trait Idle {
    /// Waits for a change, at most `max` (Gmail drops IDLE after ~10 min,
    /// so callers re-issue it every 9).
    fn idle_wait(
        &mut self,
        max: std::time::Duration,
    ) -> impl Future<Output = Result<IdleOutcome>> + Send;
}

/// Whether `id` can go into a search command as it is.
pub(crate) fn check_message_id(id: &str) -> crate::Result<()> {
    if !id.is_ascii() || id.contains(['\r', '\n', '"', '\\']) {
        return Err(crate::CoreError::Imap("bad Message-ID".into()));
    }
    Ok(())
}
