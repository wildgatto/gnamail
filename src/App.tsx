import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { EnvelopeSummary, FolderInfo } from "./types/mail";
import { Sidebar, type AppSection } from "./components/Sidebar/Sidebar";
import { MessageList } from "./components/MessageList/MessageList";
import { ReadingPane } from "./components/ReadingPane/ReadingPane";

export function App() {
  const [hasCreds, setHasCreds] = useState<boolean | null>(null);
  const [folders, setFolders] = useState<FolderInfo[]>([]);
  const [selectedFolder, setSelectedFolder] = useState<string>("INBOX");
  const [envelopes, setEnvelopes] = useState<EnvelopeSummary[]>([]);
  const [selectedUid, setSelectedUid] = useState<number | null>(null);
  const [activeSection, setActiveSection] = useState<AppSection>("mail");
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  const searchInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setLoading(true);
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
            if (e.length > 0) setSelectedUid(e[0].uid);
          });
        }
      })
      .catch((err) => setError(String(err)))
      .finally(() => setLoading(false));
  }, []);

  const filteredMessages = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return envelopes;
    return envelopes.filter(
      (m) =>
        m.subject.toLowerCase().includes(q) ||
        m.from_addr.toLowerCase().includes(q)
    );
  }, [envelopes, searchQuery]);

  const selectedMessage = useMemo(
    () => filteredMessages.find((m) => m.uid === selectedUid) ?? null,
    [filteredMessages, selectedUid]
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
        if (filteredMessages.length === 0) return;
        const idx = filteredMessages.findIndex((m) => m.uid === selectedUid);
        const nextIdx =
          e.key === "j"
            ? Math.min(filteredMessages.length - 1, idx + 1)
            : Math.max(0, idx - 1);
        setSelectedUid(filteredMessages[nextIdx].uid);
      } else if (e.key === "r" && selectedMessage) {
        showToast(`Reply stub: ${selectedMessage.subject}`);
      } else if (e.key === "Delete" && selectedMessage) {
        showToast(`Delete stub: UID #${selectedMessage.uid}`);
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [filteredMessages, selectedUid, selectedMessage]);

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
        />

        {activeSection === "mail" ? (
          <>
            <MessageList
              messages={filteredMessages}
              selectedUid={selectedUid}
              onSelect={setSelectedUid}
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
