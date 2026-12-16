// Self-check for the to-do helpers: bun scripts/selfcheck-todos.ts
import {
  addTodo, dueTodoReminders, isOverdue, sanitizeTodos, sortTodos, todosToCalEvents, weekEndDay, type Todo,
} from "../src/todos.ts";

const eq = (a: unknown, b: unknown, m: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) {
    console.error("FAIL", m, a, b);
    process.exit(1);
  }
};
const td = (o: Partial<Todo>): Todo => ({ id: "a", text: "T", done: false, addedAt: 0, ...o });

// sanitize: JSON string, broken rows, wrong formats
eq(sanitizeTodos('[{"id":"a","text":"x","done":false,"addedAt":1}]').length, 1, "json string");
eq(sanitizeTodos([{ id: 1, text: "x" }, null, { id: "b", text: "y", addedAt: 2, due: { day: "2026-13", time: "9:00" } }])
  .map((t) => [t.id, t.due ?? null]), [["b", null]], "bad day drops due");
eq(sanitizeTodos([{ id: "c", text: "y", addedAt: 2, due: { day: "2026-12-16", time: "25" } }])[0].due, { day: "2026-12-16" }, "bad time dropped");
eq(sanitizeTodos([{ id: "d", text: "z".repeat(600), addedAt: 1 }])[0].text.length, 500, "text clipped");
eq(sanitizeTodos(Array.from({ length: 320 }, (_, i) => ({ id: `i${i}`, text: "t", addedAt: i }))).length, 300, "max 300");

// sort: timed before untimed on the same day; dated first; undated newest first; done by doneAt desc
const s = sortTodos([
  td({ id: "nodate-old", addedAt: 1 }), td({ id: "nodate-new", addedAt: 9 }),
  td({ id: "d16", due: { day: "2026-12-16" } }), td({ id: "d16-0930", due: { day: "2026-12-16", time: "09:30" } }),
  td({ id: "d15", due: { day: "2026-12-15" } }),
  td({ id: "done1", done: true, doneAt: 5 }), td({ id: "done2", done: true, doneAt: 7 }),
]);
eq(s.open.map((t) => t.id), ["d15", "d16-0930", "d16", "nodate-new", "nodate-old"], "open order");
eq(s.done.map((t) => t.id), ["done2", "done1"], "done order");

// overdue
const now = new Date(2026, 11, 16, 10, 0);
eq(isOverdue(td({ due: { day: "2026-12-15" } }), now), true, "yesterday");
eq(isOverdue(td({ due: { day: "2026-12-16" } }), now), false, "today no time");
eq(isOverdue(td({ due: { day: "2026-12-16", time: "09:59" } }), now), true, "today past time");
eq(isOverdue(td({ due: { day: "2026-12-15" }, done: true }), now), false, "done never overdue");

// week end (2026-12-16 is a Wednesday)
eq(weekEndDay(now, 1), "2026-12-20", "monday start -> sunday");
eq(weekEndDay(now, 0), "2026-12-19", "sunday start -> saturday");
eq(weekEndDay(new Date(2026, 11, 20), 1), "2026-12-20", "today is last day");

// add
eq(addTodo([], "  ", undefined, 1), [], "blank ignored");
eq(addTodo(Array.from({ length: 300 }, (_, i) => td({ id: `x${i}` })), "a", undefined, 1), null, "limit");
eq(addTodo([], " Ekmek ", undefined, 5)![0].text, "Ekmek", "trimmed");

// calendar: done and undated left out; untimed = all day; timed = 30 min
const ev = todosToCalEvents([
  td({ id: "a", due: { day: "2026-12-16" } }), td({ id: "b", due: { day: "2026-12-16", time: "09:30" } }),
  td({ id: "c" }), td({ id: "d", due: { day: "2026-12-16" }, done: true }),
], new Date(2026, 11, 1).getTime(), new Date(2027, 0, 1).getTime());
eq(ev.map((e) => [e.uid, e.allDay, e.calendar, e.source]), [["todo:a", true, "__todos", "todo"], ["todo:b", false, "__todos", "todo"]], "cal events");
eq(ev[1].end - ev[1].start, 30 * 60_000, "30 min");
eq(todosToCalEvents([td({ due: { day: "2026-11-01" } })], new Date(2026, 11, 1).getTime(), new Date(2027, 0, 1).getTime()).length, 0, "out of range");

// reminders: once inside the window, never for done or untimed
const at = new Date(2026, 11, 16, 9, 30).getTime();
const list = [td({ id: "r", due: { day: "2026-12-16", time: "09:30" } }), td({ id: "x", due: { day: "2026-12-16", time: "09:30" }, done: true }), td({ id: "y", due: { day: "2026-12-16" } })];
eq(dueTodoReminders(list, at + 60_000).map((r) => r.key), [`todo:r:${at}`], "due once");
eq(dueTodoReminders(list, at + 5 * 60_000).length, 0, "outside window");
console.log("todos ok");

// presets that match a day: several can match (week end = today on the last day of the week)
import { matchingPresets } from "../src/todos.ts";
const pd = { today: "2026-12-20", tomorrow: "2026-12-21", week: "2026-12-20" };
eq(matchingPresets("2026-12-20", pd), ["today", "week"], "today is week end");
eq(matchingPresets("2026-12-25", pd), [], "picked day");
eq(matchingPresets(undefined, pd), [], "no day");
console.log("presets ok");
