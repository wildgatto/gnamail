import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AccountRecord,
  CachedMessage,
  FolderRecord,
  SearchResult,
} from "./types/mail";
import { Sidebar, type AppSection } from "./components/Sidebar/Sidebar";
import {
  MessageList,
  type MessageListItem,
} from "./components/MessageList/MessageList";
import { ReadingPane } from "./components/ReadingPane/ReadingPane";

const PAGE_LIMIT = 50;

const IMAP_PRESETS = [
  { id: "custom", label: "Custom IMAP", host: "", port: 993 },
  { id: "purelymail", label: "Purelymail", host: "imap.purelymail.com", port: 993 },
  { id: "fastmail", label: "Fastmail", host: "imap.fastmail.com", port: 993 },
  { id: "icloud", label: "iCloud Mail", host: "imap.mail.me.com", port: 993 },
] as const;

export function App() {
  const [accounts, setAccounts] = useState<AccountRecord[]>([]);
  const [gmailConnecting, setGmailConnecting] = useState<boolean>(false);
  const [showAddModal, setShowAddModal] = useState<boolean>(false);
  const [addMode, setAddMode] = useState<"imap" | "gmail">("imap");
  const [presetId, setPresetId] = useState<string>("custom");
  const [imapEmail, setImapEmail] = useState<string>("");
  const [imapPassword, setImapPassword] = useState<string>("");
  const [imapHost, setImapHost] = useState<string>("");
  const [imapPort, setImapPort] = useState<number>(993);
  const [addSaving, setAddSaving] = useState<boolean>(false);
  const [addError, setAddError] = useState<string | null>(null);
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

  const loadAccounts = useCallback(async () => {
    const list = await invoke<AccountRecord[]>("list_accounts");
    setAccounts(list);
    return list;
  }, []);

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

  // Initial accounts + cached folders load
  useEffect(() => {
    setLoading(true);
    Promise.all([loadAccounts(), loadFolders()])
      .catch((err) => setError(String(err)))
      .finally(() => setLoading(false));
  }, [loadAccounts, loadFolders]);

  const handlePresetChange = (id: string) => {
    setPresetId(id);
    const preset = IMAP_PRESETS.find((p) => p.id === id);
    if (preset && preset.id !== "custom") {
      setImapHost(preset.host);
      setImapPort(preset.port);
    }
  };

  const handleAddImapAccount = useCallback(
    async (e: React.FormEvent) => {
      e.preventDefault();
      if (!imapEmail.trim() || !imapPassword || !imapHost.trim()) {
        setAddError("Email, password, and IMAP host are required.");
        return;
      }
      setAddSaving(true);
      setAddError(null);
      try {
        const acct = await invoke<AccountRecord>("add_imap_account", {
          email: imapEmail.trim(),
          password: imapPassword,
          imapHost: imapHost.trim(),
          imapPort: Number(imapPort) || 993,
          displayName: null,
        });
        setShowAddModal(false);
        setImapPassword("");
        showToast(`Connected ${acct.email}`);
        await loadAccounts();
        const latest = await loadFolders();
        await loadMessagesForSelection(selectedFolder, latest, debouncedQuery);
      } catch (err) {
        setAddError(String(err));
      } finally {
        setAddSaving(false);
      }
    },
    [
      imapEmail,
      imapPassword,
      imapHost,
      imapPort,
      selectedFolder,
      debouncedQuery,
      loadAccounts,
      loadFolders,
      loadMessagesForSelection,
    ]
  );

  const handleConnectGmail = useCallback(async () => {
    setGmailConnecting(true);
    setAddError(null);
    setError(null);
    try {
      const email = await invoke<string>("start_gmail_oauth");
      setShowAddModal(false);
      showToast(`Connected Gmail: ${email}`);
      await loadAccounts();
      const latest = await loadFolders();
      await loadMessagesForSelection(selectedFolder, latest, debouncedQuery);
    } catch (err) {
      setAddError(String(err));
      setError(String(err));
    } finally {
      setGmailConnecting(false);
    }
  }, [
    selectedFolder,
    debouncedQuery,
    loadAccounts,
    loadFolders,
    loadMessagesForSelection,
  ]);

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
      {accounts.length === 0 && !loading && (
        <div className="flex items-center justify-between border-b border-amber-300 bg-amber-50 px-4 py-2 text-xs text-amber-900 dark:border-amber-900 dark:bg-amber-950/60 dark:text-amber-200">
          <span>No email accounts configured yet.</span>
          <button
            type="button"
            onClick={() => {
              setAddError(null);
              setShowAddModal(true);
            }}
            className="rounded bg-amber-600 px-2.5 py-1 font-medium text-white hover:bg-amber-700"
          >
            Add Account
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
          accounts={accounts}
          folders={folders}
          selectedFolder={selectedFolder}
          onSelectFolder={setSelectedFolder}
          activeSection={activeSection}
          onSelectSection={setActiveSection}
          onOpenAddAccount={() => {
            setAddError(null);
            setShowAddModal(true);
          }}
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

      {showAddModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <div className="w-full max-w-sm rounded-lg border border-slate-200 bg-white p-5 shadow-xl dark:border-slate-700 dark:bg-slate-900">
            <h2 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
              Add Account
            </h2>

            <div className="mt-3 flex rounded border border-slate-200 p-0.5 text-xs dark:border-slate-700">
              <button
                type="button"
                onClick={() => {
                  setAddMode("imap");
                  setAddError(null);
                }}
                className={`flex-1 rounded py-1 font-medium ${
                  addMode === "imap"
                    ? "bg-blue-600 text-white"
                    : "text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
                }`}
              >
                IMAP
              </button>
              <button
                type="button"
                onClick={() => {
                  setAddMode("gmail");
                  setAddError(null);
                }}
                className={`flex-1 rounded py-1 font-medium ${
                  addMode === "gmail"
                    ? "bg-blue-600 text-white"
                    : "text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
                }`}
              >
                Gmail (OAuth2)
              </button>
            </div>

            {addError && (
              <div className="mt-3 rounded border border-red-300 bg-red-50 px-2.5 py-1.5 text-xs text-red-800 dark:border-red-900 dark:bg-red-950/60 dark:text-red-200">
                {addError}
              </div>
            )}

            {addMode === "imap" ? (
              <form onSubmit={handleAddImapAccount} className="mt-3 space-y-2.5">
                <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                  Provider Preset
                  <select
                    value={presetId}
                    onChange={(e) => handlePresetChange(e.target.value)}
                    className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900 outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                  >
                    {IMAP_PRESETS.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.label}
                      </option>
                    ))}
                  </select>
                </label>

                <div className="grid grid-cols-[1fr_84px] gap-2">
                  <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                    IMAP Host
                    <input
                      type="text"
                      required
                      value={imapHost}
                      onChange={(e) => setImapHost(e.target.value)}
                      placeholder="imap.example.com"
                      className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900 outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                    />
                  </label>
                  <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                    Port
                    <input
                      type="number"
                      required
                      value={imapPort}
                      onChange={(e) => setImapPort(Number(e.target.value))}
                      className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900 outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                    />
                  </label>
                </div>

                <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                  Email
                  <input
                    type="email"
                    required
                    value={imapEmail}
                    onChange={(e) => setImapEmail(e.target.value)}
                    placeholder="you@example.com"
                    className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900 outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                  />
                </label>

                <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                  Password / App Password
                  <input
                    type="password"
                    required
                    value={imapPassword}
                    onChange={(e) => setImapPassword(e.target.value)}
                    placeholder="••••••••••••••••"
                    className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900 outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                  />
                </label>

                <div className="flex justify-end gap-2 pt-2">
                  <button
                    type="button"
                    disabled={addSaving}
                    onClick={() => setShowAddModal(false)}
                    className="rounded border border-slate-300 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
                  >
                    Cancel
                  </button>
                  <button
                    type="submit"
                    disabled={addSaving}
                    className="rounded bg-blue-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-blue-700 disabled:opacity-50"
                  >
                    {addSaving ? "Verifying..." : "Verify & Add"}
                  </button>
                </div>
              </form>
            ) : (
              <div className="mt-3 space-y-3 text-xs text-slate-600 dark:text-slate-300">
                <p>
                  Sign in with Google via OAuth2 + PKCE. Tokens are stored securely
                  in your OS keyring (<code>gnamail.gmail</code>).
                </p>
                <div className="flex justify-end gap-2 pt-1">
                  <button
                    type="button"
                    disabled={gmailConnecting}
                    onClick={() => setShowAddModal(false)}
                    className="rounded border border-slate-300 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
                  >
                    Cancel
                  </button>
                  <button
                    type="button"
                    disabled={gmailConnecting}
                    onClick={handleConnectGmail}
                    className="rounded bg-blue-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-blue-700 disabled:opacity-50"
                  >
                    {gmailConnecting ? "Waiting for browser..." : "Connect with Google"}
                  </button>
                </div>
              </div>
            )}
          </div>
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
