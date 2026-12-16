// Notch notes: storage shape, titles, limits and cross-window merge.
// Pure logic only (no React) so scripts/selfcheck-notes.ts can run it under bun.

export const NOTES_KEY = "cyexs-notes";
export const MAX_NOTES = 100;
export const MAX_NOTE_TEXT = 20_000;

export interface Note {
  id: string;
  text: string;
  updatedAt: number;
}

export function sanitizeNotes(raw: unknown): Note[] {
  let v = raw;
  if (typeof v === "string") {
    try {
      v = JSON.parse(v);
    } catch {
      return [];
    }
  }
  if (!Array.isArray(v)) return [];
  const out: Note[] = [];
  for (const n of v) {
    if (out.length >= MAX_NOTES) break;
    if (!n || typeof n !== "object" || typeof n.id !== "string" || typeof n.text !== "string" || !n.text.trim()) continue;
    out.push({ id: n.id, text: n.text.slice(0, MAX_NOTE_TEXT), updatedAt: Number.isFinite(n.updatedAt) ? n.updatedAt : 0 });
  }
  return out;
}

/** First non-empty line, trimmed, at most 60 characters. */
export function noteTitle(text: string): string {
  const line = text.split("\n").find((l) => l.trim()) ?? "";
  return line.trim().slice(0, 60);
}

export const visibleNotes = (list: Note[]) => list.filter((n) => n.text.trim()).sort((a, b) => b.updatedAt - a.updatedAt);

export const newNoteId = () => `nt${Date.now().toString(36)}${Math.random().toString(36).slice(2, 7)}`;

/** Save one note's text; blank text removes it; null when a new note would pass the limit. */
export function upsertNote(list: Note[], id: string, text: string, now: number): Note[] | null {
  const rest = list.filter((n) => n.id !== id);
  if (!text.trim()) return rest;
  if (rest.length === list.length && list.length >= MAX_NOTES) return null;
  return [...rest, { id, text: text.slice(0, MAX_NOTE_TEXT), updatedAt: now }];
}

/** Another window saved: take its list, but the note being edited here keeps its unsaved draft. */
export function mergeIncomingNotes(incoming: Note[], editing: { id: string; text: string } | null): Note[] {
  if (!editing) return incoming;
  const found = incoming.some((n) => n.id === editing.id);
  const merged = incoming.map((n) => (n.id === editing.id ? { ...n, text: editing.text } : n));
  return found ? merged : [...merged, { id: editing.id, text: editing.text, updatedAt: Date.now() }];
}
