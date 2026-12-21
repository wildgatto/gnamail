import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { MessageBodyResponse } from "../../types/mail";
import type { MessageListItem } from "../MessageList/MessageList";

interface ReadingPaneProps {
  message: MessageListItem | null;
  onReply: () => void;
  onReplyAll: () => void;
  onForward: () => void;
  onArchive: () => void;
  onToggleUnread: () => void;
  onDelete: () => void;
  isTrash?: boolean;
  alwaysLoadRemoteImages?: boolean;
  onAlwaysLoadRemoteImages?: () => void;
  onToast?: (msg: string) => void;
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function ReadingPane({
  message,
  onReply,
  onReplyAll,
  onForward,
  onArchive,
  onToggleUnread,
  onDelete,
  isTrash = false,
  alwaysLoadRemoteImages = false,
  onAlwaysLoadRemoteImages,
  onToast,
}: ReadingPaneProps) {
  const [allowedForMessageId, setAllowedForMessageId] = useState<number | null>(
    null
  );
  const [downloadingIndex, setDownloadingIndex] = useState<number | null>(null);
  const allowRemoteImages =
    message !== null &&
    (alwaysLoadRemoteImages || allowedForMessageId === message.id);
  const [body, setBody] = useState<MessageBodyResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [darkView, setDarkView] = useState<boolean>(() => {
    try {
      const saved = localStorage.getItem("gnamail.darkMessageMode");
      if (saved === "true" || saved === "false") return saved === "true";
      return document.documentElement.classList.contains("dark");
    } catch {
      return document.documentElement.classList.contains("dark");
    }
  });
  const [aiSummary, setAiSummary] = useState<string | null>(null);
  const [aiLoading, setAiLoading] = useState(false);
  const [pgpResult, setPgpResult] = useState<string | null>(null);

  // Clear previous message body when switching messages
  useEffect(() => {
    setBody(null);
    setError(null);
    setAiSummary(null);
    setPgpResult(null);
  }, [message?.id]);

  useEffect(() => {
    if (!message) return;
    let cancelled = false;
    setLoading(true);
    setError(null);

    invoke<MessageBodyResponse>("get_message_body", {
      messageId: message.id,
      allowRemoteImages,
    })
      .then((res) => {
        if (!cancelled) setBody(res);
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [message?.id, allowRemoteImages]);

  if (!message) {
    return (
      <main className="flex h-full items-center justify-center bg-slate-50 text-sm text-slate-400 dark:bg-slate-900 dark:text-slate-500">
        Select a message to read
      </main>
    );
  }

  const innerHtml =
    body?.sanitized_html ??
    `<pre style="white-space:pre-wrap;font-family:inherit;margin:0;">${escapeHtml(
      body?.body_text ?? ""
    )}</pre>`;

  const aiEnabled = (() => {
    try {
      return localStorage.getItem("gnamail.aiEnabled") === "true";
    } catch {
      return false;
    }
  })();

  const handleSummarize = async () => {
    if (!body) return;
    setAiLoading(true);
    try {
      const baseUrl = localStorage.getItem("gnamail.aiBaseUrl") || "http://localhost:11434";
      const model = localStorage.getItem("gnamail.aiModel") || "llama3.2";
      const summary = await invoke<string>("ai_summarize_message", {
        baseUrl,
        model,
        bodyText: body.body_text || body.subject,
      });
      setAiSummary(summary);
    } catch (err) {
      onToast?.(`AI summarize failed: ${String(err)}`);
    } finally {
      setAiLoading(false);
    }
  };

  const handleSnoozeTomorrow = async () => {
    if (!message) return;
    const wake = new Date();
    wake.setDate(wake.getDate() + 1);
    wake.setHours(9, 0, 0, 0);
    try {
      await invoke("snooze_message", {
        messageId: message.id,
        wakeAtUtc: wake.toISOString(),
        originalFolderId: message.folder_id,
      });
      onToast?.("Message snoozed until tomorrow 9:00 AM.");
    } catch (err) {
      onToast?.(`Snooze failed: ${String(err)}`);
    }
  };

  const handleUnsubscribe = async () => {
    const raw = body?.list_unsubscribe?.trim();
    if (!raw) return;
    const urlMatch = raw.match(/https?:\/\/[^>,\s]+/i);
    if (urlMatch) {
      try {
        await invoke("open_external_link", { url: urlMatch[0] });
      } catch (err) {
        onToast?.(`Failed to open unsubscribe link: ${String(err)}`);
      }
    } else {
      onToast?.(`Unsubscribe header: ${raw}`);
    }
  };

  const isPgpSigned = Boolean(body?.body_text?.includes("-----BEGIN PGP SIGNED MESSAGE-----"));
  const isPgpEncrypted = Boolean(body?.body_text?.includes("-----BEGIN PGP MESSAGE-----"));

  const handlePgpAction = async () => {
    if (!body?.body_text) return;
    try {
      const cmd = isPgpEncrypted ? "decrypt_pgp_message" : "verify_pgp_message";
      const res = await invoke<string>(cmd, { armored: body.body_text });
      setPgpResult(res);
    } catch (err) {
      setPgpResult(`PGP error: ${String(err)}`);
    }
  };

  const srcDoc = `<!doctype html>
<html>
  <head>
    <meta charset="utf-8" />
    <style>
      body {
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
        font-size: 14px;
        line-height: 1.5;
        margin: 16px;
        color: ${darkView ? "#e2e8f0" : "#1e293b"};
        background: ${darkView ? "#0f172a" : "#ffffff"};
        word-break: break-word;
      }
      img { max-width: 100%; height: auto; }
      a { color: ${darkView ? "#60a5fa" : "#2563eb"}; }
    </style>
  </head>
  <body>${innerHtml}</body>
</html>`;

  return (
    <main className="flex h-full flex-col bg-white dark:bg-slate-950">
      <header className="border-b border-slate-200 px-6 py-4 dark:border-slate-800">
        <div className="flex flex-col gap-2">
          <h2 className="w-full break-words text-lg font-semibold text-slate-900 dark:text-slate-100">
            {message.subject}
          </h2>
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={onReply}
              className="rounded border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              Reply (r)
            </button>
            <button
              type="button"
              onClick={onReplyAll}
              className="rounded border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              Reply All
            </button>
            <button
              type="button"
              onClick={onForward}
              className="rounded border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              Forward
            </button>
            <button
              type="button"
              onClick={onToggleUnread}
              className="rounded border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              {message.is_read ? "Unread (u)" : "Read (u)"}
            </button>
            <button
              type="button"
              onClick={onArchive}
              className="rounded border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              Archive (e)
            </button>
            <button
              type="button"
              onClick={handleSnoozeTomorrow}
              title="Snooze until tomorrow 9 AM"
              className="rounded border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              Snooze
            </button>
            <button
              type="button"
              onClick={() => setDarkView((v) => !v)}
              title="Toggle light/dark reading view"
              className="rounded border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              {darkView ? "Light" : "Dark"}
            </button>
            {aiEnabled && body && (
              <button
                type="button"
                disabled={aiLoading}
                onClick={handleSummarize}
                className="rounded border border-indigo-300 px-2.5 py-1 text-xs font-medium text-indigo-700 hover:bg-indigo-50 disabled:opacity-50 dark:border-indigo-700 dark:text-indigo-300 dark:hover:bg-indigo-950/40"
              >
                {aiLoading ? "Summarizing…" : "Summarize"}
              </button>
            )}
            {body?.list_unsubscribe && (
              <button
                type="button"
                onClick={handleUnsubscribe}
                className="rounded border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
              >
                Unsubscribe
              </button>
            )}
            <button
              type="button"
              onClick={onDelete}
              className="rounded border border-red-200 px-2.5 py-1 text-xs font-medium text-red-700 hover:bg-red-50 dark:border-red-900 dark:text-red-400 dark:hover:bg-red-950"
            >
              {isTrash ? "Delete Forever" : "Delete"}
            </button>
          </div>
        </div>
        <div className="mt-2 flex items-center justify-between text-xs text-slate-500 dark:text-slate-400">
          <span className="font-medium text-slate-700 dark:text-slate-300">
            {body?.from_addr || message.from_addr}
            {body?.to_addr ? ` → ${body.to_addr}` : ""}
          </span>
          <div className="flex items-center gap-2">
            {(body?.blocked_trackers ?? 0) > 0 && (
              <span className="rounded bg-emerald-100 px-1.5 py-0.5 text-[10px] font-medium text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300">
                🛡 {body?.blocked_trackers} tracker{body?.blocked_trackers === 1 ? "" : "s"} blocked
              </span>
            )}
            <span>{message.date_utc}</span>
          </div>
        </div>
      </header>

      {(isPgpSigned || isPgpEncrypted) && (
        <div className="flex items-center justify-between gap-2 border-b border-sky-200 bg-sky-50 px-6 py-2 text-xs text-sky-900 dark:border-sky-900/60 dark:bg-sky-950/40 dark:text-sky-200">
          <span>
            {pgpResult
              ? pgpResult
              : isPgpEncrypted
                ? "PGP-encrypted message detected."
                : "PGP-signed message detected."}
          </span>
          <button
            type="button"
            onClick={handlePgpAction}
            className="rounded border border-sky-400 px-2 py-0.5 text-[11px] font-medium hover:bg-sky-100 dark:border-sky-700 dark:hover:bg-sky-900/40"
          >
            {isPgpEncrypted ? "Decrypt with GPG" : "Verify Signature"}
          </button>
        </div>
      )}

      {aiSummary && (
        <div className="border-b border-indigo-200 bg-indigo-50 px-6 py-2.5 text-xs text-indigo-950 dark:border-indigo-900/60 dark:bg-indigo-950/40 dark:text-indigo-200">
          <div className="mb-1 flex items-center justify-between font-semibold">
            <span>AI Summary</span>
            <button
              type="button"
              onClick={() => setAiSummary(null)}
              className="text-[11px] opacity-70 hover:opacity-100"
            >
              Dismiss
            </button>
          </div>
          <div className="whitespace-pre-wrap">{aiSummary}</div>
        </div>
      )}

      {body?.blocked_remote_images && !allowRemoteImages && (
        <div className="flex items-center justify-between gap-2 border-b border-amber-200 bg-amber-50 px-6 py-2 text-xs text-amber-900 dark:border-amber-900/60 dark:bg-amber-950/40 dark:text-amber-200">
          <span>Remote images are blocked to protect your privacy.</span>
          <div className="flex shrink-0 items-center gap-3">
            <button
              type="button"
              onClick={() => setAllowedForMessageId(message.id)}
              className="font-semibold underline hover:no-underline"
            >
              Load remote images
            </button>
            {onAlwaysLoadRemoteImages && (
              <button
                type="button"
                onClick={onAlwaysLoadRemoteImages}
                className="font-semibold underline hover:no-underline"
              >
                Always allow
              </button>
            )}
          </div>
        </div>
      )}

      {body && body.attachments.length > 0 && (
        <div className="flex flex-wrap gap-2 border-b border-slate-200 bg-slate-50 px-6 py-2 dark:border-slate-800 dark:bg-slate-900/60">
          {body.attachments.map((att, idx) => (
            <button
              key={att.id}
              type="button"
              disabled={downloadingIndex === idx}
              onClick={async () => {
                setDownloadingIndex(idx);
                try {
                  const savedPath = await invoke<string>("download_attachment", {
                    messageId: message.id,
                    attachmentIndex: idx,
                  });
                  const filename = savedPath.split(/[/\\]/).pop() ?? att.filename;
                  onToast?.(`Saved ${filename}`);
                } catch (err) {
                  setError(`Attachment download failed: ${String(err)}`);
                } finally {
                  setDownloadingIndex(null);
                }
              }}
              title="Click to download to Downloads folder"
              className="inline-flex cursor-pointer items-center gap-1.5 rounded border border-slate-300 bg-white px-2.5 py-1 text-xs text-slate-700 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700"
            >
              <span className="font-medium">
                {downloadingIndex === idx ? "Saving…" : att.filename}
              </span>
              <span className="text-slate-400">({formatBytes(att.size_bytes)})</span>
            </button>
          ))}
        </div>
      )}

      {loading && !body ? (
        <div className="flex flex-1 items-center justify-center text-sm text-slate-400">
          Loading message body...
        </div>
      ) : error ? (
        <div className="p-6 text-sm text-red-700 dark:text-red-400">{error}</div>
      ) : (
        <iframe
          title={message.subject}
          sandbox="allow-popups allow-popups-to-escape-sandbox"
          srcDoc={srcDoc}
          className="w-full flex-1 border-0 bg-white dark:bg-slate-900"
        />
      )}
    </main>
  );
}
