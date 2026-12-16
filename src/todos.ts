// To-do list: storage shape, ordering, due state, calendar rows and reminders.
// Pure logic only (no React) so scripts/selfcheck-todos.ts can run it under bun.
import type { CalEvent } from "./hooks/useCaldav";
import type { DueReminder } from "./localCalendar";
import { daysSinceWeekStart } from "./weekStart";

export const TODOS_KEY = "cyexs-todos";
export const TODO_SOURCE = "__todos";
export const TODO_COLOR = "#ff9f0a";
export const MAX_TODOS = 300;
export const MAX_TODO_TEXT = 500;

/** day = local "YYYY-MM-DD", time = "HH:MM". */
export type TodoDue = { day: string; time?: string };

export interface Todo {
  id: string;
  text: string;
  due?: TodoDue;
  done: boolean;
  doneAt?: number;
  addedAt: number;
}

const DAY_RE = /^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])$/;
const TIME_RE = /^([01]\d|2[0-3]):[0-5]\d$/;
const pad = (n: number) => String(n).padStart(2, "0");

export const dayKey = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const clock = (d: Date) => `${pad(d.getHours())}:${pad(d.getMinutes())}`;

/** Local midnight of a "YYYY-MM-DD" day, plus optional "HH:MM". */
export function dueMs(due: TodoDue): number {
  const [y, m, d] = due.day.split("-").map(Number);
  const [h, mi] = due.time ? due.time.split(":").map(Number) : [0, 0];
  return new Date(y, m - 1, d, h, mi).getTime();
}

function sanitizeDue(v: any): TodoDue | undefined {
  if (!v || typeof v !== "object" || typeof v.day !== "string" || !DAY_RE.test(v.day)) return undefined;
  return typeof v.time === "string" && TIME_RE.test(v.time) ? { day: v.day, time: v.time } : { day: v.day };
}

export function sanitizeTodos(raw: unknown): Todo[] {
  let v = raw;
  if (typeof v === "string") {
    try {
      v = JSON.parse(v);
    } catch {
      return [];
    }
  }
  if (!Array.isArray(v)) return [];
  const out: Todo[] = [];
  for (const t of v) {
    if (out.length >= MAX_TODOS) break;
    if (!t || typeof t !== "object" || typeof t.id !== "string" || typeof t.text !== "string" || !t.text.trim()) continue;
    const due = sanitizeDue(t.due);
    out.push({
      id: t.id,
      text: t.text.slice(0, MAX_TODO_TEXT),
      ...(due ? { due } : {}),
      done: !!t.done,
      ...(t.done && Number.isFinite(t.doneAt) ? { doneAt: t.doneAt } : {}),
      addedAt: Number.isFinite(t.addedAt) ? t.addedAt : 0,
    });
  }
  return out;
}

/** Open first: dated by day and time (untimed after that day's timed ones), then undated newest first. Done: newest first. */
export function sortTodos(list: Todo[]): { open: Todo[]; done: Todo[] } {
  const when = (t: Todo) => `${t.due!.day} ${t.due!.time ?? "99:99"}`;
  const dated = list.filter((t) => !t.done && t.due).sort((a, b) => (when(a) < when(b) ? -1 : when(a) > when(b) ? 1 : 0));
  const undated = list.filter((t) => !t.done && !t.due).sort((a, b) => b.addedAt - a.addedAt);
  const done = list.filter((t) => t.done).sort((a, b) => (b.doneAt ?? 0) - (a.doneAt ?? 0));
  return { open: [...dated, ...undated], done };
}

export function isOverdue(t: Todo, now: Date): boolean {
  if (t.done || !t.due) return false;
  const today = dayKey(now);
  if (t.due.day < today) return true;
  return t.due.day === today && !!t.due.time && t.due.time < clock(now);
}

/** Last day of the current week; today when today is already the last day. */
export function weekEndDay(today: Date, weekStart: number): string {
  const left = 6 - daysSinceWeekStart(today, weekStart);
  return dayKey(new Date(today.getFullYear(), today.getMonth(), today.getDate() + left));
}

export const newTodoId = () => `td${Date.now().toString(36)}${Math.random().toString(36).slice(2, 7)}`;

/** New task on top; blank text changes nothing; null when the list is full. */
export function addTodo(list: Todo[], text: string, due: TodoDue | undefined, now: number): Todo[] | null {
  const clean = text.trim().slice(0, MAX_TODO_TEXT);
  if (!clean) return list;
  if (list.length >= MAX_TODOS) return null;
  return [{ id: newTodoId(), text: clean, ...(due ? { due } : {}), done: false, addedAt: now }, ...list];
}

export function todosToCalEvents(list: Todo[], from: number, to: number): CalEvent[] {
  const out: CalEvent[] = [];
  for (const t of list) {
    if (t.done || !t.due) continue;
    const start = dueMs(t.due);
    const [y, m, d] = t.due.day.split("-").map(Number);
    const end = t.due.time ? start + 30 * 60_000 : new Date(y, m - 1, d + 1).getTime();
    if (start >= to || end <= from) continue;
    out.push({
      uid: `todo:${t.id}`,
      calendar: TODO_SOURCE,
      color: TODO_COLOR,
      title: `○ ${t.text}`,
      location: null,
      allDay: !t.due.time,
      start,
      end,
      source: "todo",
      localId: t.id,
    });
  }
  return out;
}

/** Timed, open tasks whose time passed within the last windowMs. */
export function dueTodoReminders(list: Todo[], now: number, windowMs = 120_000): DueReminder[] {
  const out: DueReminder[] = [];
  for (const t of list) {
    if (t.done || !t.due?.time) continue;
    const at = dueMs(t.due);
    if (at <= now && at > now - windowMs) out.push({ key: `todo:${t.id}:${at}`, title: t.text, start: at, minutes: 0 });
  }
  return out;
}

export type DatePreset = "today" | "tomorrow" | "week";

/** Preset buttons whose day equals `day`; more than one when the week ends today or tomorrow. */
export function matchingPresets(day: string | undefined, presets: Record<DatePreset, string>): DatePreset[] {
  if (!day) return [];
  return (["today", "tomorrow", "week"] as const).filter((p) => presets[p] === day);
}
