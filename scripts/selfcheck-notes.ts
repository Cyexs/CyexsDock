// Self-check for the notes helpers: bun scripts/selfcheck-notes.ts
import { mergeIncomingNotes, noteTitle, sanitizeNotes, upsertNote, visibleNotes } from "../src/notes.ts";

const eq = (a: unknown, b: unknown, m: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) {
    console.error("FAIL", m, a, b);
    process.exit(1);
  }
};

eq(sanitizeNotes('[{"id":"a","text":"x","updatedAt":1},{"id":"b","text":"  ","updatedAt":2},{"id":3}]').map((n) => n.id), ["a"], "sanitize");
eq(sanitizeNotes([{ id: "a", text: "y".repeat(20_500), updatedAt: 1 }])[0].text.length, 20_000, "clip");
eq(sanitizeNotes(Array.from({ length: 120 }, (_, i) => ({ id: `n${i}`, text: "t", updatedAt: i }))).length, 100, "max 100");
eq(noteTitle("\n\n  Alışveriş  \nsüt"), "Alışveriş", "title");
eq(noteTitle("a".repeat(80)).length, 60, "title clip");
eq(visibleNotes([{ id: "a", text: "x", updatedAt: 1 }, { id: "b", text: "y", updatedAt: 5 }]).map((n) => n.id), ["b", "a"], "order");
eq(upsertNote([{ id: "a", text: "x", updatedAt: 1 }], "a", "   ", 9), [], "blank deletes");
eq(upsertNote([{ id: "a", text: "x", updatedAt: 1 }], "a", "z", 9), [{ id: "a", text: "z", updatedAt: 9 }], "update");
eq(upsertNote([], "new", "  ", 9), [], "blank new not saved");
eq(upsertNote(Array.from({ length: 100 }, (_, i) => ({ id: `n${i}`, text: "t", updatedAt: i })), "new", "t", 1), null, "limit");
// two monitors: the note being edited keeps its draft, others take the incoming text
const incoming = [{ id: "a", text: "başka pencere", updatedAt: 9 }, { id: "b", text: "yeni b", updatedAt: 9 }];
eq(mergeIncomingNotes(incoming, { id: "a", text: "benim taslak" }).map((n) => n.text), ["benim taslak", "yeni b"], "keep draft");
eq(mergeIncomingNotes(incoming, null).map((n) => n.text), ["başka pencere", "yeni b"], "no edit");
eq(mergeIncomingNotes([incoming[1]], { id: "a", text: "benim taslak" }).map((n) => n.id).sort(), ["a", "b"], "draft survives remote delete");
console.log("notes ok");
