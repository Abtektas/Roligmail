# Roligmail

A fast, quiet desktop client for Gmail and Microsoft 365 on macOS and Linux,
written in Rust.

No ads, no clutter: mail is synced into a local SQLite database,
so reading, searching and moving between messages never waits on the network.

> **Status:** early development, used by one person on one Mac. Reading,
> triaging, writing and sending work. Download: [Installing](#installing). What is
> tested, missing and known to be wrong: [Status](#status). What comes next:
> [Open work](docs/roadmap.md#open-work).

## Features

- Gmail over IMAP, with an app password or Google sign-in (OAuth), and
  Microsoft 365 over Microsoft Graph, with Microsoft Entra ID. Background sync
  and a sync health indicator.
- Inbox (Primary and Promotions), Starred, Snoozed, Sent, All Mail, Spam and Trash
  views. The Inbox can show only unread mail.
- Snoozing: a conversation leaves the Inbox and comes back unread, on top, at the
  time you choose. The app has to be running then, or it comes back at the next
  start. Other mail programs show it as archived until then.
- Gmail's labels: a view for each, and putting them on a conversation, taking them
  off and creating new ones, with undo, and renaming and deleting them. The folders
  of Microsoft 365 are listed in the same place: mail can be moved to them, and they
  can be made, renamed and deleted. Both can have a colour, on this computer only.
- Filters, in Settings: new mail in the Inbox gets a label or goes to a folder, is
  archived, marked as read or starred by its sender, recipients, subject or text. A filter
  can start from a mail, and can sort the mail that is in the Inbox already.
- Thread view with sanitised HTML or plain text; remote images blocked until
  allowed, per message or per sender.
- Warning when a link's text and target differ.
- Leaving a mailing list with a button over its mail, if the mail says how: with one
  request, on a page of the sender, or by a mail.
- Invitations to a meeting: the mail shows when and where it is, in your time zone, and
  you accept, decline or say maybe with one click. Roligmail has no calendar of its own.
- Open and save attachments, with a warning for executable files.
- Search on this Mac with highlighting, and the search of the mail server.
- Archive, delete, spam, restore, delete forever, read/unread and stars, with
  undo.
- Write, reply and forward with formatting, tables, attachments and inline images; undo
  a send for 5 to 30 seconds, or choose the time it goes out (the app has to be
  running then). Send from your other addresses at Gmail, with a signature for each
  account. Drafts sync with the mail server.
- Saved texts: what you write often goes into a mail with one click.
- A question before a mail goes out that speaks of an attachment and has none (in
  English, Norwegian and Turkish), or that has no subject.
- S/MIME: signatures are checked, and on Linux encrypted mail is read and
  written with a smart card, over a PKCS#11 library such as the one of OpenSC.
- Notifications for new mail, a menu bar icon with the unread count, and start
  at login.
- Keyboard navigation in lists (`j`/`k`, arrows, Enter).
- Several conversations at once: picked with a click on the picture of the sender, with
  ⌘ or Ctrl, with Shift for a range, or with `x`, then archived, deleted, labelled,
  moved or snoozed together, with one undo.
- Translation of a mail on the computer itself: on the Mac with the translator of
  macOS 26 or later, on Linux with a [local model](#translation-and-summaries).
  The text is never sent anywhere.
- A summary in one or two sentences over a longer mail in English, Norwegian or
  Turkish, made with Apple Intelligence or, on Linux, with the local model. It can
  be wrong, and can be turned off.
- Settings with every option in one place.
- One-click updates in released versions, signed by the maintainer, see
  [Updates](#updates).
- A list of commands (⇧⌘P), your own programs and Apple Shortcuts as commands,
  and your own colours: [docs/customising.md](docs/customising.md).
- `mailctl`, a command-line interface to the core.
- `roligmail-mcp`, a read-only MCP server, so Claude can search and read the
  synced mail.

## Status

As of 2026-12-30. This list is kept by hand; correct it when something changes.
Planned features and jobs to pick up are in the roadmap, under
[Open work](docs/roadmap.md#open-work).

### Tested

| What | How |
|---|---|
| Core, app and window code | Automated tests with made-up mail, in CI on every pull request. Tests that need WebKit, the Keychain or a real account are run by hand |
| Sync, search, reading | In use with a real mailbox of about 50,000 mails |
| Archive, delete, spam, undo | By hand on a real account, when they were built |
| Stars | By hand on a real account on 2026-12-25: set and removed in the list and in an open mail, and undone; Gmail had each change |
| Labels, filters, tables | By hand on a real Gmail account with a build of 2026-12-30: creating, adding, removing, undoing, renaming, colouring and deleting a label, filters and sorting the Inbox with one, a table in a mail and a large picture pasted into one |
| Signature, saved texts, the questions before sending, a filter on the text of a mail, archiving several mails with undo, snoozing a mail | By hand on a real Gmail account with a build of 2026-12-30 |
| Sending, with undo | By hand on a real account: undo when it was built (2026-12-14); a mail to the own address with an undo time of 30 seconds, from the installed app, on 2026-12-24 |
| Forwarding | One mail with 4 inline images and a file, to the own address, on 2026-12-25: all arrived unchanged, with the colours and layout of the original. See the known problems |
| Uploading, replacing and removing a draft | Once on a real account. The later fixes have automated tests only |
| Sign-in with an app password | Real account, also after a restart |
| Notifications | Real account, before the app was renamed. Not since |
| Open at login | After a restart of the Mac on 2026-12-25: the app opened by itself and synced; mails and drafts were intact |
| Translation | Turkish and Norwegian to English in the built app |
| MCP server while the app is syncing | About 850 calls on a real mailbox during a full sync of 37 seconds, on 2026-12-25: no errors |
| Summaries | 45 real mails: 40 had the right sender and main point, 5 had a wrong fact |
| Linux | The built app on Ubuntu 24.04 (X11) with made-up mail, on 2026-12-25: reading a hostile mail without a request to its server, saving a draft on quit, a notification and a click on it, open at login, dark theme; the sign-in store with GNOME Keyring |
| Translations and summaries on Linux | With made-up mail only, on 2026-12-29: seven models with 9 mails in English, Norwegian and Turkish, see [F6](docs/f6-local-llm.md#models-tried-on-linux); the built app on Ubuntu 24.04 with `gemma4:e2b`: installing llama.cpp and the model, the test, a summary and a translation, a restart, a crash, cancelling and deleting; with Ollama, the version before that |
| S/MIME | Automated tests on Linux with a card made of software (SoftHSM), against OpenSSL in both directions: encryption with AES (CBC, GCM) and 3DES, RSA keys, signatures that are good, changed or of someone else. The built app on Ubuntu 24.04 opened an encrypted mail with that card and its PIN on 2026-12-25 |

### Not tested

- Microsoft 365 with a real account: everything about it ran against a made-up
  server only. How long the first sync of a large mailbox takes is not known.
- S/MIME with a real card, a reader or the library of OpenSC, a reader with its
  own keys for the PIN, and mail from or to Outlook.
- Linux: sign-in, sync and sending with a real account, attachments, Wayland, a
  tray in GNOME or KDE, KWallet, waking from sleep, an ARM computer, and other
  distributions than Ubuntu 24.04. The AppImage started in a virtual screen on
  Ubuntu 24.04 up to the sign-in; notifications, links and files opened from it
  were not tried, nor was a desktop of another distribution.
- Translations and summaries on Linux with mails of other people, with a graphics
  card, and on a computer with little memory. Installing the model on an ARM
  computer, and into an Ollama that the user installed.
- Several accounts: no second real account was tried yet, nor the Keychain with
  two. Adding, switching and removing an account, choosing the sender of a new
  mail, the account in a notification, the settings of each account, and the
  common lists and search under "All accounts", and the accounts in the MCP server
  and `mailctl`, have automated tests with made-up mail only.
- The built Mac app since the work on Linux and Microsoft 365: on macOS the
  automated tests ran, and the app of release 0.1.0 started.
- Whether the fix for quiet Gmail connections stops the dropped connections seen
  on one network. The log would say `IDLE connection failed`.
- VoiceOver by ear, and the window's place with an external display.
- A star set in Gmail that shows up here.
- Labels with letters such as ş or å in the name, with a real account. The tests ran
  against a made-up server.
- Sending at a chosen time, with a real account.
- With a real account: a snoozed mail that comes back, a time to snooze until that is
  picked by hand, and "Stop snoozing".
- Invitations: files that Outlook, Google Calendar or others really send, and whether
  their calendars take the answer. An answer stays marked after a restart at Gmail
  only, not at Microsoft 365.
- Actions on many conversations at once other than archiving, with a real account.
- Sending from another address of an account, with one that Gmail knows and one
  that it does not.
- Moving mail to a folder of Microsoft 365, and making, renaming and deleting
  folders there, with a real account.
- Filters at Microsoft 365, with a real account.
- Mails and drafts of more than 3 MB at Microsoft 365, whose large attachments
  go up one by one, with a real account.
- Sending after a sign-in with an app password.
- Making a large pasted picture smaller, in the built app.
- A table in a mail, as Gmail and Outlook show it.
- Leaving a real mailing list.
- The signature under a mail, as Gmail and Outlook show it.
- Dropping a file on the composer, and "Sign in again" with a real account.
- Editing a synced draft on a phone.
- An Apple Shortcut as a command.
- Notifications since the app was renamed, and waking after a long sleep.
- Updates: checking, downloading and replacing have automated tests, and the Linux
  app found a newer version on a local test server on 2026-12-25. No installed Mac
  app has replaced itself yet: 0.2.0 is the first release that 0.1.0 can update to.
- Another person's Mac or account, an Intel Mac, and macOS versions other than
  the developer's.

### Missing

- A notarised download for the Mac: macOS blocks the first start. Nor is there one
  for Macs with an Intel chip.
- Microsoft 365: signed or encrypted mails of more than 3 MB, with their
  attachments, do not go out. New mail is looked for every 20 seconds. Shared
  mailboxes, and an app registration that every organisation can use.
- S/MIME: cards with elliptic-curve keys, certificates from a company directory,
  a check whether a certificate was revoked, smart cards on macOS, and search in
  encrypted mail. What was decrypted stays in memory only, so the card is needed
  again after a restart.
- Filters work only while Roligmail runs. One that looks at the text of a mail works
  once the text is downloaded, so the mail can be announced before it is archived.
  Those of Gmail and Outlook are not shown. The colours
  that labels have in Gmail are not shown.
- Microsoft 365: sending from another address of the same account.
- The window in other languages than English.
- Windows, and Linux packages other than the `.deb` and an AppImage.
- New versions of the llama.cpp that Roligmail installed come only with a new version
  of Roligmail, and after a click in Settings.
- A one-week trial without Gmail in the browser, the exit criterion of F4 in the
  [roadmap](docs/roadmap.md).
- An independent security review. The results of one automated scan were checked
  by hand, by the developer only. Please report problems as
  [SECURITY.md](SECURITY.md) says.

### Known problems

- A crash, a force quit or a power cut can lose the last 2 seconds of typing. A
  normal quit saves them first.
- A forwarded or quoted mail can look simpler than the original: styles from its
  `<style>` elements and background pictures from other servers are left out, and
  without its background picture a mail also loses its colours. In 10 of 1,184
  real mails a few words, such as the label of a button, became hard to read.
- A mail with colours of its own is always shown light, also in the dark theme and
  if it has dark colours too.
- The draft of an encrypted mail is kept on this computer only, but not encrypted.
  If its draft was synced before "Encrypt" was chosen, that copy goes to the
  Trash of the mail server.
- Microsoft 365: the mail server cannot search for words that only Gmail knows, such
  as `label:` or `older_than:`. The window says so.
- Mail texts are downloaded in the background up to 2 GB a day for each account, so
  a larger mailbox needs more than one day until all of it can be searched here.
- If Roligmail is also in the macOS list of apps to open at login, for example
  through the Dock menu, its window opens at login.
- Seen once and not explained: on 2026-12-25 the app closed about 50 seconds after
  the first start of a new version, without a crash report. It may have been a
  normal quit.
- Every replaced version of a synced draft stays in Gmail's Trash for 30 days.
- The notice that a quoted mail can hold text you did not see also appears for
  harmless mail, such as a newsletter with a hidden preview line. It does not
  come back when a saved draft is opened again.
- A summary leaves out text over a background picture, so it can be incomplete.
- "Delete forever" also deletes the mail's file on this Mac, at the next sync.
  A file that you attached to a draft goes about a day after the draft was sent
  or deleted; copies left by versions before 2026-12-25 stay. `mail.db.bak` can
  still hold the subject and first words of a mail that was deleted later.
- The MCP server warns when the body it gives has words that the HTML does not
  have or hides. It knows the usual ways to hide text, not all of them: tiny
  letters and letters in the colour of the background are not noticed.
- A newer version upgrades the database, and older versions cannot open it then.
  Roligmail keeps a copy from before the upgrade as `mail.db.bak`.

## Design

- One Rust `core` crate with no UI dependency; a Tauri v2 app on top.
- Gmail over IMAP (`[Gmail]/All Mail` only), keyed by `X-GM-MSGID`, threads
  by `X-GM-THRID`, labels by `X-GM-LABELS`.
- SQLite (WAL) with FTS5 full-text search, including Turkish-aware
  normalisation.
- Raw messages stored zstd-compressed in a content-addressed blob store.
- App password, or OAuth 2.0 installed-app flow with PKCE; the password or the
  refresh token lives in the macOS Keychain, never on disk in plain text.

Details: [design document](docs/2026-12-10-gmail-client-design.md),
[roadmap](docs/roadmap.md), [spike results](docs/spike-results.md).

## Installing

Take the file for your system from the
[newest release](https://github.com/Abtektas/Roligmail/releases/latest).

**Mac with an Apple chip.** Open `Roligmail-macos-arm64.zip`, move Roligmail to the
Applications folder and open it. macOS blocks it, because it is not notarised by
Apple: choose **Open Anyway** in System Settings → Privacy & Security.

**Ubuntu 24.04 or later, Debian 13 or later (amd64).**

```sh
sudo apt install ./Roligmail_*_amd64.deb
```

**Other Linux with glibc 2.35 or later (x86-64), for example Fedora, openSUSE,
Arch and Debian 12.** From the first release after 0.2.0 there is an AppImage.
Make it executable and start it:

```sh
chmod +x Roligmail_*_amd64.AppImage
./Roligmail_*_amd64.AppImage
```

It brings WebKit along. It needs FUSE, which most desktops have; without it, set
`APPIMAGE_EXTRACT_AND_RUN=1`.

## Signing in

**With an app password.** This is the short way and needs no Google Cloud
project.

1. Turn on 2-Step Verification for your Google account, if it is off.
2. Create an app password at <https://myaccount.google.com/apppasswords>.
3. Enter your Gmail address and the 16 letters in Roligmail.

Google does not offer app passwords for every account; a work or school
account may not have them. An app password opens the whole mailbox, so treat it
like a password. Roligmail checks it with Gmail and then keeps it in the macOS
Keychain. You can revoke it on the same page at any time; changing your Google
password revokes it too. Roligmail then asks for a new one. Your normal Google
password does not work; Roligmail does not even send what is not 16 lowercase
letters.

**With Google.** This needs your own Google Cloud OAuth client; see
[docs/setup-gcp.md](docs/setup-gcp.md). The button appears when
`~/.config/mailclient/client_secret.json` exists.

**With Microsoft 365.** This needs an app registration in Microsoft Entra ID,
which the administrator of the organisation may have to make or approve:

1. Entra admin centre → App registrations → New registration. Choose the
   accounts that may sign in.
2. Under Authentication, add the platform "Mobile and desktop applications" with
   the redirect URI `http://localhost`.
3. Under API permissions, add the delegated permissions `Mail.ReadWrite`,
   `Mail.Send`, `User.Read` and `offline_access` of Microsoft Graph.
4. In Roligmail, choose "Use Microsoft 365" and enter the application (client)
   ID and, for a registration of one organisation, the tenant ID.

There is no client secret, and none of the ids is one. Archive moves a mail to
the Archive folder.

**More accounts.** Settings → Accounts adds and removes them; the sidebar switches
between them. "All accounts" shows the mail of all in one list, and the search then
covers all of them. Removing an account deletes its mail from this Mac, not from Gmail.

## Building

```sh
cargo test --workspace
(cd apps/desktop && npm ci && npm test)
sh scripts/build-app.sh   # signed Roligmail.app; needs a code-signing identity
```

### Signing

`scripts/build-app.sh` puts the app in `target/release/bundle/macos/`. Run it
from `/Applications`: "Open at login" remembers where the app is.

Local builds are signed with one stable identity and are not notarised, because
they are not distributed. An ad-hoc signature changes with every build, so
macOS may treat a rebuild as another app and ask again for notification and
Keychain access. In the [spike](docs/spike-results.md), an ad-hoc build also
got a wrong answer to its permission request.

The script uses `$ROLIGMAIL_SIGNING_IDENTITY` if it is set, else the first valid
"Apple Development" certificate in your keychain. A free one, created in Xcode,
is enough.

### Linux

What to install first is in [CONTRIBUTING.md](CONTRIBUTING.md#requirements).

```sh
(cd apps/desktop && npm ci && npm run tauri build -- --bundles deb)
```

`sh scripts/appimage.sh` makes an AppImage of the current commit in
`target/appimage/`. It needs Docker, because it builds in an older Ubuntu so that
the result also runs on older systems.

For encrypted mail install OpenSC (`opensc`). Roligmail finds its library by
itself; another PKCS#11 library is chosen in Settings, Encryption.

#### Translation and summaries

Both are optional and need a language model on this computer. Roligmail asks once
whether to install one and says what comes: the recommended Gemma 4 E2B (3.5 GB) and
[llama.cpp](https://github.com/ggml-org/llama.cpp), which runs it (33 MB). They go into
a folder of Roligmail, without an administrator. After that Roligmail shows a test with
a made-up mail.

- After a no, the same is in Settings → Translation or Summaries: install, try, delete.
- With an [Ollama](https://ollama.com) of your own, choose any of its models there.
  While it runs, Roligmail offers to install the model in it, and no llama.cpp.

Roligmail asks only this computer, and never a model that Ollama runs in its cloud.
Which models were tried, and how fast they are without a graphics card:
[F6](docs/f6-local-llm.md#models-tried-on-linux).

#### Sign-in and data

The sign-in is kept by the Secret Service: GNOME Keyring, KWallet or another
program that offers it. Mail data lives in `~/.local/share/mailclient/`, logs in
`~/.local/state/Roligmail/`. Closing the window leaves Roligmail running, as on
macOS; start it again to see the window, or press Ctrl+Q to quit.

## Updates

A released version asks GitHub once a day for a newer one and offers it over the
mail list; Settings → General can turn that off or look at once. On macOS one
click downloads it, checks it, saves open drafts and restarts Roligmail. On Linux
the click opens the download page. The request holds nothing about you or your
mail.

Each release has a list of its files, signed with a key that only the maintainer
has. Roligmail accepts nothing else, and never an older version. The maintainer
makes a release with [`scripts/release.sh`](scripts/release.sh).

An app that you built yourself does not look for updates.

Until there is a Developer ID certificate, releases are signed without one. macOS
then blocks the first start of a download, and may ask again for Keychain and
notification access after each update.

## Notifications

Roligmail notifies about new unread mail in Primary.

- They work only in the built app bundle. Under `tauri dev` they are off.
- macOS asks for permission once and remembers the answer. To change it later,
  use System Settings → Notifications → Roligmail.
- With the macOS setting "Show previews: Never", a banner shows only the app
  name. What a locked screen shows is also decided in System Settings.
- To keep sender and subject out of notifications whatever macOS does, turn off
  "Show sender and subject" in the menu bar menu.

## Trying it: `mailctl`

The core can also be driven by a small CLI.
Talking to a real account needs your own Google Cloud OAuth client
("Desktop app" type); see [docs/setup-gcp.md](docs/setup-gcp.md).

```sh
cargo run -p mailctl -- login --client ~/.config/mailclient/client_secret.json
cargo run -p mailctl -- sync            # keeps syncing; Ctrl-C to stop
cargo run -p mailctl -- list --view inbox --limit 20
cargo run -p mailctl -- show <thread-id>
cargo run -p mailctl -- search istanbul
cargo run -p mailctl -- health
cargo run -p mailctl -- accounts        # the number and address of each account
```

With several accounts, a command covers all of them; `--account <number or address>`
picks one. A thread id starts with the number of its account, such as `2-1234`.
`login` with a new address adds an account.

The refresh token or app password is kept in the macOS Keychain (service
`mailclient`). `mailctl` also uses the sign-in made in the app.
Mail data lives in `~/Library/Application Support/mailclient/`. Neither is
ever part of this repository.

## MCP server

`roligmail-mcp` gives an MCP client three read-only tools: `search_mail`,
`read_thread` and `list_attachments`. It opens the database the app has synced,
read-only, and never writes, sends or uses the network. It covers every account
of the app. Tools, limits and the
threat model are in [docs/f5-mcp.md](docs/f5-mcp.md).

Mail you let a model read is sent to that model's provider, and a mail can try
to steer the model. Keep any tool that can send data out behind confirmation.

1. Sign in and sync with the app (or `mailctl`).
2. Build the server:

   ```sh
   cargo build --release -p roligmail-mcp
   ```

3. Register it with your client. For Claude Code, from the repository root:

   ```sh
   claude mcp add roligmail -- "$PWD/target/release/roligmail-mcp"
   ```

   For Claude Desktop, add this to `claude_desktop_config.json` with the full
   path to the binary, then restart the app:

   ```json
   { "mcpServers": { "roligmail": { "command": "/path/to/target/release/roligmail-mcp" } } }
   ```

Set `MAILCLIENT_DATA_DIR` if the data is not in
`~/Library/Application Support/mailclient`. After updating Roligmail, rebuild the
server: it refuses a database with another schema version.

## License

MIT OR Apache-2.0: licensed under either the [MIT license](LICENSE-MIT) or the
[Apache License 2.0](LICENSE-APACHE), at your option.
