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
- Wired SQLite + FTS5 cache and background sync worker directly into the 3-pane UI:
  - `src-tauri/src/mail/pimalaya_client.rs`: extended `EnvelopeSummary` with `message_id` and `to_addr`; added `connect_and_login`, `fetch_folders_on_session`, and `fetch_envelopes_on_session` to reuse a single IMAP session per sync pass.
  - `src-tauri/src/db/queries.rs`: persisted `message_id`/`to_addr`, added `refresh_folder_counts`, `list_cached_folders`, and `get_unified_inbox_messages`.
  - `src-tauri/src/db/fts.rs`: added `sanitize_fts_query` to quote user terms and prevent FTS5 syntax errors on special characters.
  - `src-tauri/src/commands.rs` / `lib.rs`: exposed `list_cached_folders`, `get_unified_inbox_messages`, and `trigger_sync`.
  - `src/App.tsx` & `src/components/MessageList/MessageList.tsx`: reads strictly from SQLite cache, reloads on folder change and `mail:updated` event, debounces FTS5 search (200ms), keys rows by SQLite `id`, and renders `snippet`.
- Implemented on-demand MIME body fetching, SQLite body caching, and `ammonia` sanitization in `ReadingPane`:
  - `src-tauri/src/mail/pimalaya_client.rs`: added `fetch_message_body` (`UID FETCH <uid> (BODY.PEEK[])`) and `parse_rfc5322_body` extracting `body_text`, `body_html`, 160-char normalized `snippet`, `message_id`, `to_addr`, and `AttachmentMeta`.
  - `src-tauri/src/db/queries.rs`: added `get_message_by_id`, `save_message_body` (updates `messages` triggering `messages_au` FTS5 indexing + replaces `attachments`), and `list_message_attachments`.
  - `src-tauri/src/commands.rs` / `lib.rs`: exposed `get_message_body(message_id, allow_remote_images)` returning `MessageBodyResponse` with `ammonia`-sanitized HTML.
  - `src/components/ReadingPane/ReadingPane.tsx`: resets `allowRemoteImages` per message, handles loading/error/stale cancellation, renders sanitized HTML in a sandboxed iframe (with escaped `<pre>` plain-text fallback), shows remote-image banner only when blocked, and renders attachment chips.
- Wired Gmail OAuth2 + PKCE into Tauri IPC, hardened loopback listener, and tightened CSP:
  - `src-tauri/src/mail/auth_oauth.rs`: added 180s `tokio::time::timeout` in `listen_for_auth_code`, optional `GNAMAIL_GOOGLE_CLIENT_SECRET` support in token exchange/refresh, `fetch_google_email` via OpenID Connect userinfo, and `has_gmail_credentials`.
  - `src-tauri/src/commands.rs` / `lib.rs`: exposed `check_gmail_credentials` and `start_gmail_oauth` (opens default browser via `xdg-open`).
  - `src-tauri/src/mail/pimalaya_client.rs` & `sync_worker.rs`: added `connect_xoauth2` using `async_imap::Authenticator` and wired `sync_gmail_once` to sync Gmail folders/envelopes over a single reused IMAP session.
  - `src-tauri/tauri.conf.json`: replaced `"csp": null` with a restrictive CSP compatible with Vite/Tauri and sandboxed `srcDoc` iframes.
  - `src/components/Sidebar/Sidebar.tsx` & `src/App.tsx`: added Purelymail/Gmail connection status, "Connect Gmail" button, and multi-account folder grouping.
- Fixed 5 multi-account and UI wiring bugs:
  - `src-tauri/src/mail/pimalaya_client.rs`: added `fetch_message_body_on_session`, skipped `NameAttribute::NoSelect` mailboxes in `fetch_folders_on_session`, and updated `infer_folder_role` for Gmail folders (`[gmail]/sent mail`, `[gmail]/drafts`, `[gmail]/trash`, `[gmail]/spam`, `[gmail]/all mail`).
  - `src-tauri/src/commands.rs`: branched `get_message_body` on `account_provider` (`"purelymail"` vs `"gmail"` XOAUTH2) and updated `trigger_sync` to run both `sync_once` and `sync_gmail_once`.
  - `src-tauri/src/mail/sync_worker.rs`: deduplicated the shared folder-sync loop into `sync_session_folders`.
  - `src-tauri/src/db/queries.rs` & `src/types/mail.ts`: joined `accounts` in `list_cached_folders` to return `account_email` and `account_provider`.
  - `src/App.tsx` & `src/components/Sidebar/Sidebar.tsx`: changed `selectedFolder` to `"UNIFIED_INBOX" | number` (SQLite `folder.id`), rendered `account_email` with provider badge instead of `Account #id`, and simplified the `mail:updated` listener to call `loadFolders()` only (avoiding double-fetching).
  - `src/components/ReadingPane/ReadingPane.tsx`: replaced `allowRemoteImages` state with `allowedForMessageId` derived state to eliminate the 1-render consent race when switching messages.
- Verified builds & tests:
  - `npm run build` passes (`tsc && vite build`).
  - `cargo test` in `src-tauri/` passes (13 passed, 0 failed — includes Gmail `infer_folder_role` and `list_cached_folders` account metadata tests).
  - `cargo check` in `src-tauri/` passes (1 deprecation warning for `rustls::crypto::ring::default_provider`).
- Prepared cross-platform builds & packaging (Fedora `.rpm`, CachyOS/Arch `PKGBUILD`, AppImage, macOS `.dmg`):
  - `src-tauri/Cargo.toml`: target-specific `keyring` dependencies (`sync-secret-service` + `vendored` on Linux, `apple-native` on macOS).
  - `src-tauri/src/commands.rs`: added `open_external_url` (`open` on macOS, `xdg-open` on Linux) and `save_purelymail_credentials` command triggering `sync_worker::sync_once`.
  - `src-tauri/src/mail/pimalaya_client.rs`: added `save_purelymail_credentials(email, app_password)` (stores in OS keyring under `gnamail.purelymail`, never logs plaintext).
  - `src/components/Sidebar/Sidebar.tsx` & `src/App.tsx`: added "Connect Purelymail" button and lightweight credential modal (email + app password).
  - `src-tauri/icons/` & `src-tauri/tauri.conf.json`: generated 1024x1024 icon via Python and ran `cargo tauri icon`; configured `bundle.icon`, `bundle.category` (`"Productivity"`), `productName` (`"GnaMail"` for RPM compatibility; window title remains `"GnáMail"`), and `bundle.linux.rpm.depends` (`["webkit2gtk4.1", "libsecret"]`).
  - `packaging/arch/PKGBUILD`: Arch/CachyOS build recipe installing `/usr/bin/gnamail`, icons, and `.desktop` entry with `Categories=Network;Email;`.
  - `.github/workflows/release.yml`: GitHub Actions release matrix (`ubuntu-24.04` `.rpm`/`.AppImage`, `macos-latest` `.dmg`) triggered on `v*` tags or `workflow_dispatch`.
- Fixed visual/CI blockers and pre-macOS polish:
  - Tailwind CSS v4: replaced unused `autoprefixer`/`postcss` with `@tailwindcss/vite` in `package.json`, `package-lock.json`, and `vite.config.ts` (`plugins: [react(), tailwindcss()]`). Verified `npm ci && npm run build` passes with zero CSS warnings and `grid-cols` compiled into `dist/assets/*.css`.
  - App icon: regenerated `src-tauri/icons/icon-source.png` (1024x1024) with an anti-aliased, right-side-up envelope (top flap V pointing downward) and re-ran `cargo tauri icon`.
  - Pre-macOS & CachyOS polish: `commands::save_purelymail_credentials` now verifies `connect_and_login` *before* saving to keyring; `src/App.tsx` handles both `Delete` and `Backspace` for macOS keyboards; `packaging/arch/PKGBUILD` license updated to `GPL-3.0-or-later`.
- Replaced hardcoded Purelymail branding with generic multi-account **IMAP** + **Gmail (OAuth2)** architecture:
  - `src-tauri/src/mail/pimalaya_client.rs`: replaced `PurelymailCredentials` with `ImapCredentials { email, password, host, port }` and single-slot keyring with multi-account `gnamail.imap` keyring helpers (`save_imap_password`, `load_imap_password`, `delete_imap_password`).
  - `src-tauri/src/db/schema.rs` & `queries.rs`: defaulted `accounts.provider` to `'imap'`, added `AccountRecord`, `list_accounts`, `delete_account`, and included `imap_host`/`imap_port` in `FullMessageRecord`.
  - `src-tauri/src/db/fts.rs`: added `snippet` to `SearchResult`.
  - `src-tauri/src/mail/sync_worker.rs`: `sync_once` iterates over all `provider == "imap"` accounts in SQLite.
  - `src-tauri/src/commands.rs` & `lib.rs`: exposed `list_accounts`, `add_imap_account` (verifies login before saving to keyring), and `remove_account`; updated `get_message_body` for generic `"imap"` + `"gmail"`; removed legacy `check_purelymail_credentials`, `save_purelymail_credentials`, `list_folders`, and `list_envelopes`.
  - `src/types/mail.ts`, `src/components/Sidebar/Sidebar.tsx`, `src/App.tsx`: added `"+ Add Account"` button and tabbed **Add Account** modal with **IMAP** presets (`Custom IMAP`, `Purelymail`, `Fastmail`, `iCloud Mail`) and **Gmail (OAuth2)**.
- Local release bundles built with `NO_STRIP=true cargo tauri build --bundles rpm,appimage`:
  - `src-tauri/target/release/bundle/rpm/GnaMail-0.1.0-1.x86_64.rpm` (6.90 MiB)
  - `src-tauri/target/release/bundle/appimage/GnaMail_0.1.0_amd64.AppImage` (85.99 MiB)
- Implemented optimistic two-way mail actions backed by `sync_queue` and IMAP replay worker:
  - `src-tauri/src/db/queries.rs`: added `SyncQueueJob`, transactional `set_message_read`, `set_message_flagged`, `move_message_to_role`, `list_pending_sync_jobs`, `mark_sync_job_done`, and `mark_sync_job_retry` (marks `'failed'` after 5 retries).
  - `src-tauri/src/mail/pimalaya_client.rs`: added `set_flags_on_session` (`UID STORE +/-FLAGS.SILENT`) and `move_or_delete_on_session` (`UID COPY` + `\\Deleted` + `EXPUNGE`).
  - `src-tauri/src/mail/sync_worker.rs`: added `process_sync_queue` (groups by `account_id`, opens one IMAP/XOAUTH2 session per account, handles Gmail archive by removing from `INBOX` without deleting) and `kick_sync_queue`; called before each sync cycle in `spawn_sync_worker`.
  - `src-tauri/src/commands.rs` & `lib.rs`: exposed `mark_message_read`, `toggle_message_flag`, `archive_message`, and `delete_message`.
  - `src/components/MessageList/MessageList.tsx`: added clickable star/flag indicator (`is_flagged`) and confirmed `snippet` rendering for FTS5 search results.
  - `src/components/ReadingPane/ReadingPane.tsx` & `src/App.tsx`: auto-marks unread messages read on open, wired **Delete** (`Delete`/`Backspace`), **Archive** (`e`), and **Unread/Read** (`u`) buttons and shortcuts with optimistic UI updates and toast feedback.
- Implemented message Composer and authenticated SMTP sending (generic IMAP/SMTP + Gmail XOAUTH2):
  - `src-tauri/Cargo.toml`: added `lettre` (`0.11`, `tokio1-rustls-tls`, `smtp-transport`, `builder`).
  - `src-tauri/src/db/schema.rs` & `queries.rs`: added idempotent `smtp_host` / `smtp_port` migration on `accounts`, updated `AccountRecord` and `add_imap_account` (with `upsert_account_with_smtp`), and added `get_sent_folder_name`.
  - `src-tauri/src/mail/smtp_client.rs`: added `derive_default_smtp`, `build_message` (To/CC/BCC, `In-Reply-To`, `References`, attachments), and `send_email` (implicit TLS on 465, STARTTLS on 587; `PLAIN`/`LOGIN` for IMAP and `XOAUTH2` for Gmail; returns raw RFC 5322 bytes).
  - `src-tauri/src/mail/pimalaya_client.rs`, `commands.rs`, & `lib.rs`: added `append_message_on_session` and exposed `send_message` (sends via SMTP, `IMAP APPEND`s to `Sent` for non-Gmail accounts, and triggers sync).
  - `src/components/Composer/Composer.tsx`, `src/components/Sidebar/Sidebar.tsx`, `src/components/ReadingPane/ReadingPane.tsx`, & `src/App.tsx`: added modal Composer with From/To/CC/BCC/Subject/body/attachments, **Compose (`c`)**, **Reply (`r`)**, **Reply All**, and **Forward** with quoted text and `Re:`/`Fwd:` prefixes.
- Latest verification: `cargo test` (17 passed, 0 failed), `cargo check` (1 pre-existing `rustls::crypto::ring::default_provider` deprecation warning), and `npm run build` all pass.
- Daily-driver reading experience polish:
  - `src-tauri/src/mail/pimalaya_client.rs`: added `sanitize_attachment_filename`, `resolve_cid_images` (inline `cid:` -> base64 `data:image/...` URIs), `fetch_raw_message_on_session`, and `fetch_envelopes_page_on_session` with offset support.
  - `src-tauri/src/mail/sanitizer.rs`: allowed safe raster `data:image/*;base64,...` URIs on `img[src]` (blocking `data:image/svg+xml` and `data:` on `a[href]`) while keeping remote `http://`/`https://` images blocked by default; set `target="_blank"` and `rel="noopener noreferrer"` on all `<a>` tags.
  - `src-tauri/src/commands.rs` & `lib.rs`: added `open_external_link` (strict `http://`/`https://` check), `download_attachment` (writes sanitized filename to Downloads dir), and `load_older_messages` (fetches next 50 older envelopes into SQLite).
  - `src/components/ReadingPane/ReadingPane.tsx`: clickable attachment chips invoking `download_attachment` with toast feedback, and `sandbox="allow-popups allow-popups-to-escape-sandbox"` for safe external link opening without enabling scripts.
  - `src/components/MessageList/MessageList.tsx`: added quick filter pills (`All`, `Unread`, `Flagged`) and `"Load older messages"` pagination button when `messages.length >= 50`.
  - `src/App.tsx`: drag-resizable 3-pane dividers for Sidebar and MessageList with min/max bounds and `localStorage` persistence.
- Verification: `cargo test` (20 passed, 0 failed), `cargo check` (1 pre-existing `rustls` deprecation warning), and `npm ci && npm run build` all pass.
- Implemented Calendar sync (CalDAV + Google Calendar) and `CalendarView`:
  - `src-tauri/Cargo.toml`: added `icalendar = "0.16"`.
  - `src-tauri/src/db/schema.rs` & `queries.rs`: added idempotent `accounts.caldav_url`, `calendar_events.calendar_id`, and `calendar_events.rrule` migrations; added `upsert_account_full`, `CalendarEventRecord`, `upsert_calendar_event`, `list_calendar_events`, and `delete_calendar_event`.
  - `src-tauri/src/mail/auth_oauth.rs`: added `https://www.googleapis.com/auth/calendar.events` to `GMAIL_SCOPES`.
  - `src-tauri/src/calendar/parser.rs`: implemented `parse_ics_events` using `icalendar` (timed, all-day, and `RRULE` VEVENTs).
  - `src-tauri/src/calendar/caldav.rs`: implemented `sync_caldav_account` (`PROPFIND` + `REPORT` `calendar-query`), `sync_google_calendar` (±90d `singleEvents=true`), and `create_event_local_and_remote`.
  - `src-tauri/src/commands.rs`, `lib.rs`, & `mail/sync_worker.rs`: exposed `list_calendar_events`, `sync_calendars`, `create_calendar_event`, `delete_calendar_event`, added optional `caldav_url` to `add_imap_account`, and scheduled `sync_calendars_once` inside `spawn_sync_worker`.
  - `src/types/mail.ts`, `src/components/CalendarView/CalendarView.tsx`, & `src/App.tsx`: built Month / Week / Agenda views, detail drawer, New Event modal, and wired optional `CalDAV URL` (auto-filled by presets) into the Add Account modal.
- Implemented Contacts directory and Composer recipient autocomplete:
  - `src-tauri/src/db/schema.rs` & `queries.rs`: added `contacts` table, `ContactRecord`, `list_contacts`, `upsert_contact`, `delete_contact`, and `harvest_contact_from_header` (`ON CONFLICT(email) DO NOTHING` so manual edits are never overwritten); added `harvest_contact_preserves_manual_and_filters` unit test.
  - `src-tauri/src/mail/sync_worker.rs`: calls `harvest_contact_from_header` on `env.from_addr` and `env.to_addr` during envelope sync.
  - `src-tauri/src/commands.rs` & `lib.rs`: exposed and registered `list_contacts`, `save_contact`, and `delete_contact`.
  - `src/types/mail.ts`, `src/components/ContactsView/ContactsView.tsx`, `src/components/Composer/Composer.tsx`, & `src/App.tsx`: added searchable `ContactsView` (initials avatar, `Manual`/`Auto` badge, Edit/Delete, Add Contact modal, Send Email button), wired `To`/`Cc`/`Bcc` autocomplete dropdown in `Composer`, and replaced the Contacts placeholder in `App.tsx`.
- Added native desktop notifications, system tray / macOS menu bar icon, and Settings modal:
  - `src-tauri/Cargo.toml` & `capabilities/default.json`: enabled `tray-icon` on `tauri`, added `tauri-plugin-notification = "2"`, and granted `notification:default` permission.
  - `src-tauri/src/lib.rs`: registered `tauri_plugin_notification::init()`, built `TrayIconBuilder` with `Show / Hide GnáMail`, `Sync Now`, and `Quit` menu items, and toggled main window on tray click.
  - `src-tauri/src/mail/sync_worker.rs`: guarded startup sync with `INITIAL_SYNC_DONE` (`AtomicBool`) so subsequent `inbox` syncs with `new_messages > 0` emit native OS notifications without startup spam.
  - `src-tauri/src/db/schema.rs`, `queries.rs`, `commands.rs`, & `lib.rs`: added idempotent `accounts.signature` migration and exposed `update_account_settings`.
  - `src/components/Settings/SettingsModal.tsx`, `src/components/Sidebar/Sidebar.tsx`, & `src/App.tsx`: added `SettingsModal` (System/Light/Dark theme persisted in `localStorage`, inline account editing for Display Name / SMTP / CalDAV / Signature, and Remove Account with confirmation), added **Sync** and **Settings** buttons to the sidebar header, and appended account signatures in `Composer`.
- Pre-release fixes for v0.1.0:
  - `src/index.css`: added `@custom-variant dark (&:where(.dark, .dark *));` so Tailwind CSS v4 class-based dark mode obeys the Settings modal's System / Light / Dark switcher.
  - `src-tauri/src/calendar/caldav.rs`: `create_event_local_and_remote` now POSTs to Google Calendar first and uses the returned JSON `id` (and `etag`) as the local SQLite `uid` (falling back to `gnamail-<ts>@local` if offline), preventing duplicate events on sync.
  - `src/App.tsx`: `ContactsView`'s `onSendEmail` handler now appends the default account's signature (`\n\n--\n${sig}`).
  - `src-tauri/src/lib.rs`: added `.show_menu_on_left_click(false)` on `TrayIconBuilder` so left-click toggles the window and right-click opens the tray menu.
- Fedora desktop testing usability upgrades (v0.1.1):
  - **Gmail Account Setup (in-app OAuth2 config + App Password preset):** `src-tauri/src/mail/auth_oauth.rs` resolves Client ID/Secret from (1) OS keyring `gnamail.gmail` (`oauth_client_id`, `oauth_client_secret`), (2) runtime env vars, (3) compile-time `option_env!`. Added `has_gmail_oauth_config` and `save_gmail_oauth_config` IPC commands. Added inline OAuth2 Client ID/Secret inputs in the Add Account modal (`Gmail (OAuth2)` tab) and a `Gmail (App Password)` preset (`imap.gmail.com:993`) in `IMAP_PRESETS`.
  - **Permanent Trash Deletion & Empty Trash:** `src-tauri/src/db/queries.rs` (`move_message_to_role`) now sets `target_folder = None` when deleting from a `trash` folder so IMAP permanently expunges (`\Deleted` + `EXPUNGE`). Added `empty_folder_on_session` and `empty_trash(folder_id)` command. Added **Empty Trash** button with inline confirmation in `MessageList.tsx` and labeled the `ReadingPane.tsx` delete button **Delete Forever** in Trash.
  - **Always Load Remote Images:** added `alwaysLoadRemoteImages` toggle in `SettingsModal.tsx` (persisted in `localStorage` under `gnamail.alwaysLoadRemoteImages`), passed into `ReadingPane.tsx`, and added an **Always allow** shortcut button right next to **Load remote images** on the blocked-images banner.
  - **Feature-Rich HTML + Plain-Text Composer:** upgraded `Composer.tsx` to a `contentEditable` rich-text editor with **Rich Text / Plain Text** toggle, formatting toolbar (Bold, Italic, Underline, Strikethrough, Heading, Normal, Bulleted List, Numbered List, Blockquote, Insert Link, Code block, Clear Formatting), keyboard shortcuts (`Ctrl/Cmd+B/I/U`, `Ctrl/Cmd+Enter` to send), drag-and-drop attachments, and formatted file sizes. Updated `smtp_client.rs` & `commands.rs` (`send_message`) to accept `body_html`, sanitize with `ammonia`, and build `MultiPart::alternative()` (inside `MultiPart::mixed()` when attachments are present).
- **GnáMail v0.2.0 Foundations & Gmail Path B Wizard:**
  - **Gmail Path B Browser Wizard (`src/App.tsx`):** default Gmail onboarding is now a 2-step Guided App Password Wizard with an **"Open Google App Passwords"** button (`open_external_link` to `https://myaccount.google.com/apppasswords`), automatic whitespace stripping on the 16-char password, and `caldavUrl` preset. Existing OAuth2 flow tucked under collapsible `"Advanced: Use Google OAuth2 instead"`.
  - **Database Schema (`src-tauri/src/db/schema.rs`):** added `drafts`, `mail_rules`, `snoozed_messages`, `scheduled_sends` tables, `idx_messages_thread_id` index, and idempotent `accounts.carddav_url` and `messages.list_unsubscribe` column migrations.
  - **New Backend Modules:**
    - `src-tauri/src/mail/threading.rs` — `References`/`In-Reply-To`/subject normalization for `thread_id` (3 unit tests).
    - `src-tauri/src/mail/rules.rs` — case-insensitive mail rules evaluator (1 unit test).
    - `src-tauri/src/contacts/carddav.rs` — RFC 6350 vCard parser/formatter + CardDAV `REPORT`/`PUT` client (1 unit test).
    - `src-tauri/src/ai/client.rs` — Ollama / OpenAI-compatible chat client with OS keyring `gnamail.ai` API key storage (1 unit test).
    - `src-tauri/src/mail/pgp.rs` — system `gpg` CLI detection, verify, and decrypt helpers.
    - `src-tauri/src/mail/jmap.rs` — pure-Rust `reqwest` JMAP discovery & request builders with OS keyring `gnamail.jmap` Bearer token (1 unit test).
    - `src-tauri/src/mail/ms_graph.rs` — pure-Rust `reqwest` Microsoft Graph mail folders & sendMail client with OS keyring `gnamail.msgraph` token.
  - **Tracker Pixel Shield (`src-tauri/src/mail/sanitizer.rs`):** strips common tracking pixels even when remote images are allowed and returns `blocked_trackers: usize` (1 unit test).
  - **Command Palette (`src/components/CommandPalette/CommandPalette.tsx`):** fuzzy-searchable command palette component ready for `Ctrl/Cmd+K`.
  - **Version bumped to `0.2.0`** in `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, and `packaging/arch/PKGBUILD`.
- **Tier 1 End-to-End Wiring (v0.2.0):**
  - `src-tauri/src/mail/pimalaya_client.rs`: populated `EnvelopeSummary.thread_id` via `mail::threading::compute_thread_id`; added `create_folder_on_session`, `rename_folder_on_session`, `delete_folder_on_session`.
  - `src-tauri/src/db/queries.rs`: persisted `thread_id` on `messages`, added `get_thread_messages`, `list_drafts`, `save_draft`, `delete_draft`, `get_folder_by_id`, `rename_folder_local`, `delete_folder_local`, and `move_message_to_folder`.
  - `src-tauri/src/mail/sync_worker.rs`: added lightweight per-account INBOX keepalive/push watcher with exponential backoff (`idle_watch_loop`).
  - `src-tauri/src/commands.rs` & `lib.rs`: exposed and registered `get_thread_messages`, `list_drafts`, `save_draft`, `delete_draft`, `move_message_to_folder`, `create_folder`, `rename_folder`, and `delete_folder`.
  - `src/components/Settings/SettingsModal.tsx`: added **Undo Send Delay** selector (`0s`, `5s`, `10s`, default `5s` in `localStorage`).
  - `src/App.tsx`: mounted `CommandPalette` toggled via `Ctrl/Cmd+K` with navigation, folder jump, Compose, Sync Now, Settings, and active message actions.
- Latest verification: `cargo check`, `cargo test` (32 passed, 0 failed), and `npm run build` all pass.
- Tier 2 & Tier 3 v0.2.0 wiring:
  - `src-tauri/src/db/queries.rs`: added CRUD/query helpers for `mail_rules`, `snoozed_messages`, `scheduled_sends`, and `accounts.carddav_url`.
  - `src-tauri/src/mail/sync_worker.rs`: evaluates enabled `mail_rules` on newly synced messages and runs `process_due_snoozes_and_scheduled_sends` (using SQLite UTC time and `smtp_client::send_email`).
  - `src-tauri/src/commands.rs` & `lib.rs`: added `blocked_trackers` and `list_unsubscribe` to `MessageBodyResponse`, and exposed/registered `list_mail_rules`, `save_mail_rule`, `delete_mail_rule`, `snooze_message`, `schedule_send`, `list_scheduled_sends`, `cancel_scheduled_send`, `get_account_carddav_url`, `set_account_carddav_url`, `sync_contacts`, `save_ai_api_key`, `test_ai_connection`, `ai_summarize_message`, `ai_draft_reply`, `check_pgp_available`, `verify_pgp_message`, `decrypt_pgp_message`, `add_jmap_account`, and `add_ms_graph_account`.
  - `src/types/mail.ts` & `src/components/ReadingPane/ReadingPane.tsx`: added tracker shield badge, Unsubscribe button, Light/Dark reading view toggle, Snooze tomorrow button, PGP verify/decrypt banner, and AI Summarize button (shown when `gnamail.aiEnabled` is enabled).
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

## v0.2.0 UI Polish Pass (2026-12-21)
- **ReadingPane (`src/components/ReadingPane/ReadingPane.tsx`):**
  - Moved the email subject (`<h2>`) to its own full-width line above a `flex-wrap` action button row so Delete / Delete Forever never clips off-screen.
  - Defaulted iframe dark reading mode to match `document.documentElement.classList.contains("dark")` while keeping the per-message Light / Dark toggle.
- **SettingsModal (`src/components/Settings/SettingsModal.tsx`):**
  - Added **AI Assist (Ollama / OpenAI-Compatible)** section (`gnamail.aiEnabled`, `gnamail.aiBaseUrl`, `gnamail.aiModel`, keyring-backed `save_ai_api_key`, `test_ai_connection`).
  - Added **Mail Rules** manager (`list_mail_rules`, `save_mail_rule`, `delete_mail_rule`).
  - Added **CardDAV URL** field in each Account card (`get_account_carddav_url`, `set_account_carddav_url`).
- **MessageList & ContactsView (`src/components/MessageList/MessageList.tsx`, `src/components/ContactsView/ContactsView.tsx`, `src/App.tsx`):**
  - Added row checkboxes, `Shift+Click` range select, and bulk action bar (**Mark Read**, **Unread**, **Flag**, **Archive**, **Delete**, **Clear**).
  - Added **Sync Contacts** button in `ContactsView` calling `sync_contacts`.
- **Composer (`src/components/Composer/Composer.tsx`):**
  - Added **AI Draft** toolbar button (`ai_draft_reply`) when `gnamail.aiEnabled === "true"`.
  - Added **Schedule ▾** popover next to **Send** (`Tomorrow 9:00 AM` or custom date/time via `schedule_send`).
- **Verification:** `npm ci && npm run build` passed, `cargo check` passed (1 pre-existing deprecation warning), and `NO_STRIP=true cargo tauri build --bundles rpm,appimage` built:
  - `src-tauri/target/release/bundle/rpm/GnaMail-0.2.0-1.x86_64.rpm` (9.52 MiB)
  - `src-tauri/target/release/bundle/appimage/GnaMail_0.2.0_amd64.AppImage` (88.49 MiB)
