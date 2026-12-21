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
  const [folders, setFolders] = useState<FolderRecord[]>([]);
  const [selectedFolder, setSelectedFolder] = useState<string>("UNIFIED_INBOX");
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
    async (folderKey: string, folderList: FolderRecord[], query: string) => {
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

      const match = folderList.find((f) => f.name === folderKey);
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
      loadFolders()
        .then((latest) =>
          loadMessagesForSelection(selectedFolder, latest, debouncedQuery)
        )
        .catch((err) => setError(String(err)));
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch((err) => setError(String(err)));

    return () => {
      unlisten?.();
    };
  }, [selectedFolder, debouncedQuery, loadFolders, loadMessagesForSelection]);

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
      } else if (e.key === "Delete" && selectedMessage) {
        showToast(`Delete stub: UID #${selectedMessage.uid}`);
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [messages, selectedMessageId, selectedMessage]);

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-white text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      {hasCreds === false && !loading && (
        <div className="border-b border-amber-300 bg-amber-50 px-4 py-2 text-xs text-amber-900 dark:border-amber-900 dark:bg-amber-950/60 dark:text-amber-200">
          No Purelymail credentials found in GNOME Keyring (service{" "}
          <code>gnamail.purelymail</code>). Store <code>email</code> and{" "}
          <code>app_password</code> via Secret Service to sync live mail.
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

      {toast && (
        <div className="fixed right-4 bottom-4 rounded bg-slate-900 px-3 py-2 text-xs text-white shadow-lg dark:bg-slate-100 dark:text-slate-900">
          {toast}
        </div>
      )}
    </div>
  );
}

export default App;
