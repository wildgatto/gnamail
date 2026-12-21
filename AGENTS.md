# AGENTS.md — GnáMail Development Guide

Instructions and conventions for AI coding agents working in this repository.

## Stack & Commands
- **Frontend:** React 19 + TypeScript (strict) + Vite + Tailwind CSS v4
  - Build/check: `npm run build` (`tsc && vite build`)
- **Backend:** Tauri 2 + Rust (`src-tauri/`)
  - Check: `cargo check` (inside `src-tauri/`)
  - Run app: `cargo tauri dev` (from repo root)

## Architectural Rules
1. **No plaintext secrets:** All passwords and OAuth tokens must be loaded from GNOME Keyring via `keyring` (FreeDesktop Secret Service). Never log, hardcode, or commit credentials.
2. **Sanitize untrusted HTML in Rust:** Use `ammonia` on the backend before passing email HTML to the frontend iframe.
3. **Offline-first persistence:** Use SQLite (`rusqlite`, WAL mode, foreign keys on, FTS5 index) with `sync_queue` for optimistic mutations.
4. **Keep modules aligned with the plan:**
   - `src-tauri/src/mail/` — IMAP/SMTP transport, OAuth2 loopback+PKCE, sync worker, HTML sanitizer
   - `src-tauri/src/db/` — schema/migrations, queries, FTS5
   - `src-tauri/src/calendar/` — CalDAV client and iCalendar parser
   - `src-tauri/src/commands.rs` — Tauri IPC surface
   - `src/components/` — UI panes (`Sidebar`, `MessageList`, `ReadingPane`, `Composer`, `CalendarView`)

## Verification Expectations
- Always run `npm run build` after frontend changes.
- Always run `cargo check` (in `src-tauri/`) after Rust changes.
- Keep `HANDOFF.md` updated at the end of a work session with current status and exact next steps.
