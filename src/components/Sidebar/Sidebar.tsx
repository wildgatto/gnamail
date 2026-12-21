import type { FolderInfo } from "../../types/mail";

export type AppSection = "mail" | "calendar" | "contacts";

interface SidebarProps {
  folders: FolderInfo[];
  selectedFolder: string;
  onSelectFolder: (name: string) => void;
  activeSection: AppSection;
  onSelectSection: (section: AppSection) => void;
}

export function Sidebar({
  folders,
  selectedFolder,
  onSelectFolder,
  activeSection,
  onSelectSection,
}: SidebarProps) {
  const totalUnread = folders.reduce((sum, f) => sum + f.unread_count, 0);

  return (
    <aside className="flex h-full flex-col border-r border-slate-200 bg-slate-50 dark:border-slate-800 dark:bg-slate-900">
      <div className="border-b border-slate-200 px-3 py-3 dark:border-slate-800">
        <h1 className="text-sm font-semibold tracking-tight text-slate-900 dark:text-slate-100">
          GnáMail
        </h1>
        <p className="text-xs text-slate-500 dark:text-slate-400">Purelymail · Gmail</p>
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

        <div className="mb-1 px-2 text-[11px] font-semibold uppercase tracking-wide text-slate-400">
          Folders
        </div>
        <ul className="space-y-0.5">
          {folders.map((folder) => {
            const active = selectedFolder === folder.name;
            return (
              <li key={folder.name}>
                <button
                  type="button"
                  onClick={() => onSelectFolder(folder.name)}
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
