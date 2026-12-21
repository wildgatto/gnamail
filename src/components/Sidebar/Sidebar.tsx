import type { AccountRecord, FolderRecord } from "../../types/mail";

export type AppSection = "mail" | "calendar" | "contacts";

interface SidebarProps {
  accounts: AccountRecord[];
  folders: FolderRecord[];
  selectedFolder: "UNIFIED_INBOX" | number;
  onSelectFolder: (folder: "UNIFIED_INBOX" | number) => void;
  activeSection: AppSection;
  onSelectSection: (section: AppSection) => void;
  onOpenAddAccount: () => void;
  onOpenSettings: () => void;
  onSyncNow: () => void;
  syncing?: boolean;
  onCompose: () => void;
}

export function Sidebar({
  accounts,
  folders,
  selectedFolder,
  onSelectFolder,
  activeSection,
  onSelectSection,
  onOpenAddAccount,
  onOpenSettings,
  onSyncNow,
  syncing = false,
  onCompose,
}: SidebarProps) {
  const totalUnread = folders.reduce((sum, f) => sum + f.unread_count, 0);

  // Group folders by account_id when more than one account is cached
  const accountIds = Array.from(new Set(folders.map((f) => f.account_id)));
  const grouped = accountIds.length > 1;

  return (
    <aside className="flex h-full flex-col border-r border-slate-200 bg-slate-50 dark:border-slate-800 dark:bg-slate-900">
      <div className="border-b border-slate-200 px-3 py-3 dark:border-slate-800">
        <div className="flex items-center justify-between gap-1">
          <h1 className="text-sm font-semibold tracking-tight text-slate-900 dark:text-slate-100">
            GnáMail
          </h1>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={onSyncNow}
              disabled={syncing}
              title="Sync Now"
              className="rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[11px] font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              {syncing ? "..." : "Sync"}
            </button>
            <button
              type="button"
              onClick={onOpenSettings}
              title="Settings"
              className="rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[11px] font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              Settings
            </button>
          </div>
        </div>

        <div className="mt-2 flex items-center gap-1.5">
          <button
            type="button"
            onClick={onCompose}
            disabled={accounts.length === 0}
            className="flex-1 rounded bg-blue-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-blue-700 disabled:cursor-not-allowed disabled:opacity-50"
          >
            Compose (c)
          </button>
          <button
            type="button"
            onClick={onOpenAddAccount}
            title="Add Account"
            className="rounded border border-slate-300 bg-white px-2 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-200 dark:hover:bg-slate-800"
          >
            +
          </button>
        </div>

        {accounts.length > 0 && (
          <div className="mt-2 space-y-1 text-[11px]">
            {accounts.map((acct) => (
              <div
                key={acct.id}
                className="flex items-center justify-between gap-1.5 text-slate-600 dark:text-slate-400"
              >
                <span className="flex min-w-0 items-center gap-1.5">
                  <span className="inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-500" />
                  <span className="truncate" title={acct.email}>
                    {acct.email}
                  </span>
                </span>
                <span className="shrink-0 rounded bg-slate-200 px-1 py-0.5 text-[9px] font-medium uppercase tracking-wide text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                  {acct.provider}
                </span>
              </div>
            ))}
          </div>
        )}
      </div>

      <nav className="flex-1 overflow-y-auto px-2 py-2 text-sm">
        <button
          type="button"
          onClick={() => onSelectFolder("UNIFIED_INBOX")}
          className={`mb-2 flex w-full items-center justify-between rounded px-2.5 py-1.5 text-left font-medium ${
            selectedFolder === "UNIFIED_INBOX"
              ? "bg-blue-100 text-blue-900 dark:bg-blue-950 dark:text-blue-200"
              : "text-slate-700 hover:bg-slate-200/70 dark:text-slate-300 dark:hover:bg-slate-800"
          }`}
        >
          <span>Unified Inbox</span>
          {totalUnread > 0 && (
            <span className="rounded-full bg-blue-600 px-1.5 py-0.5 text-[10px] font-semibold text-white">
              {totalUnread}
            </span>
          )}
        </button>

        {grouped ? (
          accountIds.map((acctId) => {
            const acctFolders = folders.filter((f) => f.account_id === acctId);
            const first = acctFolders[0];
            return (
              <div key={acctId} className="mb-3">
                <div className="mb-1 flex items-center justify-between gap-1 px-2 text-[11px] font-semibold text-slate-400">
                  <span className="truncate" title={first.account_email}>
                    {first.account_email}
                  </span>
                  <span className="shrink-0 rounded bg-slate-200 px-1 py-0.5 text-[9px] uppercase tracking-wide text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                    {first.account_provider}
                  </span>
                </div>
                <ul className="space-y-0.5">
                  {acctFolders.map((folder) => {
                    const active = selectedFolder === folder.id;
                    return (
                      <li key={folder.id}>
                        <button
                          type="button"
                          onClick={() => onSelectFolder(folder.id)}
                          className={`flex w-full items-center justify-between rounded px-2.5 py-1.5 text-left ${
                            active
                              ? "bg-blue-100 font-medium text-blue-900 dark:bg-blue-950 dark:text-blue-200"
                              : "text-slate-700 hover:bg-slate-200/70 dark:text-slate-300 dark:hover:bg-slate-800"
                          }`}
                        >
                          <span className="truncate">{folder.name}</span>
                          {folder.unread_count > 0 && (
                            <span className="text-xs font-medium text-slate-500 dark:text-slate-400">
                              {folder.unread_count}
                            </span>
                          )}
                        </button>
                      </li>
                    );
                  })}
                </ul>
              </div>
            );
          })
        ) : (
          <>
            <div className="mb-1 px-2 text-[11px] font-semibold uppercase tracking-wide text-slate-400">
              Folders
            </div>
            <ul className="space-y-0.5">
              {folders.map((folder) => {
                const active = selectedFolder === folder.id;
                return (
                  <li key={folder.id}>
                    <button
                      type="button"
                      onClick={() => onSelectFolder(folder.id)}
                      className={`flex w-full items-center justify-between rounded px-2.5 py-1.5 text-left ${
                        active
                          ? "bg-blue-100 font-medium text-blue-900 dark:bg-blue-950 dark:text-blue-200"
                          : "text-slate-700 hover:bg-slate-200/70 dark:text-slate-300 dark:hover:bg-slate-800"
                      }`}
                    >
                      <span className="truncate">{folder.name}</span>
                      {folder.unread_count > 0 && (
                        <span className="text-xs font-medium text-slate-500 dark:text-slate-400">
                          {folder.unread_count}
                        </span>
                      )}
                    </button>
                  </li>
                );
              })}
            </ul>
          </>
        )}
      </nav>

      <div className="flex border-t border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-950">
        {(
          [
            { id: "mail", label: "Mail" },
            { id: "calendar", label: "Calendar" },
            { id: "contacts", label: "Contacts" },
          ] as const
        ).map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => onSelectSection(item.id)}
            className={`flex-1 py-2.5 text-xs font-medium ${
              activeSection === item.id
                ? "border-t-2 border-blue-600 text-blue-600 dark:text-blue-400"
                : "border-t-2 border-transparent text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200"
            }`}
          >
            {item.label}
          </button>
        ))}
      </div>
    </aside>
  );
}
