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

  // Clear previous message body when switching messages
  useEffect(() => {
    setBody(null);
    setError(null);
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
        color: #1e293b;
        background: #ffffff;
        word-break: break-word;
      }
      img { max-width: 100%; height: auto; }
      a { color: #2563eb; }
      @media (prefers-color-scheme: dark) {
        body { color: #e2e8f0; background: #0f172a; }
        a { color: #60a5fa; }
      }
    </style>
  </head>
  <body>${innerHtml}</body>
</html>`;

  return (
    <main className="flex h-full flex-col bg-white dark:bg-slate-950">
      <header className="border-b border-slate-200 px-6 py-4 dark:border-slate-800">
        <div className="flex items-start justify-between gap-4">
          <h2 className="text-lg font-semibold text-slate-900 dark:text-slate-100">
            {message.subject}
          </h2>
          <div className="flex shrink-0 flex-wrap gap-1.5">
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
          <span>{message.date_utc}</span>
        </div>
      </header>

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
