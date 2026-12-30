//! The `threads` table: a per-thread summary cache of `messages`, kept in
//! step inside the same transaction, so the list view reads one table.

use crate::store::{Sender, snooze};
use crate::{AccountId, Result};
use rusqlite::types::Value;
use rusqlite::{Connection, Transaction, params, params_from_iter};

/// Inbox tab. Gmail has five categories; we show two tabs. As in Gmail,
/// mail of a category without its own tab is listed in Primary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// Everything but `promotions`: `primary`, `updates`, `social`,
    /// `forums`, and messages whose category is not known yet.
    Primary,
    /// Only `promotions`.
    Promotions,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Inbox(Category),
    Label(String),
    Starred,
    /// Out of the Inbox until a time that the user chose.
    Snoozed,
    Sent,
    Spam,
    Trash,
    All,
}

/// Keyset pagination cursor: the last row of the previous page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadCursor {
    pub last_date: i64,
    pub thrid: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadSummary {
    pub thrid: u64,
    pub last_date: i64,
    pub subject: String,
    /// Distinct senders, in order of their first message.
    pub participants: Vec<Sender>,
    pub unread_count: u32,
    pub message_count: u32,
    /// Bit set of system labels on any message of the thread:
    /// 1 `\Inbox`, 2 `\Sent`, 4 `\Starred`, 8 `\Important`, 16 `\Draft`.
    pub label_mask: u32,
    /// Snippet of the newest message that has one; `None` until a body
    /// of the thread is downloaded.
    pub snippet: Option<String>,
    /// Some downloaded message of the thread has an attachment.
    pub has_attachments: bool,
    /// Some message of the thread in All Mail has a star.
    pub starred: bool,
    /// The user's labels on its messages in All Mail.
    pub labels: Vec<String>,
    /// When it comes back to the Inbox.
    pub snoozed_until: Option<i64>,
}

/// What a notification needs to know about a new Inbox message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxMessage {
    pub thrid: u64,
    pub from: Sender,
    pub subject: String,
    pub unread: bool,
    /// The tab its conversation is listed in.
    pub category: Category,
}

/// Recomputes the summary row of one thread; removes it if no message
/// of the thread is left.
pub(super) fn refresh(tx: &Transaction, acct: AccountId, thrid: i64) -> Result<()> {
    tx.execute(
        "DELETE FROM threads WHERE account_id = ?1 AND id = ?2",
        params![acct, thrid],
    )?;
    tx.execute(
        r#"INSERT INTO threads (id, account_id, last_date, subject, participants,
                               unread_count, message_count, label_mask)
           SELECT ?2, ?1,
             -- One that was snoozed is as new as its return.
             max(max(internal_date), coalesce(
                 (SELECT json_extract(value, '$."' || ?2 || '"') FROM kv WHERE key = ?3), 0)),
             (SELECT subject FROM messages WHERE account_id = ?1 AND gm_thrid = ?2
              ORDER BY internal_date, id LIMIT 1),
             (SELECT coalesce(group_concat(from_addr, ', '), '') FROM
                (SELECT from_addr, min(internal_date) AS d FROM messages
                 WHERE account_id = ?1 AND gm_thrid = ?2 GROUP BY from_addr ORDER BY d)),
             sum((flags & 1) = 0), count(*),
             (SELECT coalesce(sum(DISTINCT CASE l.name
                  WHEN '\Inbox' THEN 1 WHEN '\Sent' THEN 2 WHEN '\Starred' THEN 4
                  WHEN '\Important' THEN 8 WHEN '\Draft' THEN 16 ELSE 0 END), 0)
              FROM messages m JOIN message_labels ml ON ml.message_id = m.id
              JOIN labels l ON l.id = ml.label_id
              WHERE m.account_id = ?1 AND m.gm_thrid = ?2)
           FROM messages WHERE account_id = ?1 AND gm_thrid = ?2
           HAVING count(*) > 0"#,
        params![acct, thrid, snooze::BACK],
    )?;
    Ok(())
}

const HAS_LABEL: &str =
    "EXISTS (SELECT 1 FROM message_labels ml JOIN labels l ON l.id = ml.label_id
                          WHERE ml.message_id = m.id AND l.name = ?)";

/// Category of the thread of message `m`: that of its newest `\Inbox`
/// message, since Gmail lists a conversation in one tab. Unknown counts
/// as primary.
const THREAD_CATEGORY: &str = r#"coalesce((SELECT n.category FROM messages n
        JOIN message_labels nl ON nl.message_id = n.id
        JOIN labels nlab ON nlab.id = nl.label_id
        WHERE n.account_id = m.account_id AND n.gm_thrid = m.gm_thrid
          AND nlab.name = '\Inbox'
        ORDER BY n.internal_date DESC, n.id DESC LIMIT 1), 'primary')"#;

fn in_folder(special_use: &str) -> String {
    format!("m.folder_id IN (SELECT id FROM folders WHERE special_use = '{special_use}')")
}

/// SQL condition on message `m` for `view`; pushes its parameters.
fn view_cond(view: &View, args: &mut Vec<Value>) -> String {
    match view {
        View::Inbox(Category::Primary) => {
            args.push(Value::Text("\\Inbox".into()));
            format!("{HAS_LABEL} AND {THREAD_CATEGORY} <> 'promotions'")
        }
        View::Inbox(Category::Promotions) => {
            args.push(Value::Text("\\Inbox".into()));
            format!("{HAS_LABEL} AND {THREAD_CATEGORY} = 'promotions'")
        }
        // Without Spam and Trash, as in Gmail. For the `+` see below.
        View::Label(name) => {
            args.push(Value::Text(name.clone()));
            format!(
                "m.id IN (SELECT ml.message_id FROM message_labels ml JOIN labels l ON l.id = ml.label_id
                           WHERE l.name = ?) AND +{}",
                in_folder("\\All")
            )
        }
        View::Sent => {
            args.push(Value::Text("\\Sent".into()));
            HAS_LABEL.to_string()
        }
        // Found through the label, which has an index. The `+` keeps SQLite
        // from walking through the whole of All Mail instead.
        View::Starred => format!(
            r"m.id IN (SELECT ml.message_id FROM message_labels ml JOIN labels l ON l.id = ml.label_id
                       WHERE l.name = '\Starred')
              AND (m.flags & 2) <> 0 AND +{}",
            in_folder("\\All")
        ),
        View::Snoozed => {
            args.push(Value::Text(snooze::WAITING.into()));
            format!(
                r"m.gm_thrid IN (SELECT json_extract(s.value, '$.thrid')
                                 FROM kv, json_each(kv.value) s WHERE kv.key = ?)
                  AND NOT EXISTS (SELECT 1 FROM messages i
                                  JOIN message_labels il ON il.message_id = i.id
                                  JOIN labels ON labels.id = il.label_id
                                  WHERE i.account_id = m.account_id AND i.gm_thrid = m.gm_thrid
                                    AND labels.name = '\Inbox')
                  AND {}",
                in_folder("\\All")
            )
        }
        View::Spam => in_folder("\\Junk"),
        View::Trash => in_folder("\\Trash"),
        View::All => in_folder("\\All"),
    }
}

/// The user's labels with mail outside Spam and Trash, sorted without regard
/// to case. The table keeps a label that Gmail no longer has; it has no mail.
pub(super) fn labels(conn: &Connection, acct: AccountId) -> Result<Vec<String>> {
    let sql = format!(
        "SELECT l.name FROM labels l
         WHERE l.account_id = ? AND substr(l.name, 1, 1) <> '\\'
           AND EXISTS (SELECT 1 FROM message_labels ml CROSS JOIN messages m ON m.id = ml.message_id
                       WHERE ml.label_id = l.id AND {})",
        in_folder("\\All")
    );
    let mut names = conn
        .prepare_cached(&sql)?
        .query_map([acct], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    names.sort_by_cached_key(|n| (n.to_lowercase(), n.clone()));
    Ok(names)
}

/// Conversations in `view` with an unread message in that view, as
/// Gmail counts them (from `\Seen`).
pub(super) fn unread(conn: &Connection, acct: AccountId, view: &View) -> Result<u32> {
    let mut args: Vec<Value> = vec![Value::Integer(acct)];
    let cond = view_cond(view, &mut args);
    let sql = format!(
        "SELECT count(DISTINCT m.gm_thrid) FROM messages m
         WHERE m.account_id = ? AND (m.flags & 1) = 0 AND {cond}"
    );
    Ok(conn
        .prepare_cached(&sql)?
        .query_row(params_from_iter(args), |r| r.get(0))?)
}

pub(super) fn list(
    conn: &Connection,
    acct: AccountId,
    view: &View,
    unread: Option<&[u64]>,
    after: Option<ThreadCursor>,
    limit: u32,
) -> Result<Vec<ThreadSummary>> {
    // The view condition applies to the messages of a thread: a thread is
    // listed when at least one of its messages matches.
    let mut args: Vec<Value> = vec![Value::Integer(acct)];
    let matches = if matches!(
        view,
        View::Label(_) | View::Starred | View::Snoozed | View::Spam | View::Trash
    ) {
        // Few threads match: collect them first. Asking every thread in turn
        // reads the whole mailbox when there are fewer than `limit`. So does
        // the index on the account, which the `+` rules out.
        args.push(Value::Integer(acct));
        let cond = view_cond(view, &mut args);
        format!("t.id IN (SELECT m.gm_thrid FROM messages m WHERE +m.account_id = ? AND {cond})")
    } else {
        let cond = view_cond(view, &mut args);
        format!(
            "EXISTS (SELECT 1 FROM messages m
                     WHERE m.account_id = t.account_id AND m.gm_thrid = t.id AND {cond})"
        )
    };
    let unread = match unread {
        Some(keep) => {
            args.push(Value::Text(serde_json::json!(keep).to_string()));
            "AND (t.unread_count > 0 OR t.id IN (SELECT value FROM json_each(?)))"
        }
        None => "",
    };
    let keyset = match after {
        Some(c) => {
            args.push(Value::Integer(c.last_date));
            args.push(Value::Integer(c.thrid as i64));
            "AND (t.last_date, t.id) < (?, ?)"
        }
        None => "",
    };
    args.push(Value::Integer(limit.into()));
    // A star in Trash or Spam does not count.
    let all_mail = in_folder("\\All");
    let sql = format!(
        "SELECT t.id, t.last_date, t.subject, t.unread_count,
                t.message_count, t.label_mask,
                (SELECT s.snippet FROM messages s
                 WHERE s.account_id = t.account_id AND s.gm_thrid = t.id
                   AND s.snippet IS NOT NULL
                 ORDER BY s.internal_date DESC LIMIT 1),
                EXISTS (SELECT 1 FROM messages a
                        WHERE a.account_id = t.account_id AND a.gm_thrid = t.id
                          AND a.has_attachments = 1),
                (SELECT json_group_array(json_object(
                            'name', p.from_name, 'address', p.from_email, 'raw', p.from_addr))
                 FROM (SELECT from_name, from_email, from_addr, min(internal_date) AS d
                       FROM messages WHERE account_id = t.account_id AND gm_thrid = t.id
                       GROUP BY from_addr, from_email ORDER BY d) p),
                EXISTS (SELECT 1 FROM messages m
                        WHERE m.account_id = t.account_id AND m.gm_thrid = t.id
                          AND (m.flags & 2) <> 0 AND {all_mail}),
                (SELECT json_group_array(name) FROM
                   (SELECT DISTINCT l.name FROM messages m
                    JOIN message_labels ml ON ml.message_id = m.id
                    JOIN labels l ON l.id = ml.label_id
                    WHERE m.account_id = t.account_id AND m.gm_thrid = t.id
                      AND substr(l.name, 1, 1) <> '\\' AND {all_mail}
                    ORDER BY l.name))
         FROM threads t
         WHERE t.account_id = ?
           AND {matches}
           {unread}
           {keyset}
         ORDER BY t.last_date DESC, t.id DESC
         LIMIT ?"
    );
    let snoozed = snooze::times(conn)?;
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), |r| {
        Ok(ThreadSummary {
            snoozed_until: snoozed.get(&r.get(0)?).copied(),
            thrid: r.get::<_, i64>(0)? as u64,
            last_date: r.get(1)?,
            subject: r.get(2)?,
            participants: serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or_default(),
            unread_count: r.get(3)?,
            message_count: r.get(4)?,
            label_mask: r.get(5)?,
            snippet: r.get(6)?,
            has_attachments: r.get(7)?,
            starred: r.get(9)?,
            labels: serde_json::from_str(&r.get::<_, String>(10)?).unwrap_or_default(),
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

/// Those of `gm_msgids` that are in the Inbox, oldest first.
pub(super) fn inbox_messages(
    conn: &Connection,
    acct: AccountId,
    gm_msgids: &[u64],
) -> Result<Vec<InboxMessage>> {
    let sql = format!(
        "SELECT m.internal_date, m.gm_thrid, m.from_name, m.from_email, m.from_addr, m.subject,
                (m.flags & 1) = 0, {THREAD_CATEGORY} = 'promotions'
         FROM messages m WHERE m.account_id = ? AND m.gm_msgid = ? AND {HAS_LABEL}"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let mut found = Vec::new();
    for id in gm_msgids {
        let rows = stmt.query_map(params![acct, *id as i64, "\\Inbox"], |r| {
            let message = InboxMessage {
                thrid: r.get::<_, i64>(1)? as u64,
                from: Sender {
                    name: r.get(2)?,
                    address: r.get(3)?,
                    raw: r.get(4)?,
                },
                subject: r.get(5)?,
                unread: r.get(6)?,
                category: if r.get(7)? {
                    Category::Promotions
                } else {
                    Category::Primary
                },
            };
            Ok((r.get::<_, i64>(0)?, message))
        })?;
        for row in rows {
            found.push(row?);
        }
    }
    found.sort_by_key(|(date, _)| *date);
    Ok(found.into_iter().map(|(_, m)| m).collect())
}

/// Those of `thrids` that have an unread message in `view`.
pub(super) fn unread_of(
    conn: &Connection,
    acct: AccountId,
    view: &View,
    thrids: &[u64],
) -> Result<Vec<u64>> {
    let mut out = Vec::new();
    for id in thrids {
        let mut args = vec![Value::Integer(acct), Value::Integer(*id as i64)];
        let cond = view_cond(view, &mut args);
        let sql = format!(
            "SELECT 1 FROM messages m
             WHERE m.account_id = ? AND m.gm_thrid = ? AND (m.flags & 1) = 0 AND {cond}"
        );
        if conn.prepare_cached(&sql)?.exists(params_from_iter(args))? {
            out.push(*id);
        }
    }
    Ok(out)
}
