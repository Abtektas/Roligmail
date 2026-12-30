//! Every command and every `mail://` route reaches the account its ids name,
//! and no other. The two accounts here hold the same Gmail ids and the same
//! row ids on purpose; only their texts differ.

use crate::commands as c;
use crate::dto::{self, ActionName, MailId, RowId, ScopeName, ViewName};
use crate::preferences as p;
use crate::scheme;
use crate::settings::SettingsFile;
use crate::state::{AppState, Service};
use crate::summary::{self, Summaries, Summary};
use crate::translation::{self, Answer, Translations};
use roligmail_core::CoreError;
use roligmail_core::accounts::{AccountNo, InAccount};
use roligmail_core::ai::Maker;
use roligmail_core::blobs::BlobStore;
use roligmail_core::compose::{Draft, DraftId};
use roligmail_core::mime;
use roligmail_core::service::MailService;
use roligmail_core::store::{Flags, MessageMeta, RemoteDraft, Store};
use roligmail_core::summary::Options;
use roligmail_core::translate::Outcome;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use tauri::test::{INVOKE_KEY, MockRuntime, mock_builder, mock_context, noop_assets};
use tauri::{App, Manager, State};

/// A mail in both accounts, and one that only the second has.
const BOTH: u64 = 7;
const ONLY_SECOND: u64 = 9;

fn no(n: u32) -> AccountNo {
    AccountNo::new(n).unwrap()
}

fn mail(n: u32, id: u64) -> MailId {
    InAccount::new(no(n), id)
}

fn row(n: u32, id: i64) -> RowId {
    InAccount::new(no(n), id)
}

fn meta(id: u64, n: u32) -> MessageMeta {
    MessageMeta {
        gm_msgid: id,
        gm_thrid: id,
        uid: id as u32,
        flags: Flags::empty(),
        labels: vec!["\\Inbox".into()],
        internal_date: id as i64,
        size: 1,
        modseq: 1,
        subject: format!("Subject of {n}"),
        from: "a@example.com".into(),
        from_name: None,
        from_email: Some("a@example.com".into()),
        to: vec![],
        cc: vec![],
        message_id: None,
        in_reply_to: None,
        references: vec![],
        bodystructure: None,
    }
}

/// Account `n`, with mail and a kept summary but no network: asking Gmail
/// fails with the number of the account.
fn service(dir: &Path, n: u32) -> Service {
    let folder = no(n).folder(dir);
    let email = format!("user{n}@example.com");
    let svc = MailService::with_connector(&folder, &email, move || async move {
        Err(CoreError::Imap(format!("asked account {n}")))
    })
    .unwrap()
    .with_number(no(n));
    let mut store = Store::open(&svc.db_path()).unwrap();
    let acct = svc.account();
    let all = store.ensure_special_folder(acct, "\\All").unwrap();
    let blobs = BlobStore::new(folder.join("blobs"));
    let ids: &[u64] = if n == 2 {
        &[BOTH, ONLY_SECOND]
    } else {
        &[BOTH]
    };
    for &id in ids {
        store.upsert_messages(acct, all, &[meta(id, n)]).unwrap();
        let raw = format!(
            "From: a@example.com\r\nSubject: s\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/html\r\n\r\n<p>Body of {n}</p><img src=\"https://x.example/{n}.png\">\r\n--b\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=file-of-{n}.pdf\r\n\r\nfile of {n}\r\n--b--\r\n"
        );
        let hash = blobs.put(raw.as_bytes()).unwrap();
        let parsed = mime::parse(raw.as_bytes());
        store
            .store_body(acct, id, &hash, raw.len() as u64, &parsed)
            .unwrap();
    }
    let long = "The board has asked three firms for a price. ".repeat(40);
    let made = svc.summarize_message(
        BOTH,
        &long,
        Options::default(),
        Maker::default(),
        &mut |_| Ok(Outcome::Done(format!("Summary of {n}"))),
    );
    assert!(made.unwrap().is_some());
    svc
}

struct Window {
    app: App<MockRuntime>,
    _dir: tempfile::TempDir,
}

impl Window {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(dir.path().to_path_buf());
        for n in [1, 2] {
            state.install(Arc::new(service(dir.path(), n)));
        }
        let app = mock_builder()
            .manage(state)
            .manage(SettingsFile::open(None))
            .manage(Summaries::default())
            .manage(Translations::default())
            .invoke_handler(tauri::generate_handler![c::add_inline_image])
            .build(mock_context(noop_assets()))
            .unwrap();
        Window { app, _dir: dir }
    }

    fn get<T: Send + Sync + 'static>(&self) -> State<'_, T> {
        self.app.state()
    }

    fn state(&self) -> State<'_, AppState> {
        self.get()
    }

    fn svc(&self, n: u32) -> Arc<Service> {
        self.state().service(no(n)).unwrap()
    }

    /// Saves a draft in account `n`.
    fn draft(&self, n: u32) -> dto::DraftDto {
        let new = Draft {
            to: vec![format!("to{n}@example.com")],
            subject: format!("Draft of {n}"),
            ..Draft::default()
        };
        c::save_draft(self.state(), dto::DraftDto::new(no(n), new)).unwrap()
    }

    fn drafts(&self, n: u32) -> Vec<String> {
        let drafts = self.svc(n).list_drafts().unwrap();
        drafts.into_iter().map(|d| d.subject).collect()
    }
}

/// The other account of the two.
fn other(n: u32) -> u32 {
    3 - n
}

/// Sends a mail that is neither signed nor encrypted.
fn send(w: &Window, id: RowId, rev: i64) -> Result<(RowId, i64), String> {
    let key = crate::smime::Key::default();
    tauri::async_runtime::block_on(c::send(w.state(), w.get(), id, rev, false, None, key))
}

#[test]
fn reading_commands_answer_from_the_account_they_name() {
    let w = Window::new();
    for n in [1, 2] {
        let name = format!("Subject of {n}");
        let list = |unread| {
            c::list_threads(w.state(), Some(no(n)), ViewName::Primary, None, 10, unread).unwrap()
        };
        for rows in [list(None), list(Some(vec![mail(n, BOTH)]))] {
            assert_eq!(rows.len(), n as usize);
            assert!(rows.iter().all(|t| t.subject == name));
            assert!(rows.iter().all(|t| t.thrid.account == no(n)));
        }
        let thread = c::get_thread(w.state(), mail(n, BOTH)).unwrap();
        assert_eq!(
            (thread.thrid, thread.subject),
            (mail(n, BOTH), name.clone())
        );
        assert_eq!(thread.messages[0].msgid, mail(n, BOTH));
        let hits = c::search_local(w.state(), Some(no(n)), "body".into(), 10).unwrap();
        assert_eq!(hits.len(), n as usize);
        assert!(
            hits.iter()
                .all(|h| h.msgid.account == no(n) && h.thrid.account == no(n))
        );
        assert_eq!(c::unread_counts(w.state(), no(n)).unwrap().primary, n);

        let (info, bytes) =
            c::attachment(&w.state(), mail(n, BOTH), attachment_idx(&w, n)).unwrap();
        assert_eq!(info.filename, Some(format!("file-of-{n}.pdf")));
        assert_eq!(bytes, format!("file of {n}").into_bytes());
    }
    assert_eq!(
        serde_json::to_value(c::accounts(w.state())).unwrap(),
        json!([
            { "number": 1, "email": "user1@example.com", "open": true, "labels": true, "sendAs": [], "signature": "" },
            { "number": 2, "email": "user2@example.com", "open": true, "labels": true, "sendAs": [], "signature": "" },
        ])
    );
}

fn attachment_idx(w: &Window, n: u32) -> u32 {
    let parsed = w.svc(n).cached_body(BOTH).unwrap().unwrap();
    let part = parsed.parts.iter().find(|p| p.filename.is_some());
    part.unwrap().idx
}

#[test]
fn an_action_changes_only_its_account() {
    for n in [1, 2] {
        for action in [ActionName::Archive, ActionName::Trash, ActionName::Spam] {
            let w = Window::new();
            let primary = |n| w.svc(n).unread_of(PRIMARY, &[BOTH]).unwrap();
            let token = c::act(w.state(), mail(n, BOTH), ScopeName::Mail, action).unwrap();
            assert!(!token.is_empty() && token.iter().all(|op| op.account == no(n)));
            assert_eq!(primary(n), [0u64; 0], "{action:?} in {n}");
            assert_eq!(primary(other(n)), [BOTH]);
            assert_eq!(w.svc(other(n)).unfinished().unwrap(), []);
            // The other account has an action with the same row id.
            let act = |m| c::act(w.state(), m, ScopeName::Mail, action).unwrap();
            let same = act(mail(other(n), BOTH));
            assert_eq!(same[0].id, token[0].id);
            c::undo(w.state(), token).unwrap();
            assert_eq!(primary(n), [BOTH]);
            assert_eq!(primary(other(n)), [0u64; 0]);
        }
    }
}

#[test]
fn a_label_goes_on_mail_of_its_account_only() {
    let w = Window::new();
    for n in [1, 2] {
        let name = format!("Of {n}");
        let token = c::set_label(w.state(), mail(n, BOTH), name.clone(), true).unwrap();
        assert!(!token.is_empty() && token.iter().all(|op| op.account == no(n)));
        assert_eq!(c::labels(w.state(), no(n)).unwrap(), [name.as_str()]);
        let view = ViewName::Label(name.clone());
        let rows = c::list_threads(w.state(), Some(no(n)), view, None, 10, None).unwrap();
        assert_eq!(rows.len(), 1);
        let shown = c::get_thread(w.state(), mail(n, BOTH)).unwrap();
        assert_eq!(shown.messages[0].labels, [name]);
        if n == 2 {
            c::undo(w.state(), token).unwrap();
            assert!(c::labels(w.state(), no(2)).unwrap().is_empty());
            assert_eq!(c::labels(w.state(), no(1)).unwrap(), ["Of 1"]);
        }
    }
}

const PRIMARY: roligmail_core::store::View =
    roligmail_core::store::View::Inbox(roligmail_core::store::Category::Primary);

#[test]
fn a_mail_is_deleted_forever_only_in_its_account() {
    let w = Window::new();
    for n in [1, 2] {
        let svc = w.svc(n);
        let mut store = Store::open(&svc.db_path()).unwrap();
        let trash = store
            .ensure_special_folder(svc.account(), "\\Trash")
            .unwrap();
        let mut m = meta(20, n);
        m.labels.clear();
        store.upsert_messages(svc.account(), trash, &[m]).unwrap();
    }
    let delete = ActionName::DeleteForever;
    c::act(w.state(), mail(2, 20), ScopeName::Trash, delete).unwrap();
    assert!(c::get_thread(w.state(), mail(2, 20)).is_err());
    assert!(c::get_thread(w.state(), mail(1, 20)).is_ok());
    assert_eq!(w.svc(1).unfinished().unwrap(), []);
    assert_eq!(w.svc(2).unfinished().unwrap().len(), 1);
}

#[test]
fn read_and_star_change_only_their_account() {
    let w = Window::new();
    let flags = |n: u32| {
        let m = w.svc(n).get_message(BOTH).unwrap();
        (
            m.flags.contains(Flags::SEEN),
            m.flags.contains(Flags::FLAGGED),
        )
    };
    c::mark_read(w.state(), mail(2, BOTH)).unwrap();
    assert_eq!((flags(1), flags(2)), ((false, false), (true, false)));
    c::star(w.state(), mail(1, BOTH), true).unwrap();
    assert_eq!((flags(1), flags(2)), ((false, true), (true, false)));
}

#[test]
fn ids_of_two_accounts_in_one_command_are_refused() {
    let w = Window::new();
    let act = |n| c::act(w.state(), mail(n, BOTH), ScopeName::Mail, ActionName::Trash).unwrap();
    let mixed = [act(1), act(2)].concat();
    assert!(c::undo(w.state(), mixed).is_err());
    for n in [1, 2] {
        assert_eq!(w.svc(n).unread_of(PRIMARY, &[BOTH]).unwrap(), [0u64; 0]);
    }
    let keep = Some(vec![mail(1, BOTH)]);
    assert!(c::list_threads(w.state(), Some(no(2)), ViewName::All, None, 10, keep).is_err());
    let cursor = serde_json::from_value(json!({ "lastDate": 9, "thrid": "1-7" })).unwrap();
    assert!(c::list_threads(w.state(), Some(no(2)), ViewName::All, cursor, 10, None).is_err());
}

#[test]
fn an_account_that_is_not_open_is_never_replaced_by_another() {
    let w = Window::new();
    let gone = mail(3, BOTH);
    let trash = ActionName::Trash;
    assert_eq!(
        c::act(w.state(), gone, ScopeName::Mail, trash),
        Err("signed-out".into())
    );
    assert_eq!(send(&w, row(3, 1), 1), Err("signed-out".into()));
    assert!(c::list_drafts(w.state(), no(3)).is_err());
    assert_eq!(w.svc(1).unfinished().unwrap(), []);
    assert_eq!(w.svc(2).unfinished().unwrap(), []);
}

#[test]
fn a_draft_is_kept_and_sent_in_its_account() {
    let w = Window::new();
    let saved = [w.draft(1), w.draft(2)];
    let id = |n: u32| saved[n as usize - 1].id.unwrap();
    assert_eq!(id(1).id, id(2).id, "the same row id");
    for n in [1, 2] {
        assert_eq!(id(n).account, no(n));
        let name = format!("Draft of {n}");
        assert_eq!(w.drafts(n), [name.as_str()]);
        let read = c::get_draft(w.state(), id(n)).unwrap().unwrap();
        assert_eq!(
            (read.account, read.id, read.subject),
            (no(n), Some(id(n)), name.clone())
        );
        let rows = c::list_drafts(w.state(), no(n)).unwrap();
        assert_eq!((rows.len(), rows[0].id), (1, Some(id(n))));
    }

    let (out, _) = send(&w, id(2), 1).unwrap();
    assert_eq!(out.account, no(2));
    assert!(w.drafts(2).is_empty(), "queued");
    assert_eq!(w.drafts(1), ["Draft of 1"]);
    assert_eq!(w.svc(1).unfinished().unwrap(), []);
    // The first account queues one with the same outbox id.
    let (same, _) = send(&w, id(1), 1).unwrap();
    assert_eq!(same.id, out.id);
    assert!(c::cancel_send(w.state(), out).unwrap());
    assert_eq!(w.drafts(2), ["Draft of 2"]);
    assert!(w.drafts(1).is_empty(), "still queued");
}

#[test]
fn a_scheduled_mail_is_listed_and_stopped_in_its_account() {
    let w = Window::new();
    let ids = [1, 2].map(|n| w.draft(n).id.unwrap());
    let at = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64 + 3600;
    let send = |at| {
        let key = crate::smime::Key::default();
        let send = c::send(w.state(), w.get(), ids[1], 1, false, Some(at), key);
        tauri::async_runtime::block_on(send)
    };
    assert!(send(at - 3600).is_err(), "not ahead");
    let (out, _) = send(at).unwrap();
    let rows = |n| {
        let rows = c::list_drafts(w.state(), no(n)).unwrap();
        let row = |r: dto::DraftSummaryDto| (r.id.unwrap(), r.send_at, r.outbox_id);
        rows.into_iter().map(row).collect::<Vec<_>>()
    };
    assert_eq!(rows(1), [(ids[0], None, None)]);
    assert_eq!(rows(2), [(ids[1], Some(at), Some(out))]);
    assert!(c::cancel_send(w.state(), out).unwrap());
    assert_eq!(rows(2), [(ids[1], None, None)]);
}

#[test]
fn a_draft_is_discarded_only_in_its_account() {
    let w = Window::new();
    let (first, second) = (w.draft(1), w.draft(2));
    c::draft_closed(w.state(), second.id.unwrap()).unwrap();
    c::discard_draft(w.state(), second.id.unwrap(), second.rev).unwrap();
    assert!(w.drafts(2).is_empty());
    assert_eq!(w.drafts(1), ["Draft of 1"]);
    // Its id with the other account in the draft is no way in.
    let astray = dto::DraftDto {
        account: no(2),
        ..first
    };
    assert!(c::save_draft(w.state(), astray).is_err());
    assert!(w.drafts(2).is_empty());
}

/// The bytes of `blob` in the files of account `n`.
fn file(w: &Window, n: u32, blob: &str) -> Option<Vec<u8>> {
    let folder = Path::new(&w.svc(n).db_path()).with_file_name("blobs");
    let hash = roligmail_core::blobs::BlobHash(blob.into());
    BlobStore::new(folder).get(&hash).ok()
}

#[test]
fn a_new_mail_moves_to_the_other_account_with_its_files() {
    let w = Window::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "a file").unwrap();
    for (from, to) in [(1, 2), (2, 1)] {
        let files = w.svc(from).attach_files(vec![path.clone()]).unwrap();
        let draft = dto::DraftDto {
            attachments: files.into_iter().map(Into::into).collect(),
            from: Some("alias@example.com".into()),
            ..w.draft(from)
        };
        let saved = c::save_draft(w.state(), draft).unwrap();
        let id = saved.id.unwrap();
        // An older revision, the same account and one that is not open.
        for (rev, to) in [
            (saved.rev - 1, no(to)),
            (saved.rev, no(from)),
            (saved.rev, no(3)),
        ] {
            assert!(c::move_draft(w.state(), id, rev, to).is_err());
            assert_eq!((w.drafts(from).len(), w.drafts(other(from)).len()), (1, 0));
        }

        let moved = c::move_draft(w.state(), id, saved.rev, no(to)).unwrap();
        assert_eq!((moved.account, moved.id.unwrap().account), (no(to), no(to)));
        assert_eq!((moved.subject, moved.to), (saved.subject, saved.to));
        assert_eq!(moved.from, None, "an address of the old account");
        let kept = file(&w, to, &moved.attachments[0].blob);
        assert_eq!(kept.as_deref(), Some(b"a file".as_slice()));
        assert!(w.drafts(from).is_empty());
        assert_eq!(w.drafts(to), [format!("Draft of {from}")]);

        send(&w, moved.id.unwrap(), moved.rev).unwrap();
        assert_eq!(w.svc(from).unfinished().unwrap(), []);
        let queued = w.svc(to).unfinished().unwrap();
        assert_eq!(queued.len(), 1);
        // Out of the way of the other direction.
        let out = c::cancel_send(w.state(), row(to, 1)).unwrap();
        assert!(out);
        c::discard_draft(w.state(), moved.id.unwrap(), moved.rev).unwrap();
    }
}

#[tokio::test]
async fn an_answer_stays_in_the_account_that_got_the_mail() {
    let w = Window::new();
    let reply = c::new_reply(w.state(), mail(1, BOTH), false, 0).await;
    let forward = c::new_forward(w.state(), mail(1, BOTH), 0).await;
    for draft in [reply.unwrap(), forward.unwrap()] {
        let saved = c::save_draft(w.state(), draft).unwrap();
        assert!(c::move_draft(w.state(), saved.id.unwrap(), saved.rev, no(2)).is_err());
    }
    assert_eq!((w.drafts(1).len(), w.drafts(2).len()), (2, 0));
}

#[test]
fn a_draft_of_gmail_opens_from_its_account() {
    let w = Window::new();
    for n in [1, 2] {
        let svc = w.svc(n);
        let remote = RemoteDraft {
            gm_msgid: BOTH,
            gm_thrid: BOTH,
            digest: "d".into(),
        };
        let d = Draft {
            subject: format!("From Gmail {n}"),
            ..Draft::default()
        };
        let mut store = Store::open(&svc.db_path()).unwrap();
        store.import_draft(svc.account(), &d, &remote).unwrap();
        let open = c::draft_of_message(w.state(), mail(n, BOTH))
            .unwrap()
            .unwrap();
        assert_eq!((open.account, open.subject), (no(n), d.subject));
    }
}

#[tokio::test]
async fn an_answer_starts_from_the_account_that_got_the_mail() {
    let w = Window::new();
    for n in [1, 2] {
        let reply = c::new_reply(w.state(), mail(n, BOTH), false, 0)
            .await
            .unwrap();
        let forward = c::new_forward(w.state(), mail(n, BOTH), 0).await.unwrap();
        assert_eq!(forward.attachments[0].name, format!("file-of-{n}.pdf"));
        assert_eq!(forward.forward_of, Some(mail(n, BOTH)));
        for draft in [reply, forward] {
            assert_eq!(draft.account, no(n));
            assert!(draft.html.contains(&format!("Body of {n}")));
            let id = c::save_draft(w.state(), draft).unwrap().id.unwrap();
            assert_eq!(id.account, no(n));
        }
        assert_eq!(w.drafts(n).len(), 2);
    }
}

#[test]
fn files_and_pictures_go_to_the_account_of_the_draft() {
    let w = Window::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "only in the second").unwrap();
    w.state().set_dropped(vec![path.clone()]);
    let paths = vec![path.to_string_lossy().into_owned()];
    let files = c::attach_files(w.state(), no(2), paths).unwrap();

    let png = b"\x89PNG\r\n\x1a\nonly in the second".to_vec();
    let window = tauri::WebviewWindowBuilder::new(&w.app, "main", Default::default())
        .build()
        .unwrap();
    let ask = |account: Option<&str>| {
        let mut headers = tauri::http::HeaderMap::new();
        if let Some(account) = account {
            headers.insert("account", account.parse().unwrap());
        }
        let request = tauri::webview::InvokeRequest {
            cmd: "add_inline_image".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: tauri::ipc::InvokeBody::Raw(png.clone()),
            headers,
            invoke_key: INVOKE_KEY.into(),
        };
        tauri::test::get_ipc_response(&window, request)
    };
    let image = ask(Some("2")).unwrap().deserialize::<dto::AttachmentDto>();
    assert!(ask(None).is_err() && ask(Some("0")).is_err() && ask(Some("3")).is_err());

    for blob in [files[0].blob.clone(), image.unwrap().blob] {
        let kept = |n| file(&w, n, &blob).is_some();
        assert_eq!((kept(1), kept(2)), (false, true));
    }
}

#[test]
fn another_sender_address_belongs_to_one_account() {
    let w = Window::new();
    let of = |n: usize| c::accounts(w.state())[n - 1].send_as.clone();
    let add = |n, address: &str| p::add_send_as(w.state(), no(n), address.into());
    add(2, "Club <info@club.example>").unwrap();
    assert!(add(2, "nobody").is_err());
    assert!(add(2, "Me <user2@example.com>").is_err(), "the account");
    assert_eq!(
        (of(1), of(2)),
        (vec![], vec!["Club <info@club.example>".into()])
    );
    // The same address again only changes its name.
    add(2, "The Club <INFO@club.example>").unwrap();
    assert_eq!(of(2), ["The Club <INFO@club.example>"]);
    p::remove_send_as(w.state(), no(1), "info@club.example".into()).unwrap();
    assert_eq!(of(2).len(), 1);
    p::remove_send_as(w.state(), no(2), "info@club.example".into()).unwrap();
    assert!(of(2).is_empty());
}

#[test]
fn a_signature_belongs_to_one_account() {
    let w = Window::new();
    let of = |n: usize| c::accounts(w.state())[n - 1].signature.clone();
    let set = |html: &str| p::set_signature(w.state(), no(2), html.into());
    set("<p>Ada</p>").unwrap();
    assert!(set(&"a".repeat(20_001)).is_err());
    assert_eq!((of(1), of(2)), (String::new(), "<p>Ada</p>".into()));
    set("").unwrap();
    assert_eq!(of(2), "");
}

#[test]
fn filters_belong_to_one_account() {
    let w = Window::new();
    let filter = serde_json::json!({ "id": 0, "from": "news", "archive": true });
    let filter = serde_json::from_value(filter).unwrap();
    p::save_filter(w.state(), no(2), filter).unwrap();
    assert!(p::save_filter(w.state(), no(2), Default::default()).is_err());
    let of = |n| p::filters(w.state(), no(n)).unwrap();
    assert_eq!((of(1).len(), of(2).len()), (0, 1));
    p::remove_filter(w.state(), no(1), 1).unwrap();
    assert_eq!(of(2)[0].from, "news");
    p::remove_filter(w.state(), no(2), 1).unwrap();
    assert!(of(2).is_empty());
}

#[test]
fn contacts_and_allowed_senders_are_those_of_the_account() {
    let w = Window::new();
    c::allow_sender(w.state(), mail(2, BOTH), "news@example.com".into()).unwrap();
    let allowed = |n| p::allowed_senders(w.state(), no(n)).unwrap();
    assert_eq!((allowed(1).len(), allowed(2).len()), (0, 1));
    p::forget_sender(w.state(), no(1), "news@example.com".into()).unwrap();
    assert_eq!(allowed(2).len(), 1);
    p::forget_sender(w.state(), no(2), "news@example.com".into()).unwrap();
    assert!(allowed(2).is_empty());

    let svc = w.svc(2);
    let mut store = Store::open(&svc.db_path()).unwrap();
    let all = store.ensure_special_folder(svc.account(), "\\All").unwrap();
    let mut sent = meta(30, 2);
    sent.from_email = Some("user2@example.com".into());
    sent.from = "user2@example.com".into();
    sent.labels = vec!["\\Sent".into()];
    sent.to = vec!["zoe@example.com".into()];
    store.upsert_messages(svc.account(), all, &[sent]).unwrap();
    let suggest = |n| c::address_suggestions(w.state(), no(n), "zoe".into()).unwrap();
    assert_eq!((suggest(1).len(), suggest(2).len()), (0, 1));
}

#[tokio::test]
async fn storage_is_counted_for_the_account() {
    let w = Window::new();
    for n in [1, 2] {
        let kept = p::storage(w.state(), no(n)).await.unwrap();
        let kept = serde_json::to_value(kept).unwrap();
        assert_eq!(kept["messages"], n);
    }
}

#[tokio::test]
async fn gmail_is_asked_over_the_connection_of_the_account() {
    let w = Window::new();
    for n in [1, 2] {
        let asked = c::search_server(w.state(), no(n), "x".into(), 5, vec![mail(n, BOTH)]).await;
        let Err(why) = asked else {
            panic!("there is no network")
        };
        assert!(why.contains(&format!("asked account {n}")), "{why}");
        let mixed = vec![mail(other(n), BOTH)];
        let refused = c::search_server(w.state(), no(n), "x".into(), 5, mixed).await;
        assert!(refused.is_err_and(|e| !e.contains("asked")));
    }
}

#[tokio::test]
async fn summaries_and_translations_are_of_the_mail_that_was_named() {
    let w = Window::new();
    let look = |m| summary::summary(w.state(), w.get(), w.get(), m, None);
    let make = |m| summary::summarize(w.state(), w.get(), w.get(), m, "text".into());
    for n in [1, 2] {
        let text = format!("Summary of {n}");
        assert_eq!(make(mail(n, BOTH)).await, Ok(Some(text.clone())));
        assert_eq!(look(mail(n, BOTH)).await, Ok(Summary::Done { text }));
    }
    p::clear_kept(w.state(), no(2), p::Kept::Summaries)
        .await
        .unwrap();
    let text = "Summary of 1".to_owned();
    assert_eq!(look(mail(1, BOTH)).await, Ok(Summary::Done { text }));
    assert_eq!(look(mail(2, BOTH)).await, Ok(Summary::None));
    summary::stop_summary(w.get(), mail(2, BOTH));

    // The language of so short a text is not clear, so nobody is asked.
    let offer = |n| translation::translation_offer(w.state(), w.get(), mail(n, ONLY_SECOND));
    assert_eq!(offer(2).await, Ok(None));
    assert!(offer(1).await.is_err());
    let translate = |n| {
        let show =
            serde_json::from_value(json!({ "plain": false, "images": false, "quotes": false }));
        let mail = mail(n, ONLY_SECOND);
        translation::translate(w.state(), w.get(), w.get(), mail, show.unwrap())
    };
    assert_eq!(translate(2).await, Ok(Answer::Unsupported));
    assert!(translate(1).await.is_err());
    translation::stop_translation(w.get(), mail(2, BOTH));
}

#[test]
fn state_and_sync_are_told_apart() {
    let w = Window::new();
    c::act(w.state(), mail(2, BOTH), ScopeName::Mail, ActionName::Trash).unwrap();
    let pending = |n| c::health(w.state(), no(n)).unwrap().pending_ops;
    assert_eq!((pending(1), pending(2)), (0, 1));
    let actions = |n| c::diagnostics(w.state(), no(n)).unwrap().actions.len();
    assert_eq!((actions(1), actions(2)), (0, 1));
    assert!(c::sync_now(w.state(), no(1)).is_err(), "none runs here");

    c::thread_open(w.state(), Some(mail(2, BOTH)));
    assert_eq!(w.state().open_thread(), Some(mail(2, BOTH)));
}

#[test]
fn a_clicked_notification_opens_the_mail_of_its_account() {
    use crate::notify::Target;
    let w = Window::new();
    let click = |m| {
        w.state().set_target(Target::Thread(m));
        c::take_target(w.state()).unwrap().unwrap()
    };
    let there = mail(2, ONLY_SECOND);
    let opens = dto::Target::Thread {
        account: no(2),
        thrid: there,
    };
    assert_eq!(click(there), opens);
    // The first account has no such mail, and a third is not open.
    let primary = |n| dto::Target::Primary { account: no(n) };
    assert_eq!(click(mail(1, ONLY_SECOND)), primary(1));
    assert_eq!(click(mail(3, BOTH)), primary(3));
    for n in [1, 2] {
        w.state().set_target(Target::Primary(no(n)));
        assert_eq!(c::take_target(w.state()), Ok(Some(primary(n))));
        w.state().set_target(Target::Account(no(n)));
        let alone = dto::Target::Account { account: no(n) };
        assert_eq!(c::take_target(w.state()), Ok(Some(alone)));
    }
}

#[test]
fn a_notification_names_its_account_when_there_are_several() {
    let w = Window::new();
    let name = |state: &AppState, n| crate::notify::shown_address(state, no(n));
    for n in [1, 2] {
        assert_eq!(name(&w.state(), n), Some(format!("user{n}@example.com")));
    }
    assert_eq!(name(&w.state(), 3), None);

    let dir = tempfile::tempdir().unwrap();
    let state = AppState::new(dir.path().to_path_buf());
    state.install(Arc::new(service(dir.path(), 1)));
    assert_eq!(name(&state, 1), None);
}

#[tokio::test]
async fn an_opened_mail_and_its_routes_come_from_one_account() {
    let w = Window::new();
    let get = async |path: String| {
        let uri = format!("mail://localhost/{path}");
        let r = scheme::serve(&w.state(), Maker::default(), &uri, None).await;
        let status = r.status().as_u16();
        (status, String::from_utf8_lossy(r.body()).into_owned())
    };
    for n in [1, 2] {
        let body = c::load_body(w.state(), w.get(), mail(n, BOTH))
            .await
            .unwrap();
        assert_eq!(body.attachments[0].name, format!("file-of-{n}.pdf"));

        // Not shown with images yet.
        assert_eq!(get(format!("remote/{n}-7/0")).await.0, 403);
        let (status, html) = get(format!("msg/{n}-7.html?images=1")).await;
        assert_eq!(status, 200);
        assert!(html.contains(&format!("Body of {n}")));
        assert!(html.contains(&format!("mail://localhost/remote/{n}-7/0")));

        let idx = attachment_idx(&w, n);
        let file = get(format!("att/{n}-7/{idx}")).await;
        assert_eq!(file, (200, format!("file of {n}")));

        let svc = w.svc(n);
        let mut image = svc.add_inline_image(b"\x89PNG\r\n\x1a\n").unwrap();
        image.content_id = Some(format!("pic{n}"));
        let draft = Draft {
            attachments: vec![image],
            ..Draft::default()
        };
        let DraftId(id) = svc.save_draft(draft).unwrap().id;
        assert_eq!(get(format!("draft-cid/{n}-{id}/pic{n}")).await.0, 200);
        let astray = format!("draft-cid/{}-{id}/pic{n}", other(n));
        assert_eq!(get(astray).await.0, 404);
    }
    for path in ["msg/7.html", "att/7/1", "msg/3-7.html", "remote/3-7/0"] {
        assert_eq!(get(path.into()).await.0, 404, "{path}");
    }
}

#[test]
fn what_an_account_would_lose_is_told_for_it_alone() {
    let w = Window::new();
    w.draft(2);
    c::act(w.state(), mail(2, BOTH), ScopeName::Mail, ActionName::Trash).unwrap();
    let unsent = |n| c::unsent(w.state(), no(n)).unwrap();
    assert_eq!(unsent(2).drafts, ["Draft of 2"]);
    assert_eq!(unsent(2).actions, 1);
    assert_eq!((unsent(1).drafts.len(), unsent(1).actions), (0, 0));
}

#[tokio::test]
async fn a_removed_account_is_gone_and_the_other_works_on() {
    use roligmail_core::auth::{MemoryStore, SecretStore};
    for n in [1, 2] {
        let w = Window::new();
        w.draft(1);
        w.draft(2);
        let keys = Arc::new(MemoryStore::default());
        for m in [1, 2] {
            let key = format!("app_password:user{m}@example.com");
            keys.set(&key, "secret").unwrap();
        }
        // A command that is still at work when the removal starts.
        let busy = w.svc(n);
        let db = busy.db_path();
        let there = db.clone();
        let work = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            busy.add_inline_image(b"\x89PNG\r\n\x1a\n").unwrap();
            there.exists()
        });
        w.state().remove(no(n), keys.clone()).await.unwrap();
        assert!(work.await.unwrap(), "it could end first");

        assert!(!db.exists() && !db.with_file_name("blobs").exists());
        let gone = Err("signed-out".to_owned());
        let trash = |m| c::act(w.state(), m, ScopeName::Mail, ActionName::Trash).map(drop);
        assert_eq!(trash(mail(n, BOTH)), gone);
        assert!(c::unsent(w.state(), no(n)).is_err());

        let left = c::accounts(w.state());
        assert_eq!(left.len(), 1);
        assert!(left[0].open && left[0].number == no(other(n)));
        assert_eq!(w.drafts(other(n)), [format!("Draft of {}", other(n))]);
        assert!(trash(mail(other(n), BOTH)).is_ok());
        let kept = |m: u32| keys.get(&format!("app_password:user{m}@example.com"));
        assert_eq!(kept(n).unwrap(), None);
        assert!(kept(other(n)).unwrap().is_some());
    }
}

#[tokio::test]
async fn an_account_that_is_not_open_is_listed_and_can_be_removed() {
    use roligmail_core::auth::MemoryStore;
    let w = Window::new();
    let dir = w.state().data_dir().to_path_buf();
    drop(service(&dir, 3));
    let open = || -> Vec<bool> { c::accounts(w.state()).iter().map(|a| a.open).collect() };
    assert_eq!(open(), [true, true, false]);
    let state = w.state();
    let keys = Arc::new(MemoryStore::default());
    state.remove(no(3), keys.clone()).await.unwrap();
    assert_eq!(open(), [true, true]);
    assert!(state.remove(no(3), keys).await.is_err());
}

/// Every page of all accounts, `size` rows at a time.
fn pages(w: &Window, size: u32, unread: Option<Vec<MailId>>) -> Vec<dto::Thread> {
    let mut all: Vec<dto::Thread> = Vec::new();
    loop {
        let cursor = all.last().map(|t| {
            let last = json!({ "lastDate": t.last_date, "thrid": t.thrid });
            serde_json::from_value(last).unwrap()
        });
        let view = ViewName::Primary;
        let page = c::list_threads(w.state(), None, view, cursor, size, unread.clone()).unwrap();
        let done = page.len() < size as usize;
        all.extend(page);
        if done {
            return all;
        }
    }
}

fn add_mail(w: &Window, n: u32, id: u64, date: i64) {
    let svc = w.svc(n);
    let mut store = Store::open(&svc.db_path()).unwrap();
    let all = store.ensure_special_folder(svc.account(), "\\All").unwrap();
    let mail = MessageMeta {
        internal_date: date,
        ..meta(id, n)
    };
    store.upsert_messages(svc.account(), all, &[mail]).unwrap();
}

#[test]
fn paging_through_all_accounts_shows_every_conversation_once_and_in_order() {
    let w = Window::new();
    w.state().install(Arc::new(service(w._dir.path(), 3)));
    // Equal dates, inside an account and between accounts, and equal ids. The
    // last two ids are negative numbers in the database.
    for n in [1, 2, 3] {
        for (id, date) in [(20, 50), (21, 50), (22, 50), (23, 40 + i64::from(n))] {
            add_mail(&w, n, id, date);
        }
        add_mail(&w, n, u64::MAX, 50);
        add_mail(&w, n, 1 << 63, 50);
    }
    let whole = pages(&w, 1000, None);
    assert_eq!(whole.len(), 3 * 7 + 1);
    let dates: Vec<_> = whole.iter().map(|t| t.last_date).collect();
    assert!(dates.is_sorted_by(|a, b| a >= b), "{dates:?}");
    assert!(whole.iter().all(|t| t.account == t.thrid.account));
    let ids = |rows: Vec<dto::Thread>| -> Vec<_> { rows.into_iter().map(|t| t.thrid).collect() };
    let whole = ids(whole);
    let mut once = whole.clone();
    once.sort_by_key(|i| (i.account, i.id));
    once.dedup();
    assert_eq!(once.len(), whole.len());
    for size in 1..=8 {
        assert_eq!(ids(pages(&w, size, None)), whole, "{size} at a time");
    }
}

#[test]
fn the_unread_filter_keeps_a_conversation_only_in_its_account() {
    let w = Window::new();
    for n in [1, 2] {
        c::mark_read(w.state(), mail(n, BOTH)).unwrap();
    }
    let ids = |keep| -> Vec<_> {
        let rows = pages(&w, 1, Some(keep));
        rows.into_iter().map(|t| t.thrid).collect()
    };
    assert_eq!(ids(vec![]), [mail(2, ONLY_SECOND)]);
    assert_eq!(
        ids(vec![mail(1, BOTH)]),
        [mail(2, ONLY_SECOND), mail(1, BOTH)]
    );
}

#[test]
fn a_row_of_the_common_list_acts_in_its_own_account() {
    for n in [1, 2] {
        let w = Window::new();
        let rows = pages(&w, 10, None);
        let subject = format!("Subject of {n}");
        let mut own = rows.iter().filter(|t| t.subject == subject);
        let row = own.find(|t| t.thrid.id == BOTH).unwrap();
        c::act(w.state(), row.thrid, ScopeName::Mail, ActionName::Trash).unwrap();
        assert_eq!(w.svc(n).unread_of(PRIMARY, &[BOTH]).unwrap(), [0u64; 0]);
        assert_eq!(w.svc(other(n)).unread_of(PRIMARY, &[BOTH]).unwrap(), [BOTH]);
        assert_eq!(w.svc(other(n)).unfinished().unwrap(), []);
    }
}

#[test]
fn a_search_in_all_accounts_names_the_account_of_each_hit() {
    let w = Window::new();
    let search = |q: &str, limit| -> Vec<_> {
        let hits = c::search_local(w.state(), None, q.into(), limit).unwrap();
        assert!(hits.iter().all(|h| h.account == h.thrid.account));
        hits.into_iter().map(|h| h.thrid).collect()
    };
    let hits = search("body", 10);
    assert_eq!(hits.len(), 3);
    // Each account has its turn; the third hit is the other one of account 2.
    assert_eq!(hits[0], mail(1, BOTH));
    assert_eq!([hits[1].account, hits[2].account], [no(2); 2]);
    assert_eq!(search("body", 2), hits[..2]);
    // Nothing to rank by: newest first.
    let by_date = [mail(2, ONLY_SECOND), mail(1, BOTH), mail(2, BOTH)];
    assert_eq!(search("has:attachment", 10), by_date);
}

#[test]
fn an_account_that_cannot_be_read_does_not_hide_the_others() {
    let w = Window::new();
    let break_it = |n| {
        let db = rusqlite::Connection::open(w.svc(n).db_path()).unwrap();
        db.execute_batch(
            "ALTER TABLE threads RENAME TO gone; ALTER TABLE messages RENAME TO gone2",
        )
        .unwrap();
    };
    break_it(1);
    let rows = pages(&w, 10, None);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|t| t.account == no(2)));
    let hits = c::search_local(w.state(), None, "body".into(), 10).unwrap();
    assert_eq!(hits.len(), 2);
    break_it(2);
    assert!(c::list_threads(w.state(), None, ViewName::Primary, None, 10, None).is_err());
}
