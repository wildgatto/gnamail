import { useRef, useState } from "react";
import type { CachedMessage } from "../../types/mail";

export type MessageListItem = Pick<
  CachedMessage,
  "id" | "folder_id" | "uid" | "subject" | "from_addr" | "date_utc" | "is_read"
> & {
  snippet?: string;
};

interface MessageListProps {
  messages: MessageListItem[];
  selectedMessageId: number | null;
  onSelect: (id: number) => void;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  searchInputRef: React.RefObject<HTMLInputElement | null>;
  loading: boolean;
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
  searchQuery,
  onSearchChange,
  searchInputRef,
  loading,
}: MessageListProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);

  const viewportHeight = containerRef.current?.clientHeight ?? 640;
  const startIndex = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
  const endIndex = Math.min(
    messages.length,
    Math.ceil((scrollTop + viewportHeight) / ROW_HEIGHT) + OVERSCAN
  );
  const visible = messages.slice(startIndex, endIndex);
  const totalHeight = messages.length * ROW_HEIGHT;

  return (
    <section className="flex h-full flex-col border-r border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-950">
      <div className="border-b border-slate-200 p-2.5 dark:border-slate-800">
        <input
          ref={searchInputRef}
          type="search"
          value={searchQuery}
          onChange={(e) => onSearchChange(e.target.value)}
          placeholder="Search mail (press /)"
          className="w-full rounded border border-slate-300 bg-slate-50 px-2.5 py-1.5 text-sm text-slate-900 placeholder:text-slate-400 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
        />
      </div>

      <div
        ref={containerRef}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        className="relative flex-1 overflow-y-auto"
      >
        {loading && messages.length === 0 ? (
          <div className="p-4 text-sm text-slate-500">Loading messages...</div>
        ) : messages.length === 0 ? (
          <div className="p-4 text-sm text-slate-500">
            {searchQuery.trim() ? "No matching messages." : "No messages in this folder."}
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
                      <span className="shrink-0 text-[11px] text-slate-400">
                        {formatShortDate(env.date_utc)}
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
      </div>
    </section>
  );
}
