import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AccountRecord, CalendarEventRecord } from "../../types/mail";

interface CalendarViewProps {
  accounts: AccountRecord[];
  onToast?: (msg: string) => void;
}

type ViewMode = "month" | "week" | "agenda";

const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

const ACCOUNT_COLORS = [
  "bg-blue-600 text-white",
  "bg-emerald-600 text-white",
  "bg-violet-600 text-white",
  "bg-amber-600 text-white",
  "bg-rose-600 text-white",
];

function startOfDay(d: Date): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate());
}

function addDays(d: Date, days: number): Date {
  const next = new Date(d);
  next.setDate(next.getDate() + days);
  return next;
}

function toIsoDate(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

function eventDateKey(ev: CalendarEventRecord): string {
  return ev.start_utc.slice(0, 10);
}

function formatEventTime(ev: CalendarEventRecord): string {
  if (ev.all_day) return "All day";
  const start = new Date(ev.start_utc);
  if (Number.isNaN(start.getTime())) return ev.start_utc;
  return start.toLocaleTimeString(undefined, {
    hour: "numeric",
    minute: "2-digit",
  });
}

function accountColor(accountId: number): string {
  return ACCOUNT_COLORS[Math.abs(accountId) % ACCOUNT_COLORS.length];
}

export function CalendarView({ accounts, onToast }: CalendarViewProps) {
  const [viewMode, setViewMode] = useState<ViewMode>("month");
  const [cursorDate, setCursorDate] = useState<Date>(() => startOfDay(new Date()));
  const [events, setEvents] = useState<CalendarEventRecord[]>([]);
  const [loading, setLoading] = useState<boolean>(false);
  const [syncing, setSyncing] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);
  const [selectedEvent, setSelectedEvent] = useState<CalendarEventRecord | null>(null);
  const [showNewModal, setShowNewModal] = useState<boolean>(false);

  // New event form state
  const [newSummary, setNewSummary] = useState<string>("");
  const [newLocation, setNewLocation] = useState<string>("");
  const [newDescription, setNewDescription] = useState<string>("");
  const [newDate, setNewDate] = useState<string>(() => toIsoDate(new Date()));
  const [newStartTime, setNewStartTime] = useState<string>("09:00");
  const [newEndTime, setNewEndTime] = useState<string>("10:00");
  const [newAllDay, setNewAllDay] = useState<boolean>(false);
  const [newAccountId, setNewAccountId] = useState<number>(accounts[0]?.id ?? 0);
  const [creating, setCreating] = useState<boolean>(false);

  useEffect(() => {
    if (accounts.length > 0 && !accounts.some((a) => a.id === newAccountId)) {
      setNewAccountId(accounts[0].id);
    }
  }, [accounts, newAccountId]);

  const dateRange = useMemo(() => {
    if (viewMode === "month") {
      const first = new Date(cursorDate.getFullYear(), cursorDate.getMonth(), 1);
      const start = addDays(first, -first.getDay());
      const end = addDays(start, 41);
      return {
        start,
        end,
        startUtc: `${toIsoDate(start)}T00:00:00Z`,
        endUtc: `${toIsoDate(end)}T23:59:59Z`,
      };
    }
    if (viewMode === "week") {
      const start = addDays(cursorDate, -cursorDate.getDay());
      const end = addDays(start, 6);
      return {
        start,
        end,
        startUtc: `${toIsoDate(start)}T00:00:00Z`,
        endUtc: `${toIsoDate(end)}T23:59:59Z`,
      };
    }
    const start = startOfDay(cursorDate);
    const end = addDays(start, 60);
    return {
      start,
      end,
      startUtc: `${toIsoDate(start)}T00:00:00Z`,
      endUtc: `${toIsoDate(end)}T23:59:59Z`,
    };
  }, [viewMode, cursorDate]);

  const loadEvents = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await invoke<CalendarEventRecord[]>("list_calendar_events", {
        startUtc: dateRange.startUtc,
        endUtc: dateRange.endUtc,
      });
      setEvents(list);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }, [dateRange.startUtc, dateRange.endUtc]);

  useEffect(() => {
    void loadEvents();
  }, [loadEvents]);

  const handleSync = async () => {
    setSyncing(true);
    setError(null);
    try {
      const count = await invoke<number>("sync_calendars");
      onToast?.(`Synced ${count} calendar event${count === 1 ? "" : "s"}`);
      await loadEvents();
    } catch (err) {
      setError(String(err));
    } finally {
      setSyncing(false);
    }
  };

  const handleNavigate = (dir: -1 | 0 | 1) => {
    if (dir === 0) {
      setCursorDate(startOfDay(new Date()));
      return;
    }
    if (viewMode === "month") {
      setCursorDate(
        new Date(cursorDate.getFullYear(), cursorDate.getMonth() + dir, 1)
      );
    } else if (viewMode === "week") {
      setCursorDate(addDays(cursorDate, dir * 7));
    } else {
      setCursorDate(addDays(cursorDate, dir * 30));
    }
  };

  const handleCreateEvent = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newSummary.trim()) return;
    const targetAccountId = newAccountId || accounts[0]?.id;
    if (!targetAccountId) {
      setError("Add an email/calendar account first.");
      return;
    }
    setCreating(true);
    setError(null);
    try {
      const startUtc = newAllDay
        ? `${newDate}T00:00:00Z`
        : `${newDate}T${newStartTime}:00Z`;
      const endUtc = newAllDay
        ? `${newDate}T23:59:59Z`
        : `${newDate}T${newEndTime}:00Z`;
      await invoke<CalendarEventRecord>("create_calendar_event", {
        accountId: targetAccountId,
        summary: newSummary.trim(),
        description: newDescription.trim(),
        location: newLocation.trim(),
        startUtc,
        endUtc,
        allDay: newAllDay,
      });
      setShowNewModal(false);
      setNewSummary("");
      setNewLocation("");
      setNewDescription("");
      onToast?.("Event created");
      await loadEvents();
    } catch (err) {
      setError(String(err));
    } finally {
      setCreating(false);
    }
  };

  const handleDeleteEvent = async (eventId: number) => {
    try {
      await invoke<boolean>("delete_calendar_event", { eventId });
      setSelectedEvent(null);
      onToast?.("Event deleted");
      await loadEvents();
    } catch (err) {
      setError(String(err));
    }
  };

  const eventsByDate = useMemo(() => {
    const map = new Map<string, CalendarEventRecord[]>();
    for (const ev of events) {
      const key = eventDateKey(ev);
      const list = map.get(key) ?? [];
      list.push(ev);
      map.set(key, list);
    }
    return map;
  }, [events]);

  const monthDays = useMemo(() => {
    const days: Date[] = [];
    for (let i = 0; i < 42; i++) {
      days.push(addDays(dateRange.start, i));
    }
    return days;
  }, [dateRange.start]);

  const weekDays = useMemo(() => {
    const days: Date[] = [];
    for (let i = 0; i < 7; i++) {
      days.push(addDays(dateRange.start, i));
    }
    return days;
  }, [dateRange.start]);

  const todayKey = toIsoDate(new Date());
  const headerLabel =
    viewMode === "month"
      ? cursorDate.toLocaleDateString(undefined, { month: "long", year: "numeric" })
      : viewMode === "week"
      ? `${dateRange.start.toLocaleDateString(undefined, {
          month: "short",
          day: "numeric",
        })} – ${dateRange.end.toLocaleDateString(undefined, {
          month: "short",
          day: "numeric",
          year: "numeric",
        })}`
      : `Agenda from ${cursorDate.toLocaleDateString(undefined, {
          month: "short",
          day: "numeric",
          year: "numeric",
        })}`;

  return (
    <div className="flex min-h-0 flex-1 flex-col bg-white dark:bg-slate-950">
      {/* Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 px-4 py-2.5 dark:border-slate-800">
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => handleNavigate(-1)}
            className="rounded border border-slate-300 px-2 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
          >
            Prev
          </button>
          <button
            type="button"
            onClick={() => handleNavigate(0)}
            className="rounded border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
          >
            Today
          </button>
          <button
            type="button"
            onClick={() => handleNavigate(1)}
            className="rounded border border-slate-300 px-2 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
          >
            Next
          </button>
          <h2 className="ml-2 text-sm font-semibold text-slate-900 dark:text-slate-100">
            {headerLabel}
          </h2>
        </div>

        <div className="flex items-center gap-2">
          <div className="flex rounded border border-slate-300 p-0.5 text-xs dark:border-slate-700">
            {(["month", "week", "agenda"] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                onClick={() => setViewMode(mode)}
                className={`rounded px-2.5 py-1 font-medium capitalize ${
                  viewMode === mode
                    ? "bg-blue-600 text-white"
                    : "text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
                }`}
              >
                {mode}
              </button>
            ))}
          </div>

          <button
            type="button"
            onClick={() => void handleSync()}
            disabled={syncing}
            className="rounded border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
          >
            {syncing ? "Syncing..." : "Sync"}
          </button>

          <button
            type="button"
            onClick={() => {
              setNewDate(toIsoDate(cursorDate));
              setShowNewModal(true);
            }}
            className="rounded bg-blue-600 px-3 py-1 text-xs font-medium text-white hover:bg-blue-700"
          >
            + New Event
          </button>
        </div>
      </div>

      {error && (
        <div className="border-b border-red-300 bg-red-50 px-4 py-1.5 text-xs text-red-800 dark:border-red-900 dark:bg-red-950/60 dark:text-red-200">
          {error}
        </div>
      )}

      {/* Main Content */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <div className="min-h-0 flex-1 overflow-auto">
          {viewMode === "month" && (
            <div className="flex h-full flex-col">
              <div className="grid grid-cols-7 border-b border-slate-200 bg-slate-50 text-center text-[11px] font-semibold uppercase tracking-wide text-slate-500 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-400">
                {WEEKDAYS.map((day) => (
                  <div key={day} className="py-1.5">
                    {day}
                  </div>
                ))}
              </div>
              <div className="grid flex-1 grid-cols-7 grid-rows-6 divide-x divide-y divide-slate-200 dark:divide-slate-800">
                {monthDays.map((d) => {
                  const key = toIsoDate(d);
                  const inMonth = d.getMonth() === cursorDate.getMonth();
                  const isToday = key === todayKey;
                  const dayEvents = eventsByDate.get(key) ?? [];
                  return (
                    <div
                      key={key}
                      className={`min-h-[84px] p-1.5 text-xs ${
                        inMonth
                          ? "bg-white dark:bg-slate-950"
                          : "bg-slate-50/70 text-slate-400 dark:bg-slate-900/50 dark:text-slate-600"
                      }`}
                    >
                      <div className="mb-1 flex items-center justify-between">
                        <span
                          className={`inline-flex h-5 w-5 items-center justify-center rounded-full text-[11px] font-medium ${
                            isToday
                              ? "bg-blue-600 text-white"
                              : "text-slate-700 dark:text-slate-300"
                          }`}
                        >
                          {d.getDate()}
                        </span>
                      </div>
                      <div className="space-y-0.5">
                        {dayEvents.slice(0, 3).map((ev) => (
                          <button
                            key={ev.id}
                            type="button"
                            onClick={() => setSelectedEvent(ev)}
                            className={`block w-full truncate rounded px-1.5 py-0.5 text-left text-[10px] font-medium hover:opacity-90 ${accountColor(
                              ev.account_id
                            )}`}
                            title={ev.summary}
                          >
                            {ev.all_day ? "" : `${formatEventTime(ev)} `}
                            {ev.summary}
                          </button>
                        ))}
                        {dayEvents.length > 3 && (
                          <div className="px-1 text-[10px] text-slate-500 dark:text-slate-400">
                            +{dayEvents.length - 3} more
                          </div>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {viewMode === "week" && (
            <div className="grid h-full grid-cols-7 divide-x divide-slate-200 dark:divide-slate-800">
              {weekDays.map((d) => {
                const key = toIsoDate(d);
                const isToday = key === todayKey;
                const dayEvents = eventsByDate.get(key) ?? [];
                return (
                  <div key={key} className="flex flex-col p-2">
                    <div
                      className={`mb-2 border-b pb-1.5 text-center text-xs ${
                        isToday
                          ? "border-blue-600 font-semibold text-blue-600 dark:text-blue-400"
                          : "border-slate-200 text-slate-600 dark:border-slate-800 dark:text-slate-400"
                      }`}
                    >
                      <div>{WEEKDAYS[d.getDay()]}</div>
                      <div className="text-base font-semibold">{d.getDate()}</div>
                    </div>
                    <div className="space-y-1.5">
                      {dayEvents.map((ev) => (
                        <button
                          key={ev.id}
                          type="button"
                          onClick={() => setSelectedEvent(ev)}
                          className={`block w-full rounded px-2 py-1 text-left text-[11px] hover:opacity-90 ${accountColor(
                            ev.account_id
                          )}`}
                        >
                          <div className="font-semibold">{ev.summary}</div>
                          <div className="opacity-85">{formatEventTime(ev)}</div>
                        </button>
                      ))}
                      {dayEvents.length === 0 && (
                        <div className="text-center text-[11px] text-slate-400 dark:text-slate-600">
                          —
                        </div>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          {viewMode === "agenda" && (
            <div className="divide-y divide-slate-200 p-4 dark:divide-slate-800">
              {loading && (
                <div className="py-8 text-center text-xs text-slate-500">
                  Loading events...
                </div>
              )}
              {!loading && events.length === 0 && (
                <div className="py-8 text-center text-xs text-slate-500 dark:text-slate-400">
                  No events in the next 60 days.
                </div>
              )}
              {events.map((ev) => (
                <button
                  key={ev.id}
                  type="button"
                  onClick={() => setSelectedEvent(ev)}
                  className="flex w-full items-start gap-3 py-2.5 text-left hover:bg-slate-50 dark:hover:bg-slate-900"
                >
                  <span
                    className={`mt-1 h-2.5 w-2.5 shrink-0 rounded-full ${accountColor(
                      ev.account_id
                    ).split(" ")[0]}`}
                  />
                  <div className="min-w-0 flex-1">
                    <div className="text-sm font-medium text-slate-900 dark:text-slate-100">
                      {ev.summary}
                    </div>
                    <div className="text-xs text-slate-500 dark:text-slate-400">
                      {eventDateKey(ev)} · {formatEventTime(ev)}
                      {ev.location ? ` · ${ev.location}` : ""}
                    </div>
                  </div>
                </button>
              ))}
            </div>
          )}
        </div>

        {/* Detail Drawer */}
        {selectedEvent && (
          <aside className="w-72 shrink-0 border-l border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-900">
            <div className="flex items-start justify-between gap-2">
              <h3 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
                {selectedEvent.summary}
              </h3>
              <button
                type="button"
                onClick={() => setSelectedEvent(null)}
                className="text-xs text-slate-500 hover:text-slate-800 dark:hover:text-slate-200"
              >
                ✕
              </button>
            </div>
            <div className="mt-3 space-y-2 text-xs text-slate-600 dark:text-slate-300">
              <div>
                <span className="font-medium text-slate-800 dark:text-slate-200">
                  When:{" "}
                </span>
                {eventDateKey(selectedEvent)} · {formatEventTime(selectedEvent)}
              </div>
              {selectedEvent.location && (
                <div>
                  <span className="font-medium text-slate-800 dark:text-slate-200">
                    Location:{" "}
                  </span>
                  {selectedEvent.location}
                </div>
              )}
              {selectedEvent.rrule && (
                <div>
                  <span className="font-medium text-slate-800 dark:text-slate-200">
                    Repeats:{" "}
                  </span>
                  <code className="text-[11px]">{selectedEvent.rrule}</code>
                </div>
              )}
              {selectedEvent.description && (
                <p className="whitespace-pre-wrap rounded border border-slate-200 bg-white p-2 text-xs dark:border-slate-700 dark:bg-slate-950">
                  {selectedEvent.description}
                </p>
              )}
            </div>
            <div className="mt-4">
              <button
                type="button"
                onClick={() => void handleDeleteEvent(selectedEvent.id)}
                className="rounded border border-red-300 px-3 py-1 text-xs font-medium text-red-700 hover:bg-red-50 dark:border-red-900 dark:text-red-300 dark:hover:bg-red-950/60"
              >
                Delete Event
              </button>
            </div>
          </aside>
        )}
      </div>

      {/* New Event Modal */}
      {showNewModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleCreateEvent}
            className="w-full max-w-sm space-y-2.5 rounded-lg border border-slate-200 bg-white p-5 shadow-xl dark:border-slate-700 dark:bg-slate-900"
          >
            <h3 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
              New Event
            </h3>

            {accounts.length > 0 && (
              <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                Account
                <select
                  value={newAccountId}
                  onChange={(e) => setNewAccountId(Number(e.target.value))}
                  className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                >
                  {accounts.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.email}
                    </option>
                  ))}
                </select>
              </label>
            )}

            <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
              Summary
              <input
                type="text"
                required
                value={newSummary}
                onChange={(e) => setNewSummary(e.target.value)}
                placeholder="Team meeting"
                className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </label>

            <div className="flex items-center gap-2 text-xs text-slate-700 dark:text-slate-300">
              <input
                id="cal-all-day"
                type="checkbox"
                checked={newAllDay}
                onChange={(e) => setNewAllDay(e.target.checked)}
              />
              <label htmlFor="cal-all-day">All day</label>
            </div>

            <div className="grid grid-cols-2 gap-2">
              <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                Date
                <input
                  type="date"
                  required
                  value={newDate}
                  onChange={(e) => setNewDate(e.target.value)}
                  className="mt-1 w-full rounded border border-slate-300 bg-white px-2 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                />
              </label>
              {!newAllDay && (
                <div className="grid grid-cols-2 gap-1">
                  <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                    Start
                    <input
                      type="time"
                      value={newStartTime}
                      onChange={(e) => setNewStartTime(e.target.value)}
                      className="mt-1 w-full rounded border border-slate-300 bg-white px-1 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                    />
                  </label>
                  <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
                    End
                    <input
                      type="time"
                      value={newEndTime}
                      onChange={(e) => setNewEndTime(e.target.value)}
                      className="mt-1 w-full rounded border border-slate-300 bg-white px-1 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                    />
                  </label>
                </div>
              )}
            </div>

            <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
              Location
              <input
                type="text"
                value={newLocation}
                onChange={(e) => setNewLocation(e.target.value)}
                placeholder="Optional"
                className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </label>

            <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
              Description
              <textarea
                rows={2}
                value={newDescription}
                onChange={(e) => setNewDescription(e.target.value)}
                placeholder="Optional notes"
                className="mt-1 w-full rounded border border-slate-300 bg-white px-2.5 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </label>

            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                disabled={creating}
                onClick={() => setShowNewModal(false)}
                className="rounded border border-slate-300 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={creating}
                className="rounded bg-blue-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-blue-700 disabled:opacity-50"
              >
                {creating ? "Saving..." : "Create"}
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
}
