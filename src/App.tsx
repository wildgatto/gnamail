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
import { Composer, type ComposerDraft } from "./components/Composer/Composer";
import { CalendarView } from "./components/CalendarView/CalendarView";
import { ContactsView } from "./components/ContactsView/ContactsView";
import {
  SettingsModal,
  type ThemeMode,
} from "./components/Settings/SettingsModal";
import {
  CommandPalette,
  type PaletteAction,
} from "./components/CommandPalette/CommandPalette";

const PAGE_LIMIT = 50;

const IMAP_PRESETS = [
  { id: "custom", label: "Custom IMAP", host: "", port: 993, caldavUrl: "" },
  {
    id: "gmail-app-password",
    label: "Gmail (App Password)",
    host: "imap.gmail.com",
    port: 993,
    caldavUrl: "",
  },
  {
    id: "purelymail",
    label: "Purelymail",
    host: "imap.purelymail.com",
    port: 993,
    caldavUrl: "https://purelymail.com/dav/",
  },
  {
    id: "fastmail",
    label: "Fastmail",
    host: "imap.fastmail.com",
    port: 993,
    caldavUrl: "https://caldav.fastmail.com/dav/",
  },
  {
    id: "icloud",
    label: "iCloud Mail",
    host: "imap.mail.me.com",
    port: 993,
    caldavUrl: "https://caldav.icloud.com/",
  },
] as const;

export function App() {
  const [accounts, setAccounts] = useState<AccountRecord[]>([]);
  const [gmailConnecting, setGmailConnecting] = useState<boolean>(false);
  const [gmailOAuthConfigured, setGmailOAuthConfigured] =
    useState<boolean>(false);
  const [showGmailOAuthFields, setShowGmailOAuthFields] =
    useState<boolean>(false);
  const [gmailClientId, setGmailClientId] = useState<string>("");
  const [gmailClientSecret, setGmailClientSecret] = useState<string>("");
  const [gmailAppEmail, setGmailAppEmail] = useState<string>("");
  const [gmailAppPassword, setGmailAppPassword] = useState<string>("");
  const [showAdvancedOAuth, setShowAdvancedOAuth] = useState<boolean>(false);
  const [showAddModal, setShowAddModal] = useState<boolean>(false);
  const [addMode, setAddMode] = useState<"imap" | "gmail">("imap");
  const [presetId, setPresetId] = useState<string>("custom");
  const [imapEmail, setImapEmail] = useState<string>("");
  const [imapPassword, setImapPassword] = useState<string>("");
  const [imapHost, setImapHost] = useState<string>("");
  const [imapPort, setImapPort] = useState<number>(993);
  const [caldavUrl, setCaldavUrl] = useState<string>("");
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
  const [composerDraft, setComposerDraft] = useState<ComposerDraft | null>(null);
  const [showSettings, setShowSettings] = useState<boolean>(false);
  const [showPalette, setShowPalette] = useState<boolean>(false);
  const [syncing, setSyncing] = useState<boolean>(false);
  const [undoSendDelaySec, setUndoSendDelaySec] = useState<number>(() => {
    const raw = window.localStorage.getItem("gnamail.undoSendDelaySec");
    const n = raw !== null ? Number(raw) : 5;
    return n === 0 || n === 5 || n === 10 ? n : 5;
  });

  useEffect(() => {
    window.localStorage.setItem("gnamail.undoSendDelaySec", String(undoSendDelaySec));
  }, [undoSendDelaySec]);
  const [theme, setTheme] = useState<ThemeMode>(() => {
    const saved = window.localStorage.getItem("gnamail.theme");
    return saved === "light" || saved === "dark" || saved === "system"
      ? saved
      : "system";
  });
  const [loadingOlder, setLoadingOlder] = useState<boolean>(false);
  const [alwaysLoadRemoteImages, setAlwaysLoadRemoteImages] = useState<boolean>(
    () => window.localStorage.getItem("gnamail.alwaysLoadRemoteImages") === "true"
  );

  useEffect(() => {
    window.localStorage.setItem(
      "gnamail.alwaysLoadRemoteImages",
      String(alwaysLoadRemoteImages)
    );
  }, [alwaysLoadRemoteImages]);

  useEffect(() => {
    if (showAddModal && addMode === "gmail") {
      invoke<boolean>("has_gmail_oauth_config")
        .then((ok) => {
          setGmailOAuthConfigured(ok);
          if (!ok) setShowGmailOAuthFields(true);
        })
        .catch(() => {
          setGmailOAuthConfigured(false);
          setShowGmailOAuthFields(true);
        });
    }
  }, [showAddModal, addMode]);

  useEffect(() => {
    window.localStorage.setItem("gnamail.theme", theme);
    const root = document.documentElement;
    const prefersDark =
      window.matchMedia &&
      window.matchMedia("(prefers-color-scheme: dark)").matches;
    const isDark = theme === "dark" || (theme === "system" && prefersDark);
    root.classList.toggle("dark", isDark);
  }, [theme]);
  const [sidebarWidth, setSidebarWidth] = useState<number>(() => {
    const saved = Number(window.localStorage.getItem("gnamail.sidebarWidth"));
    return Number.isFinite(saved) && saved >= 160 && saved <= 380 ? saved : 220;
  });
  const [listWidth, setListWidth] = useState<number>(() => {
    const saved = Number(window.localStorage.getItem("gnamail.listWidth"));
    return Number.isFinite(saved) && saved >= 240 && saved <= 560 ? saved : 340;
  });

  useEffect(() => {
    window.localStorage.setItem("gnamail.sidebarWidth", String(sidebarWidth));
  }, [sidebarWidth]);

  useEffect(() => {
    window.localStorage.setItem("gnamail.listWidth", String(listWidth));
  }, [listWidth]);

  const startResize = useCallback(
    (pane: "sidebar" | "list", e: React.MouseEvent) => {
      e.preventDefault();
      const startX = e.clientX;
      const startSize = pane === "sidebar" ? sidebarWidth : listWidth;
      const onMove = (ev: MouseEvent) => {
        const delta = ev.clientX - startX;
        if (pane === "sidebar") {
          setSidebarWidth(Math.min(380, Math.max(160, startSize + delta)));
        } else {
          setListWidth(Math.min(560, Math.max(240, startSize + delta)));
        }
      };
      const onUp = () => {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
      };
      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", onUp);
    },
    [sidebarWidth, listWidth]
  );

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
      setCaldavUrl(preset.caldavUrl);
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
          caldavUrl: caldavUrl.trim() || null,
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
      caldavUrl,
      selectedFolder,
      debouncedQuery,
      loadAccounts,
      loadFolders,
      loadMessagesForSelection,
    ]
  );

  const handleConnectGmailAppPassword = useCallback(
    async (e: React.FormEvent) => {
      e.preventDefault();
      const email = gmailAppEmail.trim();
      const cleanedPassword = gmailAppPassword.replace(/\s+/g, "");
      if (!email || !cleanedPassword) {
        setAddError("Gmail address and 16-character App Password are required.");
        return;
      }
      setAddSaving(true);
      setAddError(null);
      try {
        const acct = await invoke<AccountRecord>("add_imap_account", {
          email,
          password: cleanedPassword,
          imapHost: "imap.gmail.com",
          imapPort: 993,
          smtpHost: "smtp.gmail.com",
          smtpPort: 465,
          caldavUrl: `https://apidata.googleusercontent.com/caldav/v2/${encodeURIComponent(email)}/events`,
          displayName: null,
        });
        setShowAddModal(false);
        setGmailAppPassword("");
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
      gmailAppEmail,
      gmailAppPassword,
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
      const trimmedId = gmailClientId.trim();
      if (trimmedId) {
        await invoke("save_gmail_oauth_config", {
          clientId: trimmedId,
          clientSecret: gmailClientSecret.trim() || null,
        });
        setGmailOAuthConfigured(true);
      } else if (!gmailOAuthConfigured) {
        setAddError("Please enter your Google OAuth Client ID first.");
        setShowGmailOAuthFields(true);
        setGmailConnecting(false);
        return;
      }
      const email = await invoke<string>("start_gmail_oauth");
      setShowAddModal(false);
      setGmailClientSecret("");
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
    gmailClientId,
    gmailClientSecret,
    gmailOAuthConfigured,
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

  const activeFolderRecord = useMemo(
    () =>
      selectedFolder === "UNIFIED_INBOX"
        ? null
        : folders.find((f) => f.id === selectedFolder) ?? null,
    [selectedFolder, folders]
  );
  const isTrashFolder = activeFolderRecord?.role === "trash";

  const selectedMessage = useMemo(
    () => messages.find((m) => m.id === selectedMessageId) ?? null,
    [messages, selectedMessageId]
  );

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast(null), 2000);
  }, []);

  const handleMarkRead = useCallback(
    async (messageId: number, isRead: boolean, toastMsg?: string) => {
      setMessages((prev) =>
        prev.map((m) => (m.id === messageId ? { ...m, is_read: isRead } : m))
      );
      try {
        await invoke("mark_message_read", { messageId, isRead });
        if (toastMsg) showToast(toastMsg);
        void loadFolders();
      } catch (err) {
        setError(String(err));
      }
    },
    [loadFolders, showToast]
  );

  const handleToggleFlag = useCallback(
    async (messageId: number, nextFlagged: boolean) => {
      setMessages((prev) =>
        prev.map((m) =>
          m.id === messageId ? { ...m, is_flagged: nextFlagged } : m
        )
      );
      try {
        await invoke("toggle_message_flag", {
          messageId,
          isFlagged: nextFlagged,
        });
        showToast(nextFlagged ? "Flagged message" : "Unflagged message");
      } catch (err) {
        setError(String(err));
      }
    },
    [showToast]
  );

  const removeMessageOptimistically = useCallback((messageId: number) => {
    setMessages((prev) => {
      const idx = prev.findIndex((m) => m.id === messageId);
      const next = prev.filter((m) => m.id !== messageId);
      setSelectedMessageId((curr) => {
        if (curr !== messageId) return curr;
        return next[Math.min(idx, next.length - 1)]?.id ?? null;
      });
      return next;
    });
  }, []);

  const handleArchiveMessage = useCallback(
    async (messageId: number) => {
      removeMessageOptimistically(messageId);
      try {
        await invoke("archive_message", { messageId });
        showToast("Archived");
        void loadFolders();
      } catch (err) {
        setError(String(err));
      }
    },
    [loadFolders, removeMessageOptimistically, showToast]
  );

  const handleDeleteMessage = useCallback(
    async (messageId: number) => {
      removeMessageOptimistically(messageId);
      try {
        await invoke("delete_message", { messageId });
        showToast(isTrashFolder ? "Deleted forever" : "Moved to Trash");
        void loadFolders();
      } catch (err) {
        setError(String(err));
      }
    },
    [isTrashFolder, loadFolders, removeMessageOptimistically, showToast]
  );

  const handleEmptyTrash = useCallback(async () => {
    if (selectedFolder === "UNIFIED_INBOX" || !isTrashFolder) return;
    try {
      await invoke("empty_trash", { folderId: selectedFolder });
      showToast("Trash emptied");
      const latest = await loadFolders();
      await loadMessagesForSelection(selectedFolder, latest, debouncedQuery);
    } catch (err) {
      setError(String(err));
    }
  }, [
    selectedFolder,
    isTrashFolder,
    loadFolders,
    loadMessagesForSelection,
    debouncedQuery,
    showToast,
  ]);

  const openComposer = useCallback(() => {
    const defaultAccount = accounts[0];
    if (!defaultAccount) {
      setAddError(null);
      setShowAddModal(true);
      return;
    }
    const sig = defaultAccount.signature?.trim();
    setComposerDraft({
      accountId: defaultAccount.id,
      to: "",
      cc: "",
      bcc: "",
      subject: "",
      bodyText: sig ? `\n\n--\n${sig}` : "",
      modeLabel: "New Message",
    });
  }, [accounts]);

  const openReplyComposer = useCallback(
    (mode: "reply" | "reply_all" | "forward") => {
      if (!selectedMessage) return;
      const acctId =
        "account_id" in selectedMessage &&
        typeof selectedMessage.account_id === "number"
          ? selectedMessage.account_id
          : accounts[0]?.id;
      if (!acctId) return;

      const acct = accounts.find((a) => a.id === acctId);
      const sig = acct?.signature?.trim();
      const sigBlock = sig ? `\n\n--\n${sig}` : "";
      const baseSubject = selectedMessage.subject || "";
      const quoted = `${sigBlock}\n\n--- On ${selectedMessage.date_utc}, ${selectedMessage.from_addr} wrote: ---\n${selectedMessage.snippet ? `> ${selectedMessage.snippet}` : ""}`;

      if (mode === "forward") {
        const subject = baseSubject.toLowerCase().startsWith("fwd:")
          ? baseSubject
          : `Fwd: ${baseSubject}`;
        setComposerDraft({
          accountId: acctId,
          to: "",
          cc: "",
          bcc: "",
          subject,
          bodyText: quoted,
          modeLabel: "Forward Message",
        });
      } else {
        const subject = baseSubject.toLowerCase().startsWith("re:")
          ? baseSubject
          : `Re: ${baseSubject}`;
        setComposerDraft({
          accountId: acctId,
          to: selectedMessage.from_addr,
          cc: "",
          bcc: "",
          subject,
          bodyText: quoted,
          modeLabel: mode === "reply_all" ? "Reply All" : "Reply",
        });
      }
    },
    [accounts, selectedMessage]
  );

  // Automatically mark unread message as read when opened
  useEffect(() => {
    if (selectedMessage && !selectedMessage.is_read) {
      void handleMarkRead(selectedMessage.id, true);
    }
  }, [selectedMessage?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setShowPalette((prev) => !prev);
        return;
      }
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
      } else if (e.key === "c") {
        openComposer();
      } else if (e.key === "r" && selectedMessage) {
        openReplyComposer("reply");
      } else if (e.key === "e" && selectedMessage) {
        void handleArchiveMessage(selectedMessage.id);
      } else if (e.key === "u" && selectedMessage) {
        void handleMarkRead(
          selectedMessage.id,
          !selectedMessage.is_read,
          selectedMessage.is_read ? "Marked unread" : "Marked read"
        );
      } else if (
        (e.key === "Delete" || e.key === "Backspace") &&
        selectedMessage
      ) {
        void handleDeleteMessage(selectedMessage.id);
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    messages,
    selectedMessageId,
    selectedMessage,
    handleArchiveMessage,
    handleDeleteMessage,
    handleMarkRead,
    openComposer,
    openReplyComposer,
  ]);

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

      <div
        className="grid min-h-0 flex-1"
        style={{
          gridTemplateColumns:
            activeSection === "mail"
              ? `${sidebarWidth}px 4px ${listWidth}px 4px minmax(0, 1fr)`
              : `${sidebarWidth}px 4px minmax(0, 1fr)`,
        }}
      >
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
          onOpenSettings={() => setShowSettings(true)}
          onSyncNow={() => {
            setSyncing(true);
            invoke("trigger_sync")
              .then(async () => {
                await loadFolders();
                showToast("Sync complete");
              })
              .catch((err) => setError(String(err)))
              .finally(() => setSyncing(false));
          }}
          syncing={syncing}
          onCompose={openComposer}
        />

        <div
          role="separator"
          aria-orientation="vertical"
          onMouseDown={(e) => startResize("sidebar", e)}
          className="cursor-col-resize bg-slate-200 transition-colors hover:bg-blue-400 dark:bg-slate-800 dark:hover:bg-blue-600"
        />

        {activeSection === "mail" ? (
          <>
            <MessageList
              messages={messages}
              selectedMessageId={selectedMessageId}
              onSelect={setSelectedMessageId}
              onToggleFlag={handleToggleFlag}
              onBulkAction={async (ids, action) => {
                for (const id of ids) {
                  if (action === "mark_read") {
                    await handleMarkRead(id, true, "");
                  } else if (action === "mark_unread") {
                    await handleMarkRead(id, false, "");
                  } else if (action === "flag") {
                    await handleToggleFlag(id, true);
                  } else if (action === "archive") {
                    await handleArchiveMessage(id);
                  } else if (action === "delete") {
                    await handleDeleteMessage(id);
                  }
                }
                showToast(`Applied ${action.replace("_", " ")} to ${ids.length} message(s)`);
              }}
              searchQuery={searchQuery}
              onSearchChange={setSearchQuery}
              searchInputRef={searchInputRef}
              loading={loading}
              loadingOlder={loadingOlder}
              isTrash={isTrashFolder}
              onEmptyTrash={isTrashFolder ? handleEmptyTrash : undefined}
              onLoadOlder={
                selectedFolder !== "UNIFIED_INBOX"
                  ? async () => {
                      setLoadingOlder(true);
                      try {
                        const fetched = await invoke<number>(
                          "load_older_messages",
                          { folderId: selectedFolder }
                        );
                        showToast(
                          fetched > 0
                            ? `Loaded ${fetched} older messages`
                            : "No older messages"
                        );
                        const latest = await loadFolders();
                        await loadMessagesForSelection(
                          selectedFolder,
                          latest,
                          debouncedQuery
                        );
                      } catch (err) {
                        setError(String(err));
                      } finally {
                        setLoadingOlder(false);
                      }
                    }
                  : undefined
              }
            />
            <div
              role="separator"
              aria-orientation="vertical"
              onMouseDown={(e) => startResize("list", e)}
              className="cursor-col-resize bg-slate-200 transition-colors hover:bg-blue-400 dark:bg-slate-800 dark:hover:bg-blue-600"
            />
            <ReadingPane
              message={selectedMessage}
              onReply={() => openReplyComposer("reply")}
              onReplyAll={() => openReplyComposer("reply_all")}
              onForward={() => openReplyComposer("forward")}
              onToggleUnread={() =>
                selectedMessage &&
                void handleMarkRead(
                  selectedMessage.id,
                  !selectedMessage.is_read,
                  selectedMessage.is_read ? "Marked unread" : "Marked read"
                )
              }
              onArchive={() =>
                selectedMessage && void handleArchiveMessage(selectedMessage.id)
              }
              onDelete={() =>
                selectedMessage && void handleDeleteMessage(selectedMessage.id)
              }
              isTrash={isTrashFolder}
              alwaysLoadRemoteImages={alwaysLoadRemoteImages}
              onAlwaysLoadRemoteImages={() => {
                setAlwaysLoadRemoteImages(true);
                showToast("Always loading remote images");
              }}
              onToast={showToast}
            />
          </>
        ) : activeSection === "calendar" ? (
          <CalendarView accounts={accounts} onToast={showToast} />
        ) : (
          <ContactsView
            accounts={accounts}
            onToast={showToast}
            onSendEmail={(email) => {
              if (accounts.length === 0) {
                showToast("Add an account first to send email");
                return;
              }
              const sig = accounts[0].signature?.trim();
              setComposerDraft({
                accountId: accounts[0].id,
                to: email,
                cc: "",
                bcc: "",
                subject: "",
                bodyText: sig ? `\n\n--\n${sig}` : "",
                modeLabel: "New Message",
              });
            }}
          />
        )}
      </div>

      {composerDraft && (
        <Composer
          accounts={accounts}
          initialDraft={composerDraft}
          onClose={() => setComposerDraft(null)}
          onSent={() => {
            setComposerDraft(null);
            showToast("Message sent");
            void loadFolders();
          }}
        />
      )}

      {showSettings && (
        <SettingsModal
          accounts={accounts}
          theme={theme}
          onChangeTheme={setTheme}
          alwaysLoadRemoteImages={alwaysLoadRemoteImages}
          onChangeAlwaysLoadRemoteImages={setAlwaysLoadRemoteImages}
          undoSendDelaySec={undoSendDelaySec}
          onChangeUndoSendDelaySec={setUndoSendDelaySec}
          onClose={() => setShowSettings(false)}
          onAccountsChanged={async () => {
            await loadAccounts();
            await loadFolders();
          }}
          onToast={showToast}
        />
      )}

      <CommandPalette
        open={showPalette}
        onClose={() => setShowPalette(false)}
        actions={useMemo<PaletteAction[]>(() => {
          const items: PaletteAction[] = [
            { id: "nav-mail", label: "Go to Mail", group: "Navigation", onRun: () => setActiveSection("mail") },
            { id: "nav-calendar", label: "Go to Calendar", group: "Navigation", onRun: () => setActiveSection("calendar") },
            { id: "nav-contacts", label: "Go to Contacts", group: "Navigation", onRun: () => setActiveSection("contacts") },
            { id: "compose", label: "Compose New Message", group: "Actions", shortcut: "c", onRun: openComposer },
            {
              id: "sync",
              label: "Sync Now",
              group: "Actions",
              onRun: () => {
                setSyncing(true);
                invoke("trigger_sync")
                  .then(async () => {
                    await loadFolders();
                    showToast("Sync complete");
                  })
                  .catch((err) => setError(String(err)))
                  .finally(() => setSyncing(false));
              },
            },
            { id: "settings", label: "Open Settings", group: "Actions", onRun: () => setShowSettings(true) },
            {
              id: "unified-inbox",
              label: "Unified Inbox",
              group: "Folders",
              onRun: () => {
                setActiveSection("mail");
                setSelectedFolder("UNIFIED_INBOX");
              },
            },
          ];
          if (selectedMessage) {
            items.push(
              {
                id: "msg-archive",
                label: "Archive Selected Message",
                group: "Message",
                shortcut: "e",
                onRun: () => void handleArchiveMessage(selectedMessage.id),
              },
              {
                id: "msg-delete",
                label: isTrashFolder ? "Delete Selected Forever" : "Delete Selected Message",
                group: "Message",
                shortcut: "Del",
                onRun: () => void handleDeleteMessage(selectedMessage.id),
              },
              {
                id: "msg-flag",
                label: selectedMessage.is_flagged ? "Unflag Selected Message" : "Flag Selected Message",
                group: "Message",
                onRun: () => void handleToggleFlag(selectedMessage.id, !selectedMessage.is_flagged),
              }
            );
          }
          for (const f of folders) {
            items.push({
              id: `folder-${f.id}`,
              label: f.name,
              group: f.account_email,
              onRun: () => {
                setActiveSection("mail");
                setSelectedFolder(f.id);
              },
            });
          }
          return items;
        }, [
          folders,
          selectedMessage,
          isTrashFolder,
          openComposer,
          loadFolders,
          handleArchiveMessage,
          handleDeleteMessage,
          handleToggleFlag,
        ])}
      />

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
                Gmail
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

                <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                  CalDAV URL (optional)
                  <input
                    type="url"
                    value={caldavUrl}
                    onChange={(e) => setCaldavUrl(e.target.value)}
                    placeholder="https://caldav.example.com/dav/"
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
                <form onSubmit={handleConnectGmailAppPassword} className="space-y-2.5">
                  <div className="rounded border border-blue-200 bg-blue-50/70 p-2.5 text-[11px] leading-relaxed text-slate-700 dark:border-blue-900/60 dark:bg-blue-950/30 dark:text-slate-300">
                    <p className="font-semibold text-slate-900 dark:text-slate-100">
                      Step 1: Create a Google App Password
                    </p>
                    <p className="mt-1">
                      1. Sign in to Google App Passwords in your browser &rarr; 2. Name it{" "}
                      <strong>GnáMail</strong> &rarr; 3. Paste the 16-character password below.
                    </p>
                    <button
                      type="button"
                      onClick={() => {
                        invoke("open_external_link", {
                          url: "https://myaccount.google.com/apppasswords",
                        }).catch((err) => setAddError(String(err)));
                      }}
                      className="mt-2 inline-flex items-center rounded bg-blue-600 px-2.5 py-1 text-[11px] font-medium text-white hover:bg-blue-700"
                    >
                      Open Google App Passwords
                    </button>
                  </div>

                  <p className="pt-0.5 text-[11px] font-semibold text-slate-800 dark:text-slate-200">
                    Step 2: Enter your Gmail &amp; App Password
                  </p>
                  <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                    Gmail address
                    <input
                      type="email"
                      required
                      value={gmailAppEmail}
                      onChange={(e) => setGmailAppEmail(e.target.value)}
                      placeholder="you@gmail.com"
                      className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900 outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                    />
                  </label>
                  <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                    16-character App Password
                    <input
                      type="password"
                      required
                      value={gmailAppPassword}
                      onChange={(e) => setGmailAppPassword(e.target.value)}
                      placeholder="abcd efgh ijkl mnop"
                      className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm text-slate-900 outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                    />
                  </label>

                  <div className="flex justify-end gap-2 pt-1">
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
                      {addSaving ? "Verifying..." : "Connect Gmail"}
                    </button>
                  </div>
                </form>

                <div className="border-t border-slate-200 pt-2 dark:border-slate-700">
                  <button
                    type="button"
                    onClick={() => setShowAdvancedOAuth((v) => !v)}
                    className="text-[11px] text-slate-500 hover:text-blue-600 hover:underline dark:text-slate-400 dark:hover:text-blue-400"
                  >
                    {showAdvancedOAuth
                      ? "Hide Advanced: Google OAuth2"
                      : "Advanced: Use Google OAuth2 instead"}
                  </button>

                  {showAdvancedOAuth && (
                    <div className="mt-2 space-y-2 rounded border border-slate-200 bg-slate-50 p-2.5 dark:border-slate-700 dark:bg-slate-950/60">
                      <p className="text-[11px] text-slate-600 dark:text-slate-400">
                        Sign in with Google via OAuth2 + PKCE. Credentials and tokens are
                        stored securely in your OS keyring (<code>gnamail.gmail</code>).
                      </p>

                      {gmailOAuthConfigured && !showGmailOAuthFields ? (
                        <button
                          type="button"
                          onClick={() => setShowGmailOAuthFields(true)}
                          className="text-[11px] font-medium text-blue-600 hover:underline dark:text-blue-400"
                        >
                          Update Google OAuth Client ID / Secret
                        </button>
                      ) : (
                        <div className="space-y-2">
                          <label className="block text-[11px] font-medium text-slate-700 dark:text-slate-300">
                            Google OAuth Client ID
                            <input
                              type="text"
                              value={gmailClientId}
                              onChange={(e) => setGmailClientId(e.target.value)}
                              placeholder="123456789-abc.apps.googleusercontent.com"
                              className="mt-1 w-full rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900 outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
                            />
                          </label>
                          <label className="block text-[11px] font-medium text-slate-700 dark:text-slate-300">
                            Client Secret (optional)
                            <input
                              type="password"
                              value={gmailClientSecret}
                              onChange={(e) => setGmailClientSecret(e.target.value)}
                              placeholder="Leave blank for public Desktop apps"
                              className="mt-1 w-full rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900 outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
                            />
                          </label>
                          {gmailOAuthConfigured && (
                            <button
                              type="button"
                              onClick={() => setShowGmailOAuthFields(false)}
                              className="text-[11px] text-slate-500 hover:underline"
                            >
                              Hide
                            </button>
                          )}
                        </div>
                      )}

                      <div className="flex justify-end pt-1">
                        <button
                          type="button"
                          disabled={gmailConnecting}
                          onClick={handleConnectGmail}
                          className="rounded bg-slate-700 px-3 py-1 text-[11px] font-medium text-white hover:bg-slate-800 disabled:opacity-50 dark:bg-slate-600 dark:hover:bg-slate-500"
                        >
                          {gmailConnecting ? "Waiting for browser..." : "Connect with Google"}
                        </button>
                      </div>
                    </div>
                  )}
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
