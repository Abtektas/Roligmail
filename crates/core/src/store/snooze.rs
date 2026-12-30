//! Snoozed conversations: out of the Inbox until a time the user chose. Kept
//! here only; the mail server sees that they are archived and come back.

use super::{Applied, OpKind, Store, write_tx};
use crate::{AccountId, CoreError, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Those that wait, as JSON. [`super::View::Snoozed`] reads it too.
pub(super) const WAITING: &str = "snoozed";
/// When a conversation came back, as JSON by its id: its place in the lists is
/// that of a mail of then.
pub(super) const BACK: &str = "snoozed_back";
/// After that long a conversation goes back to its old place.
const BACK_KEEP_SECS: i64 = 30 * 86_400;
/// Longest time to snooze.
const MAX_SECS: i64 = 2 * 366 * 86_400;

/// Ids as the database has them.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Snoozed {
    thrid: i64,
    /// Unix seconds.
    until: i64,
    /// It was in the Inbox.
    inbox: bool,
    /// The messages that come to the Inbox, the newest first.
    messages: Vec<i64>,
}

/// What came back to the Inbox.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Woken {
    /// Every conversation that changed.
    pub threads: Vec<u64>,
    /// The newest message of each that came back.
    pub messages: Vec<u64>,
}

fn read<T: DeserializeOwned + Default>(conn: &Connection, key: &str) -> Result<T> {
    let kept: Option<String> = conn
        .prepare_cached("SELECT value FROM kv WHERE key = ?1")?
        .query_row([key], |r| r.get(0))
        .optional()?;
    // Unreadable counts as none: the mail is in All Mail.
    Ok(kept
        .and_then(|l| serde_json::from_str(&l).ok())
        .unwrap_or_default())
}

/// The time of each conversation that waits, by its id in the database.
pub(super) fn times(conn: &Connection) -> Result<BTreeMap<i64, i64>> {
    let all: Vec<Snoozed> = read(conn, WAITING)?;
    Ok(all.into_iter().map(|s| (s.thrid, s.until)).collect())
}

impl Store {
    /// Changes one of the lists in a transaction: the sync and the window
    /// each have a connection.
    fn change<T: DeserializeOwned + Serialize + Default>(
        &mut self,
        key: &str,
        change: impl FnOnce(&mut T),
    ) -> Result<()> {
        let tx = write_tx(&mut self.conn)?;
        let mut list = read(&tx, key)?;
        change(&mut list);
        let list = serde_json::to_string(&list).map_err(|e| CoreError::Parse(e.to_string()))?;
        tx.execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, list],
        )?;
        Ok(tx.commit()?)
    }

    fn forget_snooze(&mut self, thrid: i64) -> Result<()> {
        self.change(WAITING, |all: &mut Vec<Snoozed>| {
            all.retain(|s| s.thrid != thrid)
        })
    }

    /// The messages of a conversation in All Mail without drafts, the newest
    /// first, and whether each is in the Inbox.
    fn snoozable(&self, acct: AccountId, thrid: i64) -> Result<Vec<(i64, bool)>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT gm_msgid, inbox FROM (
               SELECT m.gm_msgid, m.internal_date, m.id,
                 EXISTS (SELECT 1 FROM message_labels ml JOIN labels l ON l.id = ml.label_id
                         WHERE ml.message_id = m.id AND l.name = '\\Inbox') AS inbox,
                 EXISTS (SELECT 1 FROM message_labels ml JOIN labels l ON l.id = ml.label_id
                         WHERE ml.message_id = m.id AND l.name = '\\Draft') AS draft
               FROM messages m WHERE m.account_id = ?1 AND m.gm_thrid = ?2
                 AND m.folder_id IN (SELECT id FROM folders WHERE special_use = '\\All'))
             WHERE NOT draft ORDER BY internal_date DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![acct, thrid], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Takes a conversation out of the Inbox until `until`. One that waits
    /// already gets the new time.
    pub fn snooze(&mut self, acct: AccountId, thrid: u64, until: i64, now: i64) -> Result<Applied> {
        if until <= now || until > now + MAX_SECS {
            return Err(CoreError::Refused("not a time to snooze until".into()));
        }
        let id = thrid as i64;
        let all = self.snoozable(acct, id)?;
        let newest = all.first().ok_or(CoreError::NotFound)?.0;
        let there: Vec<i64> = all.iter().filter(|m| m.1).map(|m| m.0).collect();
        let inbox = !there.is_empty();
        self.change(WAITING, |list: &mut Vec<Snoozed>| {
            match list.iter_mut().find(|s| s.thrid == id) {
                Some(s) if !inbox => s.until = until,
                _ => {
                    list.retain(|s| s.thrid != id);
                    list.push(Snoozed {
                        thrid: id,
                        until,
                        inbox,
                        messages: if inbox { there.clone() } else { vec![newest] },
                    });
                }
            }
        })?;
        self.change(BACK, |back: &mut BTreeMap<i64, i64>| {
            back.remove(&id);
        })?;
        let ids: Vec<u64> = there.iter().map(|m| *m as u64).collect();
        let (mut applied, _) = self.apply_to_many(acct, &ids, &[(OpKind::Archive, None)])?;
        if applied.threads.is_empty() {
            applied.threads.push(thrid);
        }
        Ok(applied)
    }

    /// When a conversation comes back, if it waits.
    pub fn snoozed_until(&self, thrid: u64) -> Result<Option<i64>> {
        Ok(times(&self.conn)?.get(&(thrid as i64)).copied())
    }

    /// Takes [`Self::snooze`] back: the conversation is again where it was.
    pub fn unsnooze(&mut self, acct: AccountId, thrid: u64, folders: bool) -> Result<Applied> {
        let id = thrid as i64;
        let all: Vec<Snoozed> = read(&self.conn, WAITING)?;
        let mut applied = Applied::default();
        if let Some(s) = all.iter().find(|s| s.thrid == id && s.inbox) {
            applied = self.put_back(acct, s, folders)?.0;
        }
        self.forget_snooze(id)?;
        if applied.threads.is_empty() {
            applied.threads.push(thrid);
        }
        Ok(applied)
    }

    /// Those that are still in All Mail, and out of the Inbox. Also returns
    /// the newest.
    fn put_back(
        &mut self,
        acct: AccountId,
        s: &Snoozed,
        folders: bool,
    ) -> Result<(Applied, Option<u64>)> {
        let there = self.snoozable(acct, s.thrid)?;
        let kept = |m: &&i64| there.contains(&(**m, false));
        let ids: Vec<u64> = s.messages.iter().filter(kept).map(|m| *m as u64).collect();
        let how = match folders {
            true => (OpKind::Move, Some("\\Inbox")),
            false => (OpKind::Unarchive, None),
        };
        let (applied, _) = self.apply_to_many(acct, &ids, &[how])?;
        Ok((applied, ids.first().copied()))
    }

    /// Brings back what is due, unread and on top of the lists. A
    /// conversation that is in the Inbox for another reason, such as an
    /// answer, waits no longer.
    pub fn wake_snoozed(&mut self, acct: AccountId, folders: bool, now: i64) -> Result<Woken> {
        let mut out = Woken::default();
        for s in read::<Vec<Snoozed>>(&self.conn, WAITING)? {
            let there = self.snoozable(acct, s.thrid)?;
            if !there.iter().any(|m| m.1) {
                if s.until > now {
                    continue;
                }
                // First, so that the changes below put it there.
                self.change(BACK, |back: &mut BTreeMap<i64, i64>| {
                    back.retain(|_, at| *at > now - BACK_KEEP_SECS);
                    back.insert(s.thrid, now);
                })?;
                let (applied, newest) = self.put_back(acct, &s, folders)?;
                out.threads.extend(applied.threads);
                if let Some(id) = newest {
                    self.apply_to_many(acct, &[id], &[(OpKind::SetSeen(false), None)])?;
                    out.messages.push(id);
                }
            }
            self.forget_snooze(s.thrid)?;
        }
        Ok(out)
    }

    /// When the next one is due.
    pub fn next_snoozed_at(&self) -> Result<Option<i64>> {
        Ok(times(&self.conn)?.into_values().min())
    }
}
