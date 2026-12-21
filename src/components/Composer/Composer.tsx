import {
  useEffect,
  useRef,
  useState,
  type ChangeEvent,
  type DragEvent,
  type FormEvent,
  type KeyboardEvent,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AccountRecord, ContactRecord } from "../../types/mail";

export interface ComposerDraft {
  accountId: number;
  to: string;
  cc: string;
  bcc: string;
  subject: string;
  bodyText: string;
  inReplyTo?: string | null;
  references?: string | null;
  modeLabel: string;
}

interface OutgoingAttachmentPayload {
  filename: string;
  mime_type: string;
  bytes: number[];
}

interface ComposerProps {
  accounts: AccountRecord[];
  initialDraft: ComposerDraft;
  onClose: () => void;
  onSent: () => void;
}

function splitAddresses(raw: string): string[] {
  return raw
    .split(",")
    .map((s) => s.trim())
    .filter((s) => s.length > 0);
}

function getLastToken(raw: string): string {
  const parts = raw.split(",");
  return (parts[parts.length - 1] ?? "").trim();
}

function applyAutocomplete(raw: string, selectedEmail: string): string {
  const parts = raw.split(",");
  parts[parts.length - 1] = ` ${selectedEmail}`;
  const joined = parts
    .map((p) => p.trim())
    .filter(Boolean)
    .join(", ");
  return `${joined}, `;
}

function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function plainTextToHtml(text: string): string {
  const escaped = text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
  return escaped.replace(/\n/g, "<br>");
}

type RecipientField = "to" | "cc" | "bcc";

export function Composer({
  accounts,
  initialDraft,
  onClose,
  onSent,
}: ComposerProps) {
  const [accountId, setAccountId] = useState<number>(initialDraft.accountId);
  const [to, setTo] = useState(initialDraft.to);
  const [cc, setCc] = useState(initialDraft.cc);
  const [bcc, setBcc] = useState(initialDraft.bcc);
  const [showCcBcc, setShowCcBcc] = useState(
    Boolean(initialDraft.cc || initialDraft.bcc)
  );
  const [subject, setSubject] = useState(initialDraft.subject);
  const [bodyText, setBodyText] = useState(initialDraft.bodyText);
  const [editorMode, setEditorMode] = useState<"rich" | "plain">("rich");
  const [isDragOver, setIsDragOver] = useState(false);
  const editorRef = useRef<HTMLDivElement>(null);
  const [attachments, setAttachments] = useState<OutgoingAttachmentPayload[]>(
    []
  );

  useEffect(() => {
    if (editorMode === "rich" && editorRef.current) {
      editorRef.current.innerHTML = plainTextToHtml(bodyText);
    }
    // Only re-seed innerHTML when toggling into rich mode.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editorMode]);

  const execFormat = (command: string, value?: string) => {
    if (editorMode !== "rich") return;
    editorRef.current?.focus();
    document.execCommand(command, false, value);
    if (editorRef.current) {
      setBodyText(editorRef.current.innerText);
    }
  };

  const handleInsertLink = () => {
    const url = window.prompt("Enter URL (https://...)");
    if (!url || !url.trim()) return;
    execFormat("createLink", url.trim());
  };

  const handleToggleMode = (nextMode: "rich" | "plain") => {
    if (nextMode === editorMode) return;
    if (editorMode === "rich" && editorRef.current) {
      setBodyText(editorRef.current.innerText);
    }
    setEditorMode(nextMode);
  };

  const loadFiles = async (files: FileList | File[]) => {
    const loaded: OutgoingAttachmentPayload[] = [];
    for (const file of Array.from(files)) {
      const buf = await file.arrayBuffer();
      loaded.push({
        filename: file.name,
        mime_type: file.type || "application/octet-stream",
        bytes: Array.from(new Uint8Array(buf)),
      });
    }
    setAttachments((prev) => [...prev, ...loaded]);
  };

  const handleDrop = async (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setIsDragOver(false);
    if (e.dataTransfer.files && e.dataTransfer.files.length > 0) {
      await loadFiles(e.dataTransfer.files);
    }
  };
  const [sending, setSending] = useState(false);
  const [aiDrafting, setAiDrafting] = useState(false);
  const [showSchedule, setShowSchedule] = useState(false);
  const [scheduleAt, setScheduleAt] = useState(() => {
    const d = new Date();
    d.setDate(d.getDate() + 1);
    d.setHours(9, 0, 0, 0);
    return d.toISOString().slice(0, 16);
  });
  const [error, setError] = useState<string | null>(null);
  const aiEnabled = (() => {
    try {
      return localStorage.getItem("gnamail.aiEnabled") === "true";
    } catch {
      return false;
    }
  })();

  const handleAiDraft = async () => {
    const instruction = window.prompt(
      "What should the AI write?",
      "Write a concise, polite reply."
    );
    if (!instruction || !instruction.trim()) return;
    setAiDrafting(true);
    setError(null);
    try {
      const baseUrl =
        localStorage.getItem("gnamail.aiBaseUrl") || "http://localhost:11434";
      const model = localStorage.getItem("gnamail.aiModel") || "llama3.2";
      const currentText =
        editorMode === "rich" && editorRef.current
          ? editorRef.current.innerText
          : bodyText;
      const draft = await invoke<string>("ai_draft_reply", {
        baseUrl,
        model,
        contextText: currentText || `Subject: ${subject}`,
        instruction: instruction.trim(),
      });
      setBodyText(draft);
      if (editorMode === "rich" && editorRef.current) {
        editorRef.current.innerHTML = plainTextToHtml(draft);
      }
    } catch (err) {
      setError(`AI draft failed: ${String(err)}`);
    } finally {
      setAiDrafting(false);
    }
  };

  const handleScheduleSend = async (isoUtc: string) => {
    setError(null);
    const toList = splitAddresses(to);
    const ccList = splitAddresses(cc);
    const bccList = splitAddresses(bcc);
    if (toList.length === 0 && ccList.length === 0 && bccList.length === 0) {
      setError("Please add at least one recipient.");
      return;
    }
    const finalPlainText =
      editorMode === "rich" && editorRef.current
        ? editorRef.current.innerText
        : bodyText;
    const finalHtml =
      editorMode === "rich" && editorRef.current
        ? editorRef.current.innerHTML
        : null;
    setSending(true);
    try {
      const payloadJson = JSON.stringify({
        to: toList,
        cc: ccList,
        bcc: bccList,
        subject,
        body_text: finalPlainText,
        body_html: finalHtml,
        in_reply_to: initialDraft.inReplyTo ?? null,
        references: initialDraft.references ?? null,
      });
      await invoke("schedule_send", {
        accountId,
        payloadJson,
        sendAtUtc: isoUtc,
      });
      setShowSchedule(false);
      onSent();
    } catch (err) {
      setError(`Schedule send failed: ${String(err)}`);
    } finally {
      setSending(false);
    }
  };
  const [activeField, setActiveField] = useState<RecipientField | null>(null);
  const [suggestions, setSuggestions] = useState<ContactRecord[]>([]);
  const [highlightIdx, setHighlightIdx] = useState(0);

  const activeValue =
    activeField === "to" ? to : activeField === "cc" ? cc : activeField === "bcc" ? bcc : "";

  useEffect(() => {
    if (!activeField) {
      setSuggestions([]);
      return;
    }
    const token = getLastToken(activeValue);
    if (token.length === 0) {
      setSuggestions([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      invoke<ContactRecord[]>("list_contacts", { query: token, limit: 6 })
        .then((rows) => {
          if (!cancelled) {
            setSuggestions(rows);
            setHighlightIdx(0);
          }
        })
        .catch(() => {
          if (!cancelled) setSuggestions([]);
        });
    }, 100);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [activeField, activeValue]);

  const chooseSuggestion = (field: RecipientField, contact: ContactRecord) => {
    if (field === "to") setTo((prev) => applyAutocomplete(prev, contact.email));
    if (field === "cc") setCc((prev) => applyAutocomplete(prev, contact.email));
    if (field === "bcc") setBcc((prev) => applyAutocomplete(prev, contact.email));
    setSuggestions([]);
    setHighlightIdx(0);
  };

  const handleRecipientKeyDown = (
    field: RecipientField,
    e: KeyboardEvent<HTMLInputElement>
  ) => {
    if (activeField !== field || suggestions.length === 0) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setHighlightIdx((i) => (i + 1) % suggestions.length);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setHighlightIdx((i) => (i - 1 + suggestions.length) % suggestions.length);
    } else if (e.key === "Enter") {
      e.preventDefault();
      const chosen = suggestions[highlightIdx];
      if (chosen) chooseSuggestion(field, chosen);
    } else if (e.key === "Escape") {
      setSuggestions([]);
    }
  };

  const renderSuggestions = (field: RecipientField) => {
    if (activeField !== field || suggestions.length === 0) return null;
    return (
      <ul className="absolute left-0 right-0 top-full z-20 mt-0.5 max-h-48 overflow-y-auto rounded border border-slate-200 bg-white shadow-lg dark:border-slate-700 dark:bg-slate-900">
        {suggestions.map((c, idx) => (
          <li key={c.id}>
            <button
              type="button"
              onMouseDown={(e) => {
                e.preventDefault();
                chooseSuggestion(field, c);
              }}
              className={`flex w-full items-center justify-between px-2.5 py-1.5 text-left text-xs ${
                idx === highlightIdx
                  ? "bg-blue-50 text-blue-900 dark:bg-blue-900/40 dark:text-blue-100"
                  : "text-slate-700 hover:bg-slate-50 dark:text-slate-200 dark:hover:bg-slate-800"
              }`}
            >
              <span className="truncate font-medium">
                {c.display_name || c.email}
              </span>
              <span className="ml-2 truncate text-[11px] text-slate-500 dark:text-slate-400">
                {c.display_name ? c.email : c.organization}
              </span>
            </button>
          </li>
        ))}
      </ul>
    );
  };

  const handleFileChange = async (e: ChangeEvent<HTMLInputElement>) => {
    const files = e.target.files;
    if (!files || files.length === 0) return;
    await loadFiles(files);
    e.target.value = "";
  };

  const handleRemoveAttachment = (index: number) => {
    setAttachments((prev) => prev.filter((_, i) => i !== index));
  };

  const submitDraft = async () => {
    setError(null);

    const toList = splitAddresses(to);
    const ccList = splitAddresses(cc);
    const bccList = splitAddresses(bcc);
    if (toList.length === 0 && ccList.length === 0 && bccList.length === 0) {
      setError("Please add at least one recipient.");
      return;
    }

    const finalPlainText =
      editorMode === "rich" && editorRef.current
        ? editorRef.current.innerText
        : bodyText;
    const finalHtml =
      editorMode === "rich" && editorRef.current
        ? editorRef.current.innerHTML
        : null;

    setSending(true);
    try {
      await invoke("send_message", {
        accountId,
        to: toList,
        cc: ccList,
        bcc: bccList,
        subject,
        bodyText: finalPlainText,
        bodyHtml: finalHtml,
        inReplyTo: initialDraft.inReplyTo ?? null,
        references: initialDraft.references ?? null,
        attachments,
      });
      onSent();
    } catch (err) {
      setError(String(err));
    } finally {
      setSending(false);
    }
  };

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    await submitDraft();
  };

  const handleEditorKeyDown = (
    e: KeyboardEvent<HTMLDivElement | HTMLTextAreaElement>
  ) => {
    if (!(e.ctrlKey || e.metaKey)) return;
    if (e.key === "Enter") {
      e.preventDefault();
      void submitDraft();
      return;
    }
    if (editorMode !== "rich") return;
    const k = e.key.toLowerCase();
    if (k === "b") {
      e.preventDefault();
      execFormat("bold");
    } else if (k === "i") {
      e.preventDefault();
      execFormat("italic");
    } else if (k === "u") {
      e.preventDefault();
      execFormat("underline");
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-end justify-end bg-black/40 p-4 sm:items-center sm:justify-center">
      <div className="flex max-h-[90vh] w-full max-w-2xl flex-col rounded-lg border border-slate-200 bg-white shadow-2xl dark:border-slate-800 dark:bg-slate-900">
        <div className="flex items-center justify-between border-b border-slate-200 px-4 py-3 dark:border-slate-800">
          <h2 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
            {initialDraft.modeLabel}
          </h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded px-2 py-0.5 text-xs text-slate-500 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800"
          >
            Discard
          </button>
        </div>

        <form
          onSubmit={handleSubmit}
          className="flex flex-1 flex-col overflow-hidden"
        >
          <div className="space-y-2 border-b border-slate-200 px-4 py-3 text-xs dark:border-slate-800">
            <div className="flex items-center gap-2">
              <label className="w-12 shrink-0 font-medium text-slate-500 dark:text-slate-400">
                From
              </label>
              <select
                value={accountId}
                onChange={(e) => setAccountId(Number(e.target.value))}
                className="flex-1 rounded border border-slate-300 bg-white px-2 py-1 text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              >
                {accounts.map((acct) => (
                  <option key={acct.id} value={acct.id}>
                    {acct.email} ({acct.provider})
                  </option>
                ))}
              </select>
            </div>

            <div className="flex items-center gap-2">
              <label className="w-12 shrink-0 font-medium text-slate-500 dark:text-slate-400">
                To
              </label>
              <div className="relative flex-1">
                <input
                  type="text"
                  value={to}
                  onFocus={() => setActiveField("to")}
                  onBlur={() => setActiveField((f) => (f === "to" ? null : f))}
                  onKeyDown={(e) => handleRecipientKeyDown("to", e)}
                  onChange={(e) => setTo(e.target.value)}
                  placeholder="recipient@example.com, ..."
                  className="w-full rounded border border-slate-300 bg-white px-2 py-1 text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                />
                {renderSuggestions("to")}
              </div>
              {!showCcBcc && (
                <button
                  type="button"
                  onClick={() => setShowCcBcc(true)}
                  className="text-[11px] font-medium text-blue-600 hover:underline dark:text-blue-400"
                >
                  Cc/Bcc
                </button>
              )}
            </div>

            {showCcBcc && (
              <>
                <div className="flex items-center gap-2">
                  <label className="w-12 shrink-0 font-medium text-slate-500 dark:text-slate-400">
                    Cc
                  </label>
                  <div className="relative flex-1">
                    <input
                      type="text"
                      value={cc}
                      onFocus={() => setActiveField("cc")}
                      onBlur={() => setActiveField((f) => (f === "cc" ? null : f))}
                      onKeyDown={(e) => handleRecipientKeyDown("cc", e)}
                      onChange={(e) => setCc(e.target.value)}
                      placeholder="cc@example.com, ..."
                      className="w-full rounded border border-slate-300 bg-white px-2 py-1 text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                    />
                    {renderSuggestions("cc")}
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <label className="w-12 shrink-0 font-medium text-slate-500 dark:text-slate-400">
                    Bcc
                  </label>
                  <div className="relative flex-1">
                    <input
                      type="text"
                      value={bcc}
                      onFocus={() => setActiveField("bcc")}
                      onBlur={() => setActiveField((f) => (f === "bcc" ? null : f))}
                      onKeyDown={(e) => handleRecipientKeyDown("bcc", e)}
                      onChange={(e) => setBcc(e.target.value)}
                      placeholder="bcc@example.com, ..."
                      className="w-full rounded border border-slate-300 bg-white px-2 py-1 text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                    />
                    {renderSuggestions("bcc")}
                  </div>
                </div>
              </>
            )}

            <div className="flex items-center gap-2">
              <label className="w-12 shrink-0 font-medium text-slate-500 dark:text-slate-400">
                Subject
              </label>
              <input
                type="text"
                value={subject}
                onChange={(e) => setSubject(e.target.value)}
                placeholder="Subject"
                className="flex-1 rounded border border-slate-300 bg-white px-2 py-1 text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 bg-slate-50 px-4 py-1.5 text-xs dark:border-slate-800 dark:bg-slate-950/60">
            <div className="flex flex-wrap items-center gap-0.5">
              {editorMode === "rich" && (
                <>
                  <button
                    type="button"
                    title="Bold (Ctrl+B)"
                    onMouseDown={(e) => { e.preventDefault(); execFormat("bold"); }}
                    className="rounded px-2 py-0.5 font-bold hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    B
                  </button>
                  <button
                    type="button"
                    title="Italic (Ctrl+I)"
                    onMouseDown={(e) => { e.preventDefault(); execFormat("italic"); }}
                    className="rounded px-2 py-0.5 italic hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    I
                  </button>
                  <button
                    type="button"
                    title="Underline (Ctrl+U)"
                    onMouseDown={(e) => { e.preventDefault(); execFormat("underline"); }}
                    className="rounded px-2 py-0.5 underline hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    U
                  </button>
                  <button
                    type="button"
                    title="Strikethrough"
                    onMouseDown={(e) => { e.preventDefault(); execFormat("strikeThrough"); }}
                    className="rounded px-2 py-0.5 line-through hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    S
                  </button>
                  <span className="mx-1 h-4 w-px bg-slate-300 dark:bg-slate-700" />
                  <button
                    type="button"
                    title="Heading"
                    onMouseDown={(e) => { e.preventDefault(); execFormat("formatBlock", "H3"); }}
                    className="rounded px-1.5 py-0.5 text-[11px] font-semibold hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    H
                  </button>
                  <button
                    type="button"
                    title="Normal text"
                    onMouseDown={(e) => { e.preventDefault(); execFormat("formatBlock", "P"); }}
                    className="rounded px-1.5 py-0.5 text-[11px] hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    P
                  </button>
                  <button
                    type="button"
                    title="Bulleted list"
                    onMouseDown={(e) => { e.preventDefault(); execFormat("insertUnorderedList"); }}
                    className="rounded px-1.5 py-0.5 text-[11px] hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    • List
                  </button>
                  <button
                    type="button"
                    title="Numbered list"
                    onMouseDown={(e) => { e.preventDefault(); execFormat("insertOrderedList"); }}
                    className="rounded px-1.5 py-0.5 text-[11px] hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    1. List
                  </button>
                  <button
                    type="button"
                    title="Blockquote"
                    onMouseDown={(e) => { e.preventDefault(); execFormat("formatBlock", "BLOCKQUOTE"); }}
                    className="rounded px-1.5 py-0.5 text-[11px] hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    “”
                  </button>
                  <button
                    type="button"
                    title="Insert link"
                    onMouseDown={(e) => { e.preventDefault(); handleInsertLink(); }}
                    className="rounded px-1.5 py-0.5 text-[11px] text-blue-600 hover:bg-slate-200 dark:text-blue-400 dark:hover:bg-slate-800"
                  >
                    Link
                  </button>
                  <button
                    type="button"
                    title="Code block"
                    onMouseDown={(e) => { e.preventDefault(); execFormat("formatBlock", "PRE"); }}
                    className="rounded px-1.5 py-0.5 font-mono text-[11px] hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    &lt;/&gt;
                  </button>
                  <button
                    type="button"
                    title="Clear formatting"
                    onMouseDown={(e) => { e.preventDefault(); execFormat("removeFormat"); }}
                    className="rounded px-1.5 py-0.5 text-[11px] text-slate-500 hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    Clear
                  </button>
                </>
              )}
            </div>
            <div className="flex items-center gap-1.5">
              {aiEnabled && (
                <button
                  type="button"
                  disabled={aiDrafting}
                  onClick={() => void handleAiDraft()}
                  className="rounded border border-indigo-300 px-2 py-0.5 text-[11px] font-medium text-indigo-700 hover:bg-indigo-50 disabled:opacity-50 dark:border-indigo-700 dark:text-indigo-300 dark:hover:bg-indigo-950/40"
                >
                  {aiDrafting ? "Drafting…" : "AI Draft"}
                </button>
              )}
              <div className="flex rounded border border-slate-300 p-0.5 text-[11px] dark:border-slate-700">
              <button
                type="button"
                onClick={() => handleToggleMode("rich")}
                className={`rounded px-2 py-0.5 font-medium ${
                  editorMode === "rich"
                    ? "bg-blue-600 text-white"
                    : "text-slate-600 hover:bg-slate-200 dark:text-slate-300 dark:hover:bg-slate-800"
                }`}
              >
                Rich Text
              </button>
              <button
                type="button"
                onClick={() => handleToggleMode("plain")}
                className={`rounded px-2 py-0.5 font-medium ${
                  editorMode === "plain"
                    ? "bg-blue-600 text-white"
                    : "text-slate-600 hover:bg-slate-200 dark:text-slate-300 dark:hover:bg-slate-800"
                }`}
              >
                Plain Text
              </button>
            </div>
            </div>
          </div>

          <div
            className={`relative flex-1 overflow-y-auto p-4 ${
              isDragOver ? "bg-blue-50/70 dark:bg-blue-950/30" : ""
            }`}
            onDragOver={(e) => {
              e.preventDefault();
              setIsDragOver(true);
            }}
            onDragLeave={() => setIsDragOver(false)}
            onDrop={handleDrop}
          >
            {editorMode === "rich" ? (
              <div
                ref={editorRef}
                contentEditable
                suppressContentEditableWarning
                onInput={() => {
                  if (editorRef.current) setBodyText(editorRef.current.innerText);
                }}
                onKeyDown={handleEditorKeyDown}
                className="h-full min-h-[220px] w-full overflow-y-auto rounded border border-slate-200 bg-white p-2.5 text-sm leading-relaxed text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100 [&_blockquote]:border-l-2 [&_blockquote]:border-slate-300 [&_blockquote]:pl-3 [&_blockquote]:italic [&_h3]:text-base [&_h3]:font-semibold [&_ol]:list-decimal [&_ol]:pl-5 [&_pre]:rounded [&_pre]:bg-slate-100 [&_pre]:p-2 [&_pre]:font-mono [&_pre]:text-xs [&_ul]:list-disc [&_ul]:pl-5 dark:[&_pre]:bg-slate-900"
              />
            ) : (
              <textarea
                value={bodyText}
                onChange={(e) => setBodyText(e.target.value)}
                onKeyDown={handleEditorKeyDown}
                rows={12}
                placeholder="Write your message..."
                className="h-full min-h-[220px] w-full resize-none rounded border border-slate-200 bg-white p-2.5 text-sm text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            )}
            {isDragOver && (
              <div className="pointer-events-none absolute inset-4 flex items-center justify-center rounded border-2 border-dashed border-blue-500 bg-blue-50/80 text-xs font-semibold text-blue-700 dark:bg-blue-950/70 dark:text-blue-200">
                Drop files to attach
              </div>
            )}
          </div>

          {attachments.length > 0 && (
            <div className="flex flex-wrap gap-1.5 border-t border-slate-200 px-4 py-2 dark:border-slate-800">
              {attachments.map((att, idx) => (
                <span
                  key={`${att.filename}-${idx}`}
                  className="inline-flex items-center gap-1.5 rounded border border-slate-300 bg-slate-50 px-2 py-0.5 text-[11px] text-slate-700 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200"
                >
                  <span className="max-w-[180px] truncate">{att.filename}</span>
                  <span className="text-slate-400">
                    ({formatFileSize(att.bytes.length)})
                  </span>
                  <button
                    type="button"
                    onClick={() => handleRemoveAttachment(idx)}
                    className="text-slate-400 hover:text-red-500"
                    title="Remove attachment"
                  >
                    ×
                  </button>
                </span>
              ))}
            </div>
          )}

          {error && (
            <div className="border-t border-red-200 bg-red-50 px-4 py-2 text-xs text-red-700 dark:border-red-900 dark:bg-red-950/60 dark:text-red-300">
              {error}
            </div>
          )}

          <div className="flex items-center justify-between border-t border-slate-200 px-4 py-3 dark:border-slate-800">
            <label className="cursor-pointer rounded border border-slate-300 bg-white px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200 dark:hover:bg-slate-800">
              Attach files
              <input
                type="file"
                multiple
                onChange={handleFileChange}
                className="hidden"
              />
            </label>

            <div className="relative flex items-center gap-2">
              <button
                type="button"
                onClick={onClose}
                disabled={sending}
                className="rounded border border-slate-300 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={sending}
                onClick={() => setShowSchedule((v) => !v)}
                className="rounded border border-slate-300 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
              >
                Schedule ▾
              </button>
              {showSchedule && (
                <div className="absolute bottom-full right-0 z-30 mb-2 w-60 rounded-lg border border-slate-200 bg-white p-3 text-xs shadow-xl dark:border-slate-700 dark:bg-slate-900">
                  <button
                    type="button"
                    onClick={() => {
                      const d = new Date();
                      d.setDate(d.getDate() + 1);
                      d.setHours(9, 0, 0, 0);
                      void handleScheduleSend(d.toISOString());
                    }}
                    className="mb-2 w-full rounded border border-slate-200 px-2.5 py-1.5 text-left font-medium text-slate-800 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-100 dark:hover:bg-slate-800"
                  >
                    Tomorrow 9:00 AM
                  </button>
                  <label className="mb-1 block text-[11px] text-slate-500 dark:text-slate-400">
                    Custom date &amp; time
                  </label>
                  <input
                    type="datetime-local"
                    value={scheduleAt}
                    onChange={(e) => setScheduleAt(e.target.value)}
                    className="mb-2 w-full rounded border border-slate-300 bg-white px-2 py-1 text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                  />
                  <button
                    type="button"
                    onClick={() => {
                      const parsed = new Date(scheduleAt);
                      if (!Number.isNaN(parsed.getTime())) {
                        void handleScheduleSend(parsed.toISOString());
                      }
                    }}
                    className="w-full rounded bg-blue-600 px-2.5 py-1 font-medium text-white hover:bg-blue-700"
                  >
                    Confirm Schedule
                  </button>
                </div>
              )}
              <button
                type="submit"
                disabled={sending}
                className="rounded bg-blue-600 px-4 py-1.5 text-xs font-medium text-white hover:bg-blue-700 disabled:opacity-50"
              >
                {sending ? "Sending…" : "Send"}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}
