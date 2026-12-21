import { useRef, useState } from "react";
import type { CachedMessage } from "../../types/mail";

export type MessageListItem = Pick<
  CachedMessage,
  "id" | "folder_id" | "uid" | "subject" | "from_addr" | "date_utc" | "is_read"
> & {
  snippet?: string;
  is_flagged?: boolean;
};

export type BulkAction = "mark_read" | "mark_unread" | "flag" | "archive" | "delete";

interface MessageListProps {
  messages: MessageListItem[];
  selectedMessageId: number | null;
  onSelect: (id: number) => void;
  onToggleFlag?: (id: number, nextFlagged: boolean) => void;
  onBulkAction?: (ids: number[], action: BulkAction) => Promise<void> | void;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  searchInputRef: React.RefObject<HTMLInputElement | null>;
  loading: boolean;
  onLoadOlder?: () => void;
  loadingOlder?: boolean;
  isTrash?: boolean;
  onEmptyTrash?: () => Promise<void> | void;
}

const ROW_HEIGHT = 76;
const OVERSCAN = 6;

function getInitials(fromAddr: string): string {
  const cleaned = fromAddr.replace(/<.*?>/g, "").trim();
  const parts = cleaned.split(/\s+/).filter(Boolean);
  if (parts.length === 0) return "?";
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return (parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
}

function formatShortDate(iso: string): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 10);
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export function MessageList({
  messages,
  selectedMessageId,
  onSelect,
  onToggleFlag,
  onBulkAction,
  searchQuery,
  onSearchChange,
  searchInputRef,
  loading,
  onLoadOlder,
  loadingOlder = false,
  isTrash = false,
  onEmptyTrash,
}: MessageListProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [filterMode, setFilterMode] = useState<"all" | "unread" | "flagged">(
    "all"
  );
  const [confirmEmptyTrash, setConfirmEmptyTrash] = useState(false);
  const [emptyingTrash, setEmptyingTrash] = useState(false);
  const [selectedIds, setSelectedIds] = useState<number[]>([]);
  const lastClickedIdxRef = useRef<number | null>(null);

  const filteredMessages = messages.filter((m) => {
    if (filterMode === "unread") return !m.is_read;
    if (filterMode === "flagged") return Boolean(m.is_flagged);
    return true;
  });

  const viewportHeight = containerRef.current?.clientHeight ?? 640;
  const startIndex = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
  const endIndex = Math.min(
    filteredMessages.length,
    Math.ceil((scrollTop + viewportHeight) / ROW_HEIGHT) + OVERSCAN
  );
  const visible = filteredMessages.slice(startIndex, endIndex);
  const totalHeight = filteredMessages.length * ROW_HEIGHT;

  const toggleSelectRow = (id: number, idx: number, shiftKey: boolean) => {
    setSelectedIds((prev) => {
      if (shiftKey && lastClickedIdxRef.current !== null) {
        const start = Math.min(lastClickedIdxRef.current, idx);
        const end = Math.max(lastClickedIdxRef.current, idx);
        const rangeIds = filteredMessages.slice(start, end + 1).map((m) => m.id);
        return Array.from(new Set([...prev, ...rangeIds]));
      }
      lastClickedIdxRef.current = idx;
      return prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id];
    });
  };

  const runBulkAction = async (action: BulkAction) => {
    if (!onBulkAction || selectedIds.length === 0) return;
    await onBulkAction(selectedIds, action);
    setSelectedIds([]);
  };

  return (
    <section className="flex h-full min-w-0 flex-col border-r border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-950">
      <div className="space-y-2 border-b border-slate-200 p-2.5 dark:border-slate-800">
        <input
          ref={searchInputRef}
          type="search"
          value={searchQuery}
          onChange={(e) => onSearchChange(e.target.value)}
          placeholder="Search mail (press /)"
          className="w-full rounded border border-slate-300 bg-slate-50 px-2.5 py-1.5 text-sm text-slate-900 placeholder:text-slate-400 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
        />
        <div className="flex items-center justify-between gap-1">
          <div className="flex gap-1">
            {(["all", "unread", "flagged"] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                onClick={() => {
                  setFilterMode(mode);
                  setScrollTop(0);
                }}
                className={`rounded-full px-2.5 py-0.5 text-[11px] font-medium capitalize transition-colors ${
                  filterMode === mode
                    ? "bg-blue-600 text-white"
                    : "bg-slate-100 text-slate-600 hover:bg-slate-200 dark:bg-slate-800 dark:text-slate-300 dark:hover:bg-slate-700"
                }`}
              >
                {mode}
              </button>
            ))}
          </div>
          {isTrash && onEmptyTrash && (
            confirmEmptyTrash ? (
              <div className="flex items-center gap-1 text-[11px]">
                <span className="text-red-700 dark:text-red-300">Empty Trash?</span>
                <button
                  type="button"
                  disabled={emptyingTrash}
                  onClick={async () => {
                    setEmptyingTrash(true);
                    try {
                      await onEmptyTrash();
                    } finally {
                      setEmptyingTrash(false);
                      setConfirmEmptyTrash(false);
                    }
                  }}
                  className="rounded bg-red-600 px-2 py-0.5 font-medium text-white hover:bg-red-700 disabled:opacity-50"
                >
                  {emptyingTrash ? "Emptying…" : "Confirm"}
                </button>
                <button
                  type="button"
                  disabled={emptyingTrash}
                  onClick={() => setConfirmEmptyTrash(false)}
                  className="rounded px-1.5 py-0.5 text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
                >
                  Cancel
                </button>
              </div>
            ) : (
              <button
                type="button"
                onClick={() => setConfirmEmptyTrash(true)}
                className="rounded border border-red-200 px-2 py-0.5 text-[11px] font-medium text-red-700 hover:bg-red-50 dark:border-red-900 dark:text-red-400 dark:hover:bg-red-950"
              >
                Empty Trash
              </button>
            )
          )}
        </div>
        {selectedIds.length > 0 && onBulkAction && (
          <div className="flex flex-wrap items-center gap-1 rounded border border-blue-200 bg-blue-50 px-2 py-1.5 text-[11px] dark:border-blue-900 dark:bg-blue-950/60">
            <span className="mr-1 font-semibold text-blue-900 dark:text-blue-200">
              {selectedIds.length} selected
            </span>
            <button
              type="button"
              onClick={() => void runBulkAction("mark_read")}
              className="rounded border border-slate-300 bg-white px-1.5 py-0.5 font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200"
            >
              Mark Read
            </button>
            <button
              type="button"
              onClick={() => void runBulkAction("mark_unread")}
              className="rounded border border-slate-300 bg-white px-1.5 py-0.5 font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200"
            >
              Unread
            </button>
            <button
              type="button"
              onClick={() => void runBulkAction("flag")}
              className="rounded border border-slate-300 bg-white px-1.5 py-0.5 font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200"
            >
              Flag
            </button>
            <button
              type="button"
              onClick={() => void runBulkAction("archive")}
              className="rounded border border-slate-300 bg-white px-1.5 py-0.5 font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200"
            >
              Archive
            </button>
            <button
              type="button"
              onClick={() => void runBulkAction("delete")}
              className="rounded border border-red-200 bg-white px-1.5 py-0.5 font-medium text-red-700 hover:bg-red-50 dark:border-red-900 dark:bg-slate-900 dark:text-red-400"
            >
              Delete
            </button>
            <button
              type="button"
              onClick={() => setSelectedIds([])}
              className="ml-auto rounded px-1.5 py-0.5 text-slate-600 hover:bg-blue-100 dark:text-slate-300 dark:hover:bg-blue-900/60"
            >
              Clear
            </button>
          </div>
        )}
      </div>

      <div
        ref={containerRef}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        className="relative flex-1 overflow-y-auto"
      >
        {loading && filteredMessages.length === 0 ? (
          <div className="p-4 text-sm text-slate-500">Loading messages...</div>
        ) : filteredMessages.length === 0 ? (
          <div className="p-4 text-sm text-slate-500">
            {searchQuery.trim()
              ? "No matching messages."
              : filterMode !== "all"
                ? `No ${filterMode} messages.`
                : "No messages in this folder."}
          </div>
        ) : (
          <div style={{ height: totalHeight, position: "relative" }}>
            {visible.map((env, idx) => {
              const absoluteIndex = startIndex + idx;
              const selected = env.id === selectedMessageId;
              const previewText = env.snippet?.trim()
                ? env.snippet
                : "Open message to load preview";
              return (
                <button
                  key={env.id}
                  type="button"
                  onClick={() => onSelect(env.id)}
                  style={{
                    position: "absolute",
                    top: absoluteIndex * ROW_HEIGHT,
                    height: ROW_HEIGHT,
                    left: 0,
                    right: 0,
                  }}
                  className={`flex w-full items-start gap-2.5 border-b border-slate-100 px-3 py-2 text-left transition-colors dark:border-slate-800/80 ${
                    selected
                      ? "bg-blue-50 dark:bg-blue-950/60"
                      : "hover:bg-slate-50 dark:hover:bg-slate-900"
                  }`}
                >
                  <input
                    type="checkbox"
                    checked={selectedIds.includes(env.id)}
                    aria-label={`Select message ${env.subject}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      toggleSelectRow(env.id, absoluteIndex, e.shiftKey);
                    }}
                    onChange={() => {}}
                    className="mt-2 h-3.5 w-3.5 shrink-0 rounded border-slate-300 text-blue-600 focus:ring-blue-500"
                  />
                  <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-slate-200 text-xs font-semibold text-slate-700 dark:bg-slate-800 dark:text-slate-200">
                    {getInitials(env.from_addr)}
                  </div>

                  <div className="min-w-0 flex-1">
                    <div className="flex items-center justify-between gap-2">
                      <span className="flex items-center gap-1.5 truncate text-xs text-slate-700 dark:text-slate-300">
                        {!env.is_read && (
                          <span className="inline-block h-2 w-2 shrink-0 rounded-full bg-blue-600" />
                        )}
                        <span
                          className={
                            env.is_read
                              ? "truncate font-normal"
                              : "truncate font-semibold text-slate-900 dark:text-white"
                          }
                        >
                          {env.from_addr}
                        </span>
                      </span>
                      <span className="flex shrink-0 items-center gap-1.5 text-[11px] text-slate-400">
                        {formatShortDate(env.date_utc)}
                        {onToggleFlag && (
                          <span
                            role="button"
                            tabIndex={0}
                            aria-label={env.is_flagged ? "Unflag message" : "Flag message"}
                            onClick={(e) => {
                              e.stopPropagation();
                              onToggleFlag(env.id, !env.is_flagged);
                            }}
                            onKeyDown={(e) => {
                              if (e.key === "Enter" || e.key === " ") {
                                e.preventDefault();
                                e.stopPropagation();
                                onToggleFlag(env.id, !env.is_flagged);
                              }
                            }}
                            className={`cursor-pointer text-sm leading-none ${
                              env.is_flagged
                                ? "text-amber-500"
                                : "text-slate-300 hover:text-amber-400 dark:text-slate-600"
                            }`}
                          >
                            {env.is_flagged ? "★" : "☆"}
                          </span>
                        )}
                      </span>
                    </div>
                    <div
                      className={`truncate text-xs ${
                        env.is_read
                          ? "font-normal text-slate-600 dark:text-slate-400"
                          : "font-semibold text-slate-900 dark:text-slate-100"
                      }`}
                    >
                      {env.subject}
                    </div>
                    <div className="truncate text-[11px] text-slate-400 dark:text-slate-500">
                      {previewText}
                    </div>
                  </div>
                </button>
              );
            })}
          </div>
        )}
        {onLoadOlder && !searchQuery.trim() && messages.length >= 50 && (
          <div className="border-t border-slate-100 p-2 text-center dark:border-slate-800">
            <button
              type="button"
              disabled={loadingOlder}
              onClick={onLoadOlder}
              className="rounded border border-slate-300 bg-slate-50 px-3 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              {loadingOlder ? "Loading older…" : "Load older messages"}
            </button>
          </div>
        )}
      </div>
    </section>
  );
}
