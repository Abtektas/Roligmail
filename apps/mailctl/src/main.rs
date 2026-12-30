//! `mailctl`: drive the Roligmail core from a terminal.

use roligmail_core::accounts::{self, AccountNo, InAccount};
use roligmail_core::events::CoreEvent;
use roligmail_core::merge;
use roligmail_core::search::{SearchHit, parse_query};
use roligmail_core::service::{MailService, default_data_dir};
use roligmail_core::session::Session;
use roligmail_core::store::{Category, Flags, Sender, View};
use roligmail_core::{AuthError, CoreError, Result};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tokio::task::JoinSet;

const USAGE: &str = "\
usage: mailctl <command>

  accounts
  login --client <client_secret.json> [--account <account>]
  sync [--once] [--account <account>]
  list [--view inbox|promotions|starred|snoozed|sent|spam|trash|all|label:<name>] [--limit 20] [--account <account>]
  show <thread-id>
  search <query> [--limit 20] [--account <account>]
  health [--account <account>]

<account> is a number or an address from `mailctl accounts`. Without it a command
covers every account, and login adds one or signs in again to the one it has.
A <thread-id> such as 2-1234 starts with the number of its account.

Data lives in ~/Library/Application Support/mailclient, on Linux in ~/.local/share/mailclient
(override with MAILCLIENT_DATA_DIR).";

#[tokio::main]
async fn main() -> ExitCode {
    // Die quietly when the reader goes away (`mailctl list | head`), like
    // other Unix tools, instead of panicking in `println!`.
    // SAFETY: called before any other thread runs Rust code that writes.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage) => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Core(e)) => {
            eprintln!("{}", message(&e));
            ExitCode::FAILURE
        }
        Err(Failure::NoAccount(wanted)) => {
            eprintln!("There is no account {wanted:?}. See: mailctl accounts");
            ExitCode::FAILURE
        }
        Err(Failure::Reported) => ExitCode::FAILURE,
    }
}

fn message(e: &CoreError) -> String {
    match e {
        CoreError::Auth(AuthError::InvalidGrant | AuthError::PasswordRejected) => {
            format!("Not signed in (or the sign-in expired). {SIGN_IN}")
        }
        CoreError::SyncBusy => "Another Roligmail process is syncing this mailbox.".to_owned(),
        e => format!("error: {e}"),
    }
}

const SIGN_IN: &str = "Sign in in the Roligmail app, or run: mailctl login --client <json>";

enum Failure {
    Usage,
    Core(CoreError),
    /// `--account` names none that is here.
    NoAccount(String),
    /// The user was told already.
    Reported,
}

impl From<CoreError> for Failure {
    fn from(e: CoreError) -> Self {
        Failure::Core(e)
    }
}

fn data_dir() -> Result<PathBuf> {
    match std::env::var_os("MAILCLIENT_DATA_DIR") {
        Some(d) => Ok(PathBuf::from(d)),
        None => default_data_dir(),
    }
}

/// The value after `--name`, if present.
fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn limit(args: &[String]) -> std::result::Result<u32, Failure> {
    flag(args, "--limit").map_or(Ok(20), |v| v.parse().map_err(|_| Failure::Usage))
}

/// The value of `--account`. A mistyped one is an error: without the option a
/// command goes to every account.
fn wanted(args: &[String]) -> std::result::Result<Option<&str>, Failure> {
    let given = args.iter().enumerate();
    let mut given = given.filter(|(_, a)| a.starts_with("--account"));
    match (given.next(), given.next()) {
        (None, _) => Ok(None),
        (Some((i, name)), None) if name == "--account" => match args.get(i + 1) {
            Some(value) if !value.starts_with("--") => Ok(Some(value)),
            _ => Err(Failure::Usage),
        },
        _ => Err(Failure::Usage),
    }
}

/// The account that `--account` names.
fn named(dir: &Path, args: &[String]) -> std::result::Result<Option<AccountNo>, Failure> {
    let find = |w: &str| accounts::find(dir, w).ok_or_else(|| Failure::NoAccount(w.to_owned()));
    wanted(args)?.map(find).transpose()
}

type Service = MailService<Session>;

/// The accounts a command is for. A fault in one is told and does not keep the
/// others from answering.
struct Chosen {
    services: Vec<Service>,
    /// Whether output has to say which account it is about.
    several: bool,
    failed: bool,
}

impl Chosen {
    /// The account that `--account` names, or else all.
    fn open(dir: &Path, args: &[String]) -> std::result::Result<Chosen, Failure> {
        let numbers = match named(dir, args)? {
            Some(number) => vec![number],
            None => accounts::numbers(dir),
        };
        if numbers.is_empty() {
            return Err(CoreError::from(AuthError::InvalidGrant).into());
        }
        let mut chosen = Chosen {
            services: Vec::new(),
            several: numbers.len() > 1,
            failed: false,
        };
        for number in numbers {
            let opened = MailService::open_account(dir, number);
            if let Some(svc) = chosen.check(number, opened) {
                chosen.services.push(svc);
            }
        }
        Ok(chosen)
    }

    /// What stands in front of a line about `account`.
    fn tag(&self, account: AccountNo) -> String {
        if self.several {
            format!("[{account}] ")
        } else {
            String::new()
        }
    }

    fn check<T>(&mut self, account: AccountNo, result: Result<T>) -> Option<T> {
        let failed = |e| {
            eprintln!("{}{}", self.tag(account), message(&e));
            self.failed = true;
        };
        result.map_err(failed).ok()
    }

    /// The answer of each account, in order.
    fn each<T>(&mut self, ask: impl Fn(&Service) -> Result<T>) -> Vec<T> {
        let answers = self.services.iter().map(|s| (s.number(), ask(s)));
        let answers: Vec<_> = answers.collect();
        let mut good = Vec::new();
        for (account, answer) in answers {
            good.extend(self.check(account, answer));
        }
        good
    }

    fn end(self) -> std::result::Result<(), Failure> {
        if self.failed {
            return Err(Failure::Reported);
        }
        Ok(())
    }
}

async fn run(args: &[String]) -> std::result::Result<(), Failure> {
    let Some(cmd) = args.first() else {
        return Err(Failure::Usage);
    };
    let rest = &args[1..];
    let dir = data_dir()?;
    match cmd.as_str() {
        "accounts" => {
            let known = accounts::list(&dir);
            for number in accounts::numbers(&dir) {
                let email = known.iter().find(|(n, _)| *n == number);
                let email = email.map_or("(not signed in, or not readable)", |(_, e)| e);
                println!("{number}  {email}");
            }
        }
        "login" => {
            let client = flag(rest, "--client").ok_or(Failure::Usage)?;
            let account = named(&dir, rest)?;
            println!("Opening the browser for Google sign-in...");
            let svc = MailService::login(&dir, account, Path::new(client)).await?;
            println!(
                "Signed in as {} (account {}). Next: mailctl sync",
                svc.email(),
                svc.number()
            );
        }
        "sync" => {
            let chosen = Chosen::open(&dir, rest)?;
            sync(chosen, rest.iter().any(|a| a == "--once")).await?
        }
        "list" => {
            let view = match flag(rest, "--view").unwrap_or("inbox") {
                "inbox" => View::Inbox(Category::Primary),
                "promotions" => View::Inbox(Category::Promotions),
                "starred" => View::Starred,
                "snoozed" => View::Snoozed,
                "sent" => View::Sent,
                "spam" => View::Spam,
                "trash" => View::Trash,
                "all" => View::All,
                other => match other.strip_prefix("label:") {
                    Some(name) if !name.is_empty() => View::Label(name.into()),
                    _ => return Err(Failure::Usage),
                },
            };
            let limit = limit(rest)?;
            let mut chosen = Chosen::open(&dir, rest)?;
            let lists = chosen.each(|svc| {
                let row = |t| (svc.number(), t);
                let rows = svc.list_threads(view.clone(), None, limit)?;
                Ok(rows.into_iter().map(row).collect())
            });
            for (account, t) in merge::by_date(lists, |(_, t)| t.last_date, limit as usize) {
                let unread = if t.unread_count > 0 { "*" } else { " " };
                let count = if t.message_count > 1 {
                    format!(" ({})", t.message_count)
                } else {
                    String::new()
                };
                println!(
                    "{} {:>22} {unread} {:<28} {}{count}",
                    fmt_date(t.last_date),
                    InAccount::new(account, t.thrid).to_string(),
                    clip(&term_line(&names(&t.participants)), 28),
                    term_line(&t.subject)
                );
            }
            chosen.end()?;
        }
        "show" => {
            // The id names the account; a bare number could be of any.
            let [id] = rest else {
                return Err(Failure::Usage);
            };
            let InAccount { account, id } = id.parse().map_err(|_| Failure::Usage)?;
            if !accounts::numbers(&dir).contains(&account) {
                return Err(Failure::NoAccount(account.to_string()));
            }
            let svc = MailService::open_account(&dir, account)?;
            let thread = svc.get_thread(id)?;
            println!("{}\n", term_line(&thread.subject));
            for m in thread.messages {
                println!("From: {}", term_line(&m.from.raw));
                if !m.to.is_empty() {
                    println!("To:   {}", term_line(&m.to.join(", ")));
                }
                println!(
                    "Date: {}{}",
                    fmt_date(m.date),
                    if m.flags.contains(Flags::SEEN) {
                        ""
                    } else {
                        "  (unread)"
                    }
                );
                let body = svc.get_message_body(m.gm_msgid).await?;
                println!(
                    "\n{}\n",
                    term_text(body.text.as_deref().unwrap_or("[no text body]").trim_end())
                );
                for p in &body.parts {
                    println!(
                        "  [{}] {} ({} bytes)",
                        term_line(&p.mime),
                        term_line(p.filename.as_deref().unwrap_or("-")),
                        p.size
                    );
                }
                println!("{}", "-".repeat(60));
            }
        }
        "search" => {
            let q = rest
                .first()
                .filter(|q| !q.starts_with("--"))
                .ok_or(Failure::Usage)?;
            let limit = limit(rest)? as usize;
            let mut chosen = Chosen::open(&dir, rest)?;
            type Hit = (AccountNo, SearchHit);
            let print = |(account, h): &Hit| {
                let subject: String = h.subject.iter().map(|s| s.text.as_str()).collect();
                println!(
                    "{} {:>22} {:<28} {}",
                    fmt_date(h.date),
                    InAccount::new(*account, h.thrid).to_string(),
                    clip(&term_line(&h.from.raw), 28),
                    term_line(&subject)
                );
            };
            let lists = chosen.each(|svc| {
                let hits = svc.search_local(q, limit as u32)?;
                Ok(hits.into_iter().map(|h| (svc.number(), h)).collect())
            });
            let local: Vec<Hit> = merge::hits(&parse_query(q), lists, |(_, h)| h.date, limit);
            local.iter().for_each(print);
            let room = limit - local.len();
            if room > 0 {
                let mut found = Vec::new();
                for svc in &chosen.services {
                    let account = svc.number();
                    let own = local.iter().filter(|(a, _)| *a == account);
                    let shown: Vec<u64> = own.map(|(_, h)| h.thrid).collect();
                    let hits = svc.search_server(q, room as u32, &shown).await;
                    found.push((account, hits));
                }
                let mut lists = Vec::new();
                for (account, hits) in found {
                    let hits = chosen.check(account, hits).unwrap_or_default();
                    lists.push(hits.into_iter().map(|h| (account, h)).collect());
                }
                let server: Vec<Hit> = merge::by_date(lists, |(_, h)| h.date, room);
                if !server.is_empty() {
                    println!("-- From Gmail --");
                    server.iter().for_each(print);
                }
            }
            chosen.end()?;
        }
        "health" => {
            let mut chosen = Chosen::open(&dir, rest)?;
            let several = chosen.several;
            for (account, email, h) in
                chosen.each(|svc| Ok((svc.number(), svc.email().to_owned(), svc.health()?)))
            {
                if several {
                    println!("account {account}: {email}");
                }
                match h.last_success_at {
                    Some(t) => println!("last sync:      {}", fmt_date(t)),
                    None => println!("last sync:      never"),
                }
                println!("pending bodies: {}", h.pending_bodies);
                println!("pending ops:    {}", h.pending_ops);
                println!("failed ops:     {}", h.failed_ops);
                println!("warning:        {}", h.warning.as_deref().unwrap_or("none"));
            }
            chosen.end()?;
        }
        _ => return Err(Failure::Usage),
    }
    Ok(())
}

/// Syncs each account over its own connection and into its own database.
async fn sync(mut chosen: Chosen, once: bool) -> std::result::Result<(), Failure> {
    let services = std::mem::take(&mut chosen.services);
    if once {
        for svc in services {
            let account = svc.number();
            let report = svc.sync_once().await;
            if let Some(r) = chosen.check(account, report) {
                println!(
                    "{}{} new, {} changed, {} removed",
                    chosen.tag(account),
                    r.new.len(),
                    r.changed.len(),
                    r.removed.len()
                );
            }
        }
        return chosen.end();
    }
    let mut running = JoinSet::new();
    for svc in services {
        let account = svc.number();
        let tag = chosen.tag(account);
        running.spawn(async move { (account, keep_syncing(&svc, &tag).await) });
    }
    while let Some(ended) = running.join_next().await {
        let (account, result) = ended.expect("syncing does not panic");
        chosen.check(account, result);
    }
    chosen.end()
}

/// Until Ctrl-C.
async fn keep_syncing(svc: &Service, tag: &str) -> Result<()> {
    let mut events = svc.subscribe();
    let handle = svc.start_sync()?;
    println!("{tag}Syncing. Ctrl-C to stop.");
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            ev = events.recv() => match ev {
                Ok(CoreEvent::NewMail(ids)) => {
                    for id in ids {
                        if let Ok(m) = svc.get_message(id) {
                            println!(
                                "{tag}new: {} | {}",
                                clip(&term_line(&m.from.raw), 28),
                                term_line(&m.subject)
                            );
                        }
                    }
                }
                Ok(CoreEvent::SyncStatus(h)) => {
                    if let Some(w) = h.warning {
                        println!("{tag}warning: {w}");
                    }
                }
                Ok(CoreEvent::AuthRequired) => println!("{tag}Sign-in expired. {SIGN_IN}"),
                Ok(CoreEvent::OpFailed { kind, subject, .. }) => {
                    println!("{tag}Action failed ({kind}): {}", term_line(&subject))
                }
                Ok(CoreEvent::SendFailed { reason, .. }) => {
                    println!("{tag}Send failed: {}", term_line(&reason))
                }
                Ok(CoreEvent::SendRetrying { reason, .. }) => {
                    println!("{tag}Not sent yet, will retry: {}", term_line(&reason))
                }
                Ok(CoreEvent::Sent { .. } | CoreEvent::OutboxChanged | CoreEvent::DraftsChanged)
                | Ok(CoreEvent::ThreadsChanged(_))
                | Err(_) => {}
            },
        }
    }
    handle.shutdown().await;
    Ok(())
}

fn names(senders: &[Sender]) -> String {
    let names: Vec<&str> = senders.iter().map(|s| s.raw.as_str()).collect();
    names.join(", ")
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        s.chars().take(n - 1).chain(['…']).collect()
    }
}

/// Mail text for a one-line terminal field (subject, address, file name).
/// Control characters (C0 including line breaks, DEL, C1) and bidi
/// overrides become visible escapes such as `\x1b`, so a sender cannot
/// send escape sequences to the terminal or fake extra lines. Tabs stay.
fn term_line(s: &str) -> String {
    escape_controls(s, false)
}

/// Like [`term_line`] for a multi-line mail body: `\n` and `\r\n` stay.
fn term_text(s: &str) -> String {
    escape_controls(s, true)
}

fn escape_controls(s: &str, keep_line_breaks: bool) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let line_break = c == '\n' || (c == '\r' && chars.peek() == Some(&'\n'));
        let bidi = matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
        if c == '\t' || (keep_line_breaks && line_break) || !(c.is_control() || bidi) {
            out.push(c);
        } else if bidi {
            let _ = write!(out, "\\u{{{:04x}}}", c as u32);
        } else {
            let _ = write!(out, "\\x{:02x}", c as u32);
        }
    }
    out
}

/// `YYYY-MM-DD HH:MM` in the local time zone.
fn fmt_date(ts: i64) -> String {
    let t: libc::time_t = ts;
    // SAFETY: `tm` is plain data; both pointers are valid for the call and
    // `localtime_r` writes only to `tm`.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return ts.to_string();
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" {
        fn tzset();
    }

    #[test]
    fn formats_dates_in_local_time() {
        // The only test that reads the time zone.
        // SAFETY: no other thread reads the environment meanwhile.
        unsafe {
            std::env::set_var("TZ", "Europe/Oslo");
            tzset();
        }
        assert_eq!(fmt_date(0), "1970-01-01 01:00");
        assert_eq!(fmt_date(1_767_225_600), "2026-01-01 01:00");
        assert_eq!(fmt_date(837_596_665), "1996-07-17 11:44"); // summer time
    }

    #[test]
    fn a_mistyped_account_is_never_read_as_all_accounts() {
        let wanted = |line: &str| {
            let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
            wanted(&args).map(|w| w.map(str::to_owned)).ok()
        };
        assert_eq!(wanted("--once"), Some(None));
        assert_eq!(wanted("--account 2 --once"), Some(Some("2".into())));
        for bad in [
            "--account",
            "--account --once",
            "--account=2",
            "--accounts 2",
            "--account 1 --account 2",
        ] {
            assert_eq!(wanted(bad), None, "{bad}");
        }
    }

    #[test]
    fn clips_long_names() {
        assert_eq!(clip("Ayşe Yılmaz", 20), "Ayşe Yılmaz");
        assert_eq!(clip("abcdef", 4), "abc…");
    }

    #[test]
    fn escapes_terminal_controls_in_one_line_fields() {
        assert_eq!(term_line("Ayşe Yılmaz\t<a@b.c>"), "Ayşe Yılmaz\t<a@b.c>");
        assert_eq!(term_line("\x1b[2J\x1b[Hhi"), "\\x1b[2J\\x1b[Hhi");
        assert_eq!(
            term_line("\x1b]52;c;ZWNobyBoaQ==\x07"),
            "\\x1b]52;c;ZWNobyBoaQ==\\x07"
        );
        assert_eq!(term_line("a\u{9b}31mb\u{7f}"), "a\\x9b31mb\\x7f");
        assert_eq!(term_line("x\r\nFrom: fake"), "x\\x0d\\x0aFrom: fake");
        assert_eq!(term_line("inv\u{202e}fdp.exe"), "inv\\u{202e}fdp.exe");
        assert_eq!(term_line("\u{2066}a\u{2069}"), "\\u{2066}a\\u{2069}");
    }

    #[test]
    fn keeps_line_breaks_in_bodies() {
        assert_eq!(term_text("Hi,\r\n\tthanks\nBye"), "Hi,\r\n\tthanks\nBye");
        assert_eq!(term_text("pay A\rpay B"), "pay A\\x0dpay B");
        assert_eq!(term_text("a\x1b]0;title\x07\n"), "a\\x1b]0;title\\x07\n");
    }
}
