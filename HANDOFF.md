# HANDOFF.md — GnáMail

**Date:** 2026-12-21  
**Phase:** Day 1 — Workspace Scaffold & Purelymail Spike

## Completed
- Cloned repository to `/mnt/ssd/source/gnamail`.
- Reviewed `GnáMail — Architecture & Build Plan.docx` from Google Drive.
- Scaffolded Tauri 2 + React + TypeScript + Tailwind CSS v4 workspace matching the planned directory layout.
- Configured Rust backend dependencies in `src-tauri/Cargo.toml` (`tauri`, `serde`, `tokio`, `keyring`, `rusqlite`, `mail-parser`, `thiserror`).
- Implemented GNOME Keyring credential bridge (`gnamail.purelymail` service) and IMAP harness stubs in `src-tauri/src/mail/pimalaya_client.rs`.
- Exposed Tauri IPC commands: `check_purelymail_credentials`, `list_folders`, `list_envelopes`.
- Built minimal frontend envelope preview in `src/App.tsx`.
- Added placeholder `src-tauri/icons/icon.png` so `tauri::generate_context!()` compiles.
- Verified builds:
  - `npm run build` passes (`tsc && vite build`).
  - `cargo check` in `src-tauri/` passes (2 expected unused-dependency warnings for `mail-parser` and `rusqlite`).
- Updated `.gitignore`, `README.md`, and added `AGENTS.md` and `HANDOFF.md`.

## Not Yet Done (Remaining for Day 1 DoD)
1. Wire live IMAP transport (`email-lib` / Pimalaya or `imap` + `rustls`) into `src-tauri/src/mail/pimalaya_client.rs` for `fetch_folders` and `fetch_envelopes` against `mail.purelymail.com:993`.
2. Store Purelymail `email` and `app_password` in GNOME Keyring under service `gnamail.purelymail` (note: `secret-tool` CLI is not currently installed on this machine).
3. Run `cargo tauri dev` and verify real Purelymail Inbox headers (latest 50) render in the desktop window.

## Environment Snapshot
- `rustc` / `cargo`: `1.100.1`
- `node` / `npm`: `v22.22.1` / `9.2.0`
- `cargo tauri`: `tauri-cli 2.13.0`
- `webkit2gtk-4.1`: `2.52.6`
- `libsecret-1`: `0.21.7`
