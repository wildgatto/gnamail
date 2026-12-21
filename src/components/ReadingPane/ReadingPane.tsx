import { useState } from "react";
import type { EnvelopeSummary } from "../../types/mail";

interface ReadingPaneProps {
  message: EnvelopeSummary | null;
  onReply: () => void;
  onDelete: () => void;
}

export function ReadingPane({ message, onReply, onDelete }: ReadingPaneProps) {
  const [allowRemoteImages, setAllowRemoteImages] = useState(false);

  if (!message) {
    return (
      <main className="flex h-full items-center justify-center bg-slate-50 text-sm text-slate-400 dark:bg-slate-900 dark:text-slate-500">
        Select a message to read
      </main>
    );
  }

  const sanitizedSrcDoc = `<!doctype html>
<html>
  <head>
    <meta charset="utf-8" />
    <style>
      body {
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
        font-size: 14px;
        line-height: 1.5;
        margin: 16px;
        color: #1e293b;
        background: #ffffff;
      }
      @media (prefers-color-scheme: dark) {
        body { color: #e2e8f0; background: #0f172a; }
      }
    </style>
  </head>
  <body>
    <p>Message preview loaded from IMAP/SQLite cache (UID #${message.uid}).</p>
    <p style="color:#64748b;font-size:12px;">
      Remote images: ${allowRemoteImages ? "allowed for this message" : "blocked by default"}.
    </p>
  </body>
</html>`;

  return (
    <main className="flex h-full flex-col bg-white dark:bg-slate-950">
      <header className="border-b border-slate-200 px-6 py-4 dark:border-slate-800">
        <div className="flex items-start justify-between gap-4">
          <h2 className="text-lg font-semibold text-slate-900 dark:text-slate-100">
            {message.subject}
          </h2>
          <div className="flex shrink-0 gap-2">
            <button
              type="button"
              onClick={onReply}
              className="rounded border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              Reply (r)
            </button>
            <button
              type="button"
              onClick={onDelete}
              className="rounded border border-red-200 px-2.5 py-1 text-xs font-medium text-red-700 hover:bg-red-50 dark:border-red-900 dark:text-red-400 dark:hover:bg-red-950"
            >
              Delete
            </button>
          </div>
        </div>
        <div className="mt-2 flex items-center justify-between text-xs text-slate-500 dark:text-slate-400">
          <span className="font-medium text-slate-700 dark:text-slate-300">
            {message.from_addr}
          </span>
          <span>{message.date_utc}</span>
        </div>
      </header>

      {!allowRemoteImages && (
        <div className="flex items-center justify-between border-b border-amber-200 bg-amber-50 px-6 py-2 text-xs text-amber-900 dark:border-amber-900/60 dark:bg-amber-950/40 dark:text-amber-200">
          <span>Remote images are blocked to protect your privacy.</span>
          <button
            type="button"
            onClick={() => setAllowRemoteImages(true)}
            className="font-semibold underline hover:no-underline"
          >
            Load remote images
          </button>
        </div>
      )}

      <iframe
        title={message.subject}
        sandbox=""
        srcDoc={sanitizedSrcDoc}
        className="w-full flex-1 border-0 bg-white dark:bg-slate-900"
      />
    </main>
  );
}
