import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { CachedMessage, FolderRecord, SearchResult } from "./types/mail";
import { Sidebar, type AppSection } from "./components/Sidebar/Sidebar";
import {
  MessageList,
  type MessageListItem,
} from "./components/MessageList/MessageList";
import { ReadingPane } from "./components/ReadingPane/ReadingPane";

const PAGE_LIMIT = 50;

export function App() {
  const [hasCreds, setHasCreds] = useState<boolean | null>(null);
  const [hasGmailCreds, setHasGmailCreds] = useState<boolean | null>(null);
  const [gmailConnecting, setGmailConnecting] = useState<boolean>(false);
  const [showPmModal, setShowPmModal] = useState<boolean>(false);
  const [pmEmail, setPmEmail] = useState<string>("");
  const [pmPassword, setPmPassword] = useState<string>("");
  const [pmSaving, setPmSaving] = useState<boolean>(false);
  const [pmError, setPmError] = useState<string | null>(null);
  const [folders, setFolders] = useState<FolderRecord[]>([]);
  const [selectedFolder, setSelectedFolder] = useState<"UNIFIED_INBOX" | number>(
    "UNIFIED_INBOX"
  );
  const [messages, setMessages] = useState<MessageListItem[]>([]);
  const [selectedMessageId, setSelectedMessageId] = useState<number | null>(null);
  const [activeSection, setActiveSection] = useState<AppSection>("mail");
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [debouncedQuery, setDebouncedQuery] = useState<string>("");
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  const searchInputRef = useRef<HTMLInputElement>(null);

  const loadFolders = useCallback(async () => {
    const cached = await invoke<FolderRecord[]>("list_cached_folders");
    setFolders(cached);
    return cached;
  }, []);

  const loadMessagesForSelection = useCallback(
    async (
      folderKey: "UNIFIED_INBOX" | number,
      folderList: FolderRecord[],
      query: string
    ) => {
      const trimmed = query.trim();
      if (trimmed.length > 0) {
        const hits = await invoke<SearchResult[]>("search_messages", {
          query: trimmed,
          limit: PAGE_LIMIT,
        });
        setMessages(hits);
        setSelectedMessageId((prev) =>
          hits.some((m) => m.id === prev) ? prev : hits[0]?.id ?? null
        );
        return;
      }

      if (folderKey === "UNIFIED_INBOX") {
        const unified = await invoke<CachedMessage[]>(
          "get_unified_inbox_messages",
          { limit: PAGE_LIMIT, offset: 0 }
        );
        setMessages(unified);
        setSelectedMessageId((prev) =>
          unified.some((m) => m.id === prev) ? prev : unified[0]?.id ?? null
        );
        return;
      }

      const match = folderList.find((f) => f.id === folderKey);
      if (!match) {
        setMessages([]);
        setSelectedMessageId(null);
        return;
      }

      const cached = await invoke<CachedMessage[]>("get_cached_messages", {
        folderId: match.id,
        limit: PAGE_LIMIT,
        offset: 0,
      });
      setMessages(cached);
      setSelectedMessageId((prev) =>
        cached.some((m) => m.id === prev) ? prev : cached[0]?.id ?? null
      );
    },
    []
  );

  // Debounce search query (200ms) for FTS5 search
  useEffect(() => {
    const timer = window.setTimeout(() => {
      setDebouncedQuery(searchQuery);
    }, 200);
    return () => window.clearTimeout(timer);
  }, [searchQuery]);

  // Initial credentials check + load cached folders
  useEffect(() => {
    setLoading(true);
    Promise.all([
      invoke<boolean>("check_purelymail_credentials"),
      invoke<boolean>("check_gmail_credentials"),
    ])
      .then(([pm, gm]) => {
        setHasCreds(pm);
        setHasGmailCreds(gm);
      })
      .catch((err) => setError(String(err)))
      .then(() => loadFolders())
      .catch((err) => setError(String(err)))
      .finally(() => setLoading(false));
  }, [loadFolders]);

  const handleSavePurelymail = useCallback(
    async (e: React.FormEvent) => {
      e.preventDefault();
      if (!pmEmail.trim() || !pmPassword) {
        setPmError("Email and app password are required.");
        return;
      }
      setPmSaving(true);
      setPmError(null);
      try {
        await invoke("save_purelymail_credentials", {
          email: pmEmail.trim(),
          appPassword: pmPassword,
        });
        setHasCreds(true);
        setShowPmModal(false);
        setPmPassword("");
        showToast(`Connected Purelymail: ${pmEmail.trim()}`);
        const latest = await loadFolders();
        await loadMessagesForSelection(selectedFolder, latest, debouncedQuery);
      } catch (err) {
        setPmError(String(err));
      } finally {
        setPmSaving(false);
      }
    },
    [pmEmail, pmPassword, selectedFolder, debouncedQuery, loadFolders, loadMessagesForSelection]
  );

  const handleConnectGmail = useCallback(async () => {
    setGmailConnecting(true);
    setError(null);
    try {
      const email = await invoke<string>("start_gmail_oauth");
      setHasGmailCreds(true);
      showToast(`Connected Gmail: ${email}`);
      const latest = await loadFolders();
      await loadMessagesForSelection(selectedFolder, latest, debouncedQuery);
    } catch (err) {
      setError(String(err));
    } finally {
      setGmailConnecting(false);
    }
  }, [selectedFolder, debouncedQuery, loadFolders, loadMessagesForSelection]);

  // Reload messages whenever selectedFolder, folders, or debouncedQuery changes
  useEffect(() => {
    loadMessagesForSelection(selectedFolder, folders, debouncedQuery).catch(
      (err) => setError(String(err))
    );
  }, [selectedFolder, folders, debouncedQuery, loadMessagesForSelection]);

  // Subscribe to background sync `mail:updated` events
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen("mail:updated", () => {
      loadFolders().catch((err) => setError(String(err)));
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch((err) => setError(String(err)));

    return () => {
      unlisten?.();
    };
  }, [loadFolders]);

  const selectedMessage = useMemo(
    () => messages.find((m) => m.id === selectedMessageId) ?? null,
    [messages, selectedMessageId]
  );

  const showToast = (msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast(null), 2000);
  };

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.isContentEditable;

      if (e.key === "/" && !inInput) {
        e.preventDefault();
        searchInputRef.current?.focus();
        return;
      }
      if (inInput) return;

      if (e.key === "j" || e.key === "k") {
        if (messages.length === 0) return;
        const idx = messages.findIndex((m) => m.id === selectedMessageId);
        const nextIdx =
          e.key === "j"
            ? Math.min(messages.length - 1, idx + 1)
            : Math.max(0, idx - 1);
        setSelectedMessageId(messages[nextIdx].id);
      } else if (e.key === "r" && selectedMessage) {
        showToast(`Reply stub: ${selectedMessage.subject}`);
      } else if (
        (e.key === "Delete" || e.key === "Backspace") &&
        selectedMessage
      ) {
        showToast(`Delete stub: UID #${selectedMessage.uid}`);
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [messages, selectedMessageId, selectedMessage]);

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-white text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      {hasCreds === false && !loading && (
        <div className="flex items-center justify-between border-b border-amber-300 bg-amber-50 px-4 py-2 text-xs text-amber-900 dark:border-amber-900 dark:bg-amber-950/60 dark:text-amber-200">
          <span>
            No Purelymail credentials found in keyring (service{" "}
            <code>gnamail.purelymail</code>).
          </span>
          <button
            type="button"
            onClick={() => {
              setPmError(null);
              setShowPmModal(true);
            }}
            className="rounded bg-amber-600 px-2.5 py-1 font-medium text-white hover:bg-amber-700"
          >
            Connect Purelymail
          </button>
        </div>
      )}

      {error && (
        <div className="border-b border-red-300 bg-red-50 px-4 py-2 text-xs text-red-900 dark:border-red-900 dark:bg-red-950/60 dark:text-red-200">
          {error}
        </div>
      )}

      <div className="grid min-h-0 flex-1 grid-cols-[220px_340px_1fr]">
        <Sidebar
          folders={folders}
          selectedFolder={selectedFolder}
          onSelectFolder={setSelectedFolder}
          activeSection={activeSection}
          onSelectSection={setActiveSection}
          purelymailConnected={hasCreds}
          onOpenPurelymailModal={() => {
            setPmError(null);
            setShowPmModal(true);
          }}
          gmailConnected={hasGmailCreds}
          gmailConnecting={gmailConnecting}
          onConnectGmail={handleConnectGmail}
        />

        {activeSection === "mail" ? (
          <>
            <MessageList
              messages={messages}
              selectedMessageId={selectedMessageId}
              onSelect={setSelectedMessageId}
              searchQuery={searchQuery}
              onSearchChange={setSearchQuery}
              searchInputRef={searchInputRef}
              loading={loading}
            />
            <ReadingPane
              message={selectedMessage}
              onReply={() =>
                selectedMessage &&
                showToast(`Reply stub: ${selectedMessage.subject}`)
              }
              onDelete={() =>
                selectedMessage &&
                showToast(`Delete stub: UID #${selectedMessage.uid}`)
              }
            />
          </>
        ) : (
          <div className="col-span-2 flex items-center justify-center bg-slate-50 text-sm text-slate-500 dark:bg-slate-900 dark:text-slate-400">
            {activeSection === "calendar"
              ? "Calendar view (Week 3 — CalDAV / iCalendar)"
              : "Contacts view (upcoming)"}
          </div>
        )}
      </div>

      {showPmModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleSavePurelymail}
            className="w-full max-w-sm rounded-lg border border-slate-200 bg-white p-5 shadow-xl dark:border-slate-700 dark:bg-slate-900"
          >
            <h2 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
              Connect Purelymail
            </h2>
            <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
              Credentials are stored securely in your OS keyring (
              <code>gnamail.purelymail</code>).
            </p>
            {pmError && (
              <div className="mt-3 rounded border border-red-300 bg-red-50 px-2.5 py-1.5 text-xs text-red-800 dark:border-red-900 dark:bg-red-950/60 dark:text-red-200">
                {pmError}
              </div>
            )}
            <label className="mt-3 block text-xs font-medium text-slate-700 dark:text-slate-300">
              Email
              <input
                type="email"
                required
                autoFocus
                value={pmEmail}
                onChange={(e) => setPmEmail(e.target.value)}
                placeholder="you@example.com"
                className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900 outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </label>
            <label className="mt-3 block text-xs font-medium text-slate-700 dark:text-slate-300">
              App Password
              <input
                type="password"
                required
                value={pmPassword}
                onChange={(e) => setPmPassword(e.target.value)}
                placeholder="••••••••••••••••"
                className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900 outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </label>
            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                disabled={pmSaving}
                onClick={() => setShowPmModal(false)}
                className="rounded border border-slate-300 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={pmSaving}
                className="rounded bg-blue-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-blue-700 disabled:opacity-50"
              >
                {pmSaving ? "Connecting..." : "Save & Sync"}
              </button>
            </div>
          </form>
        </div>
      )}

      {toast && (
        <div className="fixed right-4 bottom-4 rounded bg-slate-900 px-3 py-2 text-xs text-white shadow-lg dark:bg-slate-100 dark:text-slate-900">
          {toast}
        </div>
      )}
    </div>
  );
}

export default App;
