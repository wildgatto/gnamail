# GnáMail

Native Linux (Fedora Workstation / GNOME) 3-pane email and calendar client built with **Tauri 2**, **Rust**, **React**, **TypeScript**, and **Tailwind CSS**.

## Goals & Architecture
- **Offline-first:** Local SQLite database (WAL mode) with FTS5 full-text search and a `sync_queue` table for optimistic two-way actions.
- **Security-first:** HTML sanitized at the Rust boundary (`ammonia`) before rendering in a sandboxed iframe. Secrets and OAuth tokens are stored exclusively in GNOME Keyring via the FreeDesktop Secret Service API (`keyring`).
- **Supported Accounts:**
  - **Generic IMAP:** Any IMAP server over TLS (presets for Purelymail, Fastmail, iCloud Mail, or Custom IMAP)
  - **Gmail:** OAuth2 + XOAUTH2 (loopback redirect + PKCE)

## Project Layout
```
gnamail/
├── src/
│   ├── components/{Sidebar,MessageList,ReadingPane,Composer,CalendarView}/
│   ├── hooks/
│   └── types/
└── src-tauri/
    └── src/
        ├── main.rs
        ├── lib.rs
        ├── commands.rs
        ├── mail/       # pimalaya_client.rs, sync_worker.rs, auth_oauth.rs, sanitizer.rs
        ├── db/         # schema.rs, queries.rs, fts.rs
        └── calendar/   # caldav.rs, parser.rs
```

## Development
Prerequisites: Rust toolchain, Node.js 22+, `tauri-cli` (`cargo tauri`), `webkit2gtk-4.1`, and `libsecret-1`.

```bash
npm install
npm run build        # TypeScript check + Vite production build
cargo tauri dev      # Launch desktop app in dev mode
```

### Adding Accounts
Click **+ Add Account** in the sidebar to add any IMAP account (passwords are verified via IMAP login before saving to the OS keyring under `gnamail.imap`) or connect Gmail via OAuth2 + PKCE (`gnamail.gmail`).

Never place plaintext credentials in code, config files, or logs.

## Build Schedule
- **Day 1 (Dec 21, 2026):** Workspace scaffold & Purelymail IMAP spike
- **Week 1 (Dec 22–27, 2026):** Gmail OAuth2 loopback/PKCE & SQLite/FTS5 cache
- **Week 2 (Dec 28, 2026 – Jan 3, 2027):** Outlook-style 3-pane UI & `ammonia` sanitizer
- **Week 3 (Jan 4–10, 2027):** Two-way actions (`sync_queue`) & composer
- **Weeks 4–5 (Jan 11–24, 2027):** CalDAV calendar, notifications, tray, RPM/AppImage packaging
