//! The binary on made-up mail of two accounts. Nothing here signs in or uses
//! the network.

use roligmail_core::accounts::AccountNo;
use roligmail_core::blobs::BlobStore;
use roligmail_core::mime;
use roligmail_core::store::{Flags, MessageMeta, Store};
use std::path::Path;
use std::process::{Command, Output};

/// Thread 1 with message 1, in both accounts on purpose.
fn account(data: &Path, number: u32, name: &str) {
    let dir = AccountNo::new(number).unwrap().folder(data);
    std::fs::create_dir_all(&dir).unwrap();
    let mut store = Store::open(&dir.join("mail.db")).unwrap();
    let acct = store
        .ensure_account(&format!("{name}@example.test"))
        .unwrap();
    store.kv_set("sign_in", "app_password").unwrap();
    let all = store.ensure_special_folder(acct, "\\All").unwrap();
    let mail = MessageMeta {
        gm_msgid: 1,
        gm_thrid: 1,
        uid: 1,
        flags: Flags::empty(),
        labels: Vec::new(),
        internal_date: 1_767_000_000 + i64::from(number),
        size: 100,
        modseq: 1,
        subject: format!("{name} invoice"),
        from: "Ann <ann@example.test>".into(),
        from_name: Some("Ann".into()),
        from_email: Some("ann@example.test".into()),
        to: vec![format!("{name}@example.test")],
        cc: Vec::new(),
        message_id: None,
        in_reply_to: None,
        references: Vec::new(),
        bodystructure: None,
    };
    store.upsert_messages(acct, all, &[mail]).unwrap();
    let raw = format!("Content-Type: text/plain\r\n\r\nThe {name} body");
    let hash = BlobStore::new(dir.join("blobs")).put(raw.as_bytes());
    let parsed = mime::parse(raw.as_bytes());
    store
        .store_body(acct, 1, &hash.unwrap(), raw.len() as u64, &parsed)
        .unwrap();
}

fn two_accounts() -> tempfile::TempDir {
    let data = tempfile::tempdir().unwrap();
    account(data.path(), 1, "home");
    account(data.path(), 2, "work");
    data
}

fn mailctl(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mailctl"))
        .env("MAILCLIENT_DATA_DIR", data)
        .args(args)
        .output()
        .unwrap()
}

/// What a command that has to work prints.
fn printed(data: &Path, args: &[&str]) -> String {
    let out = mailctl(data, args);
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn lists_and_searches_every_account_or_the_one_named() {
    let data = two_accounts();
    let data = data.path();
    assert_eq!(
        printed(data, &["accounts"]),
        "1  home@example.test\n2  work@example.test\n"
    );
    for (command, both, one) in [
        (["list", "--view", "all"], "9", "9"),
        // As many as there are, so that it does not ask the mail server.
        (["search", "invoice", "--limit"], "2", "1"),
    ] {
        let run = |limit: &str, more: &[&str]| {
            let mut args = command.to_vec();
            if command[0] == "search" {
                args.push(limit);
            }
            args.extend(more);
            printed(data, &args)
        };
        let all = run(both, &[]);
        assert_eq!(all.lines().count(), 2, "{all}");
        for (id, subject) in [(" 1-1 ", "home invoice"), (" 2-1 ", "work invoice")] {
            let line = all.lines().find(|l| l.contains(id)).unwrap();
            assert!(line.contains(subject), "{line}");
        }
        for account in ["2", "Work@example.test"] {
            let work = run(one, &["--account", account]);
            assert_eq!(work.lines().count(), 1, "{work}");
            assert!(work.contains(" 2-1 ") && work.contains("work invoice"));
        }
    }
    let newest = printed(data, &["list", "--view", "all", "--limit", "1"]);
    assert!(newest.contains(" 2-1 "), "{newest}");
}

#[test]
fn an_id_opens_the_mail_of_its_own_account() {
    let data = two_accounts();
    let data = data.path();
    assert!(printed(data, &["show", "1-1"]).contains("The home body"));
    assert!(printed(data, &["show", "2-1"]).contains("The work body"));
    // Nothing says which account a bare number is of.
    for args in [&["show", "1"][..], &["show", "1", "--account", "2"]] {
        let out = mailctl(data, args);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
    }
    assert_eq!(mailctl(data, &["show", "3-1"]).status.code(), Some(1));
}

#[test]
fn an_unknown_account_changes_nothing() {
    let data = two_accounts();
    let data = data.path();
    for command in ["list", "sync", "health"] {
        let out = mailctl(data, &[command, "--account", "3"]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
        let out = mailctl(data, &[command, "--account"]);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
    }
    assert!(!data.join("accounts/3").exists());
}

#[test]
fn an_account_that_fails_does_not_hide_the_other() {
    let data = two_accounts();
    let data = data.path();
    std::fs::write(
        data.join("mail.db"),
        "not a database, but long enough".repeat(200),
    )
    .unwrap();
    let out = mailctl(data, &["list", "--view", "all"]);
    let (rows, errors) = (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    );
    assert!(rows.contains(" 2-1 "), "{rows}");
    assert!(errors.starts_with("[1] error: "), "{errors}");
    assert_eq!(out.status.code(), Some(1));
    assert!(printed(data, &["health", "--account", "2"]).contains("last sync:      never"));
}

#[test]
fn one_account_needs_no_name() {
    let data = tempfile::tempdir().unwrap();
    account(data.path(), 1, "home");
    let health = printed(data.path(), &["health"]);
    assert!(health.starts_with("last sync:"), "{health}");

    let empty = tempfile::tempdir().unwrap();
    let out = mailctl(empty.path(), &["list"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!empty.path().join("mail.db").exists());
}
