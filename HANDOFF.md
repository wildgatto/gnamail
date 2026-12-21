# HANDOFF.md — GnáMail

**Date:** 2026-12-21  
**Phase:** Day 1 — Workspace Scaffold & Purelymail Spike

## Completed
- Cloned repository to `/mnt/ssd/source/gnamail`.
- Reviewed `GnáMail — Architecture & Build Plan.docx` from Google Drive.
- Scaffolded Tauri 2 + React + TypeScript + Tailwind CSS v4 workspace matching the planned directory layout.
- Configured Rust backend dependencies in `src-tauri/Cargo.toml` (`tauri`, `serde`, `serde_json`, `tokio`, `keyring`, `rusqlite` bundled with FTS5 enabled by default, `mail-parser`, `async-imap`, `tokio-rustls`, `rustls`, `webpki-roots`, `futures-util`, `thiserror`).
- Implemented GNOME Keyring credential bridge (`gnamail.purelymail` service, usernames `email` and `app_password`, redacted `Debug`) and live `async-imap` + `tokio-rustls` transport against `imap.purelymail.com:993` in `src-tauri/src/mail/pimalaya_client.rs`.
- Exposed Tauri IPC commands in `src-tauri/src/commands.rs` (registered in `src-tauri/src/lib.rs`): `check_purelymail_credentials`, `list_folders`, `list_envelopes`, `get_cached_messages`, `search_messages`.
- Implemented SQLite WAL + foreign keys schema in `src-tauri/src/db/schema.rs` (`accounts`, `folders` with `uidvalidity`, `messages`, `attachments`, `messages_fts` with insert/update/delete triggers, `sync_queue`, `calendar_events`).
- Implemented typed query & FTS5 search helpers in `src-tauri/src/db/queries.rs` and `src-tauri/src/db/fts.rs`.
- Implemented background tokio sync worker in `src-tauri/src/mail/sync_worker.rs` (checks `UIDVALIDITY`, clears/re-syncs on change, emits `mail:updated` on new mail) and wired it into `src-tauri/src/lib.rs` setup.
- Wired minimal bare React envelope preview in `src/App.tsx` with explicit loading, missing-keyring-credentials, and error states.
- Added placeholder `src-tauri/icons/icon.png` so `tauri::generate_context!()` compiles.
- Implemented Google OAuth2 authorization code + PKCE (SHA-256) flow, ephemeral `http://127.0.0.1:<port>` loopback listener, automatic token expiry/refresh, XOAUTH2 payload builder, and GNOME Keyring storage (`gnamail.gmail` service) in `src-tauri/src/mail/auth_oauth.rs`.
- Extended `src-tauri/src/mail/sync_worker.rs` with `sync_gmail_once` (XOAUTH2 token refresh + account registration) and `archive_gmail_message` (removes `INBOX` label rather than deleting).
- Implemented `ammonia`-based HTML email sanitizer in `src-tauri/src/mail/sanitizer.rs` (strips `script`, `style`, `iframe`, `object`, `embed`, `form`, and event handlers; blocks remote `http://`/`https://` images by default with per-message allow flag).
- Built the 3-pane vertical Outlook-style React + Tailwind UI:
  - `src/components/Sidebar/Sidebar.tsx` (Unified Inbox, folder list with unread counts, bottom Mail/Calendar/Contacts switcher).
  - `src/components/MessageList/MessageList.tsx` (virtualized high-density cards with initials avatar, sender, date, subject, unread dot, search bar).
  - `src/components/ReadingPane/ReadingPane.tsx` (header, Reply/Delete buttons, "Load remote images" banner, sandboxed `<iframe>` matching light/dark mode).
  - `src/App.tsx` wired with global keyboard shortcuts (`j`/`k`, `r`, `Delete`, `/`).
- Verified builds & tests:
  - `npm run build` passes (`tsc && vite build`).
  - `cargo test` in `src-tauri/` passes (7 passed: schema, FTS5, PKCE, token expiry, XOAUTH2, sanitizer dangerous tags, sanitizer remote images).
  - `cargo check` in `src-tauri/` passes (1 deprecation warning for `rustls::ClientConfig::builder`).
- Updated `.gitignore`, `README.md`, and added `AGENTS.md` and `HANDOFF.md`.

## Google Cloud Console Setup (Gmail OAuth2 Local Testing)
1. Go to Google Cloud Console → create/select a project.
2. Enable the **Gmail API** (APIs & Services → Library).
3. Configure the **OAuth consent screen** (External, add your Gmail address as a Test User, add scope `https://mail.google.com/`).
4. Create an **OAuth 2.0 Client ID** of type **Desktop app** (loopback `http://127.0.0.1:<port>` redirects are supported automatically).
5. Export the client ID in your shell before running GnáMail (never commit it):
   ```bash
   export GNAMAIL_GOOGLE_CLIENT_ID="your-client-id.apps.googleusercontent.com"
   ```
6. Tokens are stored exclusively in GNOME Keyring under service `gnamail.gmail` (`email` and `tokens_json`).

## Not Yet Done (Remaining for Day 1 DoD)
1. Store Purelymail `email` and `app_password` in GNOME Keyring under service `gnamail.purelymail` (note: `secret-tool` CLI is not currently installed on this machine).
2. Run `cargo tauri dev` and verify real Purelymail Inbox headers (latest 50) render in the desktop window.

## Environment Snapshot
- `rustc` / `cargo`: `1.100.1`
- `node` / `npm`: `v22.22.1` / `9.2.0`
- `cargo tauri`: `tauri-cli 2.13.0`
- `webkit2gtk-4.1`: `2.52.6`
- `libsecret-1`: `0.21.7`
