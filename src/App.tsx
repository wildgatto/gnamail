import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { EnvelopeSummary, FolderInfo } from "./types/mail";

export function App() {
  const [hasCreds, setHasCreds] = useState<boolean | null>(null);
  const [folders, setFolders] = useState<FolderInfo[]>([]);
  const [envelopes, setEnvelopes] = useState<EnvelopeSummary[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<boolean>("check_purelymail_credentials")
      .then((ok) => {
        setHasCreds(ok);
        if (ok) {
          return Promise.all([
            invoke<FolderInfo[]>("list_folders"),
            invoke<EnvelopeSummary[]>("list_envelopes", {
              folder: "INBOX",
              limit: 50,
            }),
          ]).then(([f, e]) => {
            setFolders(f);
            setEnvelopes(e);
          });
        }
      })
      .catch((err) => setError(String(err)));
  }, []);

  return (
    <main className="min-h-screen p-6 font-sans text-slate-900">
      <header className="mb-6 border-b border-slate-200 pb-4">
        <h1 className="text-2xl font-semibold">GnáMail</h1>
        <p className="text-sm text-slate-500">
          Day 1 Spike — Purelymail Keyring &amp; Envelope Preview
        </p>
      </header>

      {hasCreds === false && (
        <div className="mb-4 rounded border border-amber-300 bg-amber-50 p-4 text-sm text-amber-900">
          No Purelymail credentials found in GNOME Keyring (service{" "}
          <code>gnamail.purelymail</code>). Store <code>email</code> and{" "}
          <code>app_password</code> via Secret Service to test live IMAP fetch.
        </div>
      )}

      {error && (
        <div className="mb-4 rounded border border-red-300 bg-red-50 p-4 text-sm text-red-900">
          {error}
        </div>
      )}

      <section className="mb-6">
        <h2 className="mb-2 text-sm font-semibold uppercase tracking-wide text-slate-500">
          Folders ({folders.length})
        </h2>
        <ul className="space-y-1 text-sm">
          {folders.map((f) => (
            <li key={f.name}>
              {f.name} <span className="text-slate-400">({f.unread_count})</span>
            </li>
          ))}
        </ul>
      </section>

      <section>
        <h2 className="mb-2 text-sm font-semibold uppercase tracking-wide text-slate-500">
          INBOX Envelopes ({envelopes.length})
        </h2>
        <ul className="divide-y divide-slate-200 rounded border border-slate-200 bg-white">
          {envelopes.map((env) => (
            <li key={env.uid} className="px-4 py-3 text-sm">
              <div className="flex items-center justify-between">
                <span className={env.is_read ? "font-normal" : "font-semibold"}>
                  {env.subject}
                </span>
                <span className="text-xs text-slate-500">{env.date_utc}</span>
              </div>
              <div className="text-xs text-slate-600">{env.from_addr}</div>
            </li>
          ))}
        </ul>
      </section>
    </main>
  );
}

export default App;
