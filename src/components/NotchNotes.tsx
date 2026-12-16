import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { CalendarDays, Check, ChevronDown, ChevronLeft, ChevronRight, Circle, Plus, Trash2 } from "lucide-react";
import { dateLocale, useT, weekdayNames } from "../i18n";
import { daysSinceWeekStart, useWeekStart } from "../weekStart";
import { useTodos } from "../hooks/useTodos";
import { useNotes } from "../hooks/useNotes";
import { addTodo, dayKey, dueMs, isOverdue, matchingPresets, sortTodos, weekEndDay, MAX_TODO_TEXT, type DatePreset, type Todo, type TodoDue } from "../todos";
import { MAX_NOTES, MAX_NOTE_TEXT, mergeIncomingNotes, newNoteId, noteTitle, upsertNote, visibleNotes, type Note } from "../notes";
import "./NotchNotes.css";

type Tab = "notes" | "todos";
const TAB_KEY = "cyexs-notes-tab";
const SAVE_DELAY_MS = 600;

/** The notch window takes keyboard focus only when the user clicks a field, so hovering never steals focus. */
function grabKeys(el: HTMLElement | null) {
  invoke("set_window_keyboard_focus", { enabled: true }).catch(() => {}).finally(() => el?.focus());
}

export function NotchNotes({ open, hour12 }: { open: boolean; hour12: boolean }) {
  const t = useT();
  const [tab, setTab] = useState<Tab>(() => (localStorage.getItem(TAB_KEY) === "notes" ? "notes" : "todos"));
  const pick = (next: Tab) => {
    setTab(next);
    localStorage.setItem(TAB_KEY, next);
  };

  useEffect(() => {
    const un = listen("open-todos", () => pick("todos"));
    return () => {
      un.then((f) => f());
      invoke("set_window_keyboard_focus", { enabled: false }).catch(() => {});
    };
  }, []);

  return (
    <div className="nn">
      <div className="cal-views" role="tablist">
        {(["notes", "todos"] as Tab[]).map((id) => (
          <button key={id} role="tab" aria-selected={tab === id} className={tab === id ? "active" : ""} onClick={() => pick(id)}>
            {t(id === "notes" ? "notes.tabNotes" : "notes.tabTodos")}
          </button>
        ))}
      </div>
      {tab === "todos" ? <TodosTab hour12={hour12} /> : <NotesTab open={open} />}
    </div>
  );
}

// ---- To-do ----

const addDays = (d: Date, n: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);

function TodosTab({ hour12 }: { hour12: boolean }) {
  const t = useT();
  const weekStart = useWeekStart();
  const { todos, save } = useTodos();
  const [text, setText] = useState("");
  const [draftDue, setDraftDue] = useState<TodoDue | undefined>();
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editText, setEditText] = useState("");
  const [picker, setPicker] = useState(false);
  const [showDone, setShowDone] = useState(false);
  const [full, setFull] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  const now = new Date();
  const today = dayKey(now);
  const presetDay: Record<DatePreset, string> = {
    today,
    tomorrow: dayKey(addDays(now, 1)),
    week: weekEndDay(now, weekStart),
  };
  const editing = editingId ? todos.find((x) => x.id === editingId) : undefined;
  // The date row edits the open row when one is being edited, otherwise the task being typed.
  const due = editing ? editing.due : draftDue;
  // Late in the week "Bu hafta" is today or tomorrow too: every matching button lights up and any of them clears it.
  const matched = matchingPresets(due?.day, presetDay);
  const picked = !!due && matched.length === 0;

  const setDue = (next: TodoDue | undefined) => {
    if (editing) save(todos.map((x) => (x.id === editing.id ? withDue(x, next) : x)));
    else setDraftDue(next);
  };
  const choose = (p: DatePreset) => setDue(due?.day === presetDay[p] ? undefined : { day: presetDay[p], time: due?.time });

  const add = () => {
    const next = addTodo(todos, text, draftDue, Date.now());
    if (next === null) return setFull(true);
    setFull(false);
    if (next !== todos) save(next);
    setText("");
    setDraftDue(undefined);
    setPicker(false);
  };

  const startEdit = (x: Todo) => {
    commitEdit();
    cancelled.current = false;
    setEditingId(x.id);
    setEditText(x.text);
  };
  const commitEdit = () => {
    if (!editing || cancelled.current) return;
    const clean = editText.trim().slice(0, MAX_TODO_TEXT);
    if (clean && clean !== editing.text) save(todos.map((x) => (x.id === editing.id ? { ...x, text: clean } : x)));
  };
  // Esc discards; the edit also lands when the panel folds away mid-edit (blur is not reliable on unmount).
  const cancelled = useRef(false);
  const commitRef = useRef(commitEdit);
  commitRef.current = commitEdit;
  useEffect(() => () => commitRef.current(), []);
  const endEdit = () => {
    commitEdit();
    setEditingId(null);
    setPicker(false);
  };

  const toggle = (x: Todo) => {
    if (x.id === editingId) setEditingId(null);
    save(todos.map((y) => (y.id === x.id ? (y.done ? { ...y, done: false, doneAt: undefined } : { ...y, done: true, doneAt: Date.now() }) : y)));
  };
  const remove = (x: Todo) => {
    if (x.id === editingId) setEditingId(null);
    save(todos.filter((y) => y.id !== x.id));
  };

  const label = (d: TodoDue) => {
    const [y, m, dd] = d.day.split("-").map(Number);
    const day = new Date(y, m - 1, dd);
    const diff = Math.round((day.getTime() - new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()) / 86_400_000);
    const word = diff === 0 ? t("todos.today") : diff === 1 ? t("todos.tomorrow")
      : diff > 1 && diff < 7 ? day.toLocaleDateString(dateLocale(), { weekday: "short" })
      : day.toLocaleDateString(dateLocale(), { day: "numeric", month: "short" });
    if (!d.time) return word;
    return `${word} ${new Date(dueMs(d)).toLocaleTimeString(dateLocale(), { hour: "2-digit", minute: "2-digit", hour12 })}`;
  };

  const { open: openList, done } = sortTodos(todos);

  const row = (x: Todo) => (
    <div key={x.id} className={`nn-todo${x.done ? " done" : ""}${x.id === editingId ? " editing" : ""}`}>
      <button className="nn-check" onClick={() => toggle(x)} aria-label={x.text}>
        {x.done ? <Check size={11} strokeWidth={3} /> : <Circle size={13} />}
      </button>
      {x.id === editingId ? (
        <input
          className="nn-todo-edit"
          autoFocus
          value={editText}
          maxLength={MAX_TODO_TEXT}
          onChange={(e) => setEditText(e.target.value)}
          onBlur={commitEdit}
          onKeyDown={(e) => {
            if (e.key === "Enter") endEdit();
            if (e.key === "Escape") {
              cancelled.current = true;
              setEditingId(null);
            }
          }}
        />
      ) : (
        <span className="nn-todo-text" onClick={(e) => { if (!x.done) { startEdit(x); grabKeys(e.currentTarget); } }}>{x.text}</span>
      )}
      {x.due && !x.done && <span className={`nn-due${isOverdue(x, now) ? " late" : ""}`}>{label(x.due)}</span>}
      <button className="nn-icon" onClick={() => remove(x)} aria-label={t("todos.delete")} title={t("todos.delete")}>
        <Trash2 size={11} />
      </button>
    </div>
  );

  return (
    <div className="nn-body">
      <div className="nn-list notes-scroll">
        {openList.length === 0 && done.length === 0 && <div className="nn-empty">{t("todos.empty")}</div>}
        {openList.map(row)}
        {done.length > 0 && (
          <>
            <div className="nn-done-head">
              <button onClick={() => setShowDone((v) => !v)}>
                {showDone ? <ChevronDown size={11} /> : <ChevronRight size={11} />}
                {t("todos.doneCount", { n: done.length })}
              </button>
              {showDone && <button className="nn-link" onClick={() => save(todos.filter((x) => !x.done))}>{t("todos.clearDone")}</button>}
            </div>
            {showDone && done.map(row)}
          </>
        )}
      </div>

      {editing ? (
        <button className="nn-editing-done" onClick={endEdit}><Check size={11} /> {editing.text}</button>
      ) : (
        <input
          ref={inputRef}
          className="nn-input"
          placeholder={t("todos.placeholder")}
          value={text}
          maxLength={MAX_TODO_TEXT}
          onMouseDown={(e) => grabKeys(e.currentTarget)}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && add()}
        />
      )}
      {full && <div className="nn-warn">{t("todos.full")}</div>}

      <div className="nn-dates" onMouseDown={(e) => (e.target as HTMLElement).closest("button") && e.preventDefault() /* keep the text field focused */}>
        {(["today", "tomorrow", "week"] as const).map((p) => (
          <button key={p} className={matched.includes(p) ? "on" : ""} onClick={() => choose(p)}>
            {t(p === "today" ? "todos.today" : p === "tomorrow" ? "todos.tomorrow" : "todos.thisWeek")}
          </button>
        ))}
        <button className={picked || picker ? "on" : ""} onClick={() => (picked && !picker ? setDue(undefined) : setPicker((v) => !v))} title={t("todos.pickDate")} aria-label={t("todos.pickDate")}>
          <CalendarDays size={11} />
          {picked && due ? <span>{label({ day: due.day })}</span> : null}
        </button>
        <input
          type="time"
          className="nn-time"
          aria-label={t("todos.time")}
          title={t("todos.time")}
          disabled={!due}
          value={due?.time ?? ""}
          onMouseDown={(e) => grabKeys(e.currentTarget)}
          onChange={(e) => due && setDue({ day: due.day, time: e.target.value || undefined })}
        />
      </div>

      {picker && (
        <MonthPicker
          weekStart={weekStart}
          selected={due?.day}
          onPick={(day) => {
            setDue({ day, time: due?.time });
            setPicker(false);
          }}
        />
      )}
    </div>
  );
}

function withDue(x: Todo, due: TodoDue | undefined): Todo {
  const { due: _old, ...rest } = x;
  return due ? { ...rest, due } : rest;
}

function MonthPicker({ weekStart, selected, onPick }: { weekStart: number; selected?: string; onPick: (day: string) => void }) {
  const [month, setMonth] = useState(() => {
    const d = new Date();
    return new Date(d.getFullYear(), d.getMonth(), 1);
  });
  const first = addDays(month, -daysSinceWeekStart(month, weekStart));
  const today = dayKey(new Date());
  return (
    <div className="nn-month">
      <div className="nn-month-head">
        <button onClick={() => setMonth(new Date(month.getFullYear(), month.getMonth() - 1, 1))}><ChevronLeft size={11} /></button>
        <span>{month.toLocaleDateString(dateLocale(), { month: "long", year: "numeric" })}</span>
        <button onClick={() => setMonth(new Date(month.getFullYear(), month.getMonth() + 1, 1))}><ChevronRight size={11} /></button>
      </div>
      <div className="nn-month-grid">
        {weekdayNames("narrow", weekStart).map((w, i) => <i key={`w${i}`}>{w}</i>)}
        {Array.from({ length: 42 }, (_, i) => {
          const d = addDays(first, i);
          const key = dayKey(d);
          const cls = [d.getMonth() !== month.getMonth() && "out", key === today && "today", key === selected && "on"].filter(Boolean).join(" ");
          return <button key={key} className={cls} onClick={() => onPick(key)}>{d.getDate()}</button>;
        })}
      </div>
    </div>
  );
}

// ---- Notes ----

function NotesTab({ open }: { open: boolean }) {
  const t = useT();
  const [openId, setOpenId] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [full, setFull] = useState(false);
  const openIdRef = useRef(openId);
  openIdRef.current = openId;
  const draftRef = useRef(draft);
  draftRef.current = draft;
  const dirty = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const areaRef = useRef<HTMLTextAreaElement>(null);

  // Another notch saved: keep an unsaved draft, otherwise show its text (or close a note it deleted).
  const { notes, save } = useNotes((incoming: Note[]) => {
    const id = openIdRef.current;
    if (id && dirty.current) return mergeIncomingNotes(incoming, { id, text: draftRef.current });
    if (id) {
      const found = incoming.find((n) => n.id === id);
      if (found) setDraft(found.text);
      else if (draftRef.current.trim()) setOpenId(null);
    }
    return incoming;
  });
  const notesRef = useRef(notes);
  notesRef.current = notes;

  const flush = () => {
    clearTimeout(timer.current);
    const id = openIdRef.current;
    if (!id || !dirty.current) return;
    dirty.current = false;
    const next = upsertNote(notesRef.current, id, draftRef.current, Date.now());
    if (next === null) return setFull(true);
    save(next);
  };
  const flushRef = useRef(flush);
  flushRef.current = flush;

  useEffect(() => {
    if (!open) flushRef.current();
  }, [open]);
  useEffect(() => {
    // The notch window hides (hotkey, fullscreen) or the app quits: save now, not after the delay.
    const now = () => document.hidden && flushRef.current();
    const leave = () => flushRef.current();
    document.addEventListener("visibilitychange", now);
    window.addEventListener("pagehide", leave);
    return () => {
      document.removeEventListener("visibilitychange", now);
      window.removeEventListener("pagehide", leave);
      flushRef.current();
    };
  }, []);

  const edit = (text: string) => {
    setDraft(text);
    draftRef.current = text;
    dirty.current = true;
    clearTimeout(timer.current);
    timer.current = setTimeout(() => flushRef.current(), SAVE_DELAY_MS);
  };

  const openNote = (id: string, text: string) => {
    flush();
    setFull(false);
    setConfirmDelete(false);
    setOpenId(id);
    setDraft(text);
    requestAnimationFrame(() => grabKeys(areaRef.current));
  };
  const newNote = () => {
    if (visibleNotes(notes).length >= MAX_NOTES) return setFull(true);
    openNote(newNoteId(), "");
  };
  const back = () => {
    flush();
    setOpenId(null);
    setConfirmDelete(false);
  };
  const remove = () => {
    clearTimeout(timer.current);
    dirty.current = false;
    save(notesRef.current.filter((n) => n.id !== openId));
    setOpenId(null);
    setConfirmDelete(false);
  };

  if (openId) {
    return (
      <div className="nn-body">
        <div className="nn-note-bar">
          <button className="nn-icon" onClick={back} aria-label={t("notes.back")} title={t("notes.back")}><ChevronLeft size={13} /></button>
          {confirmDelete ? (
            <span className="nn-confirm">
              {t("notes.deleteConfirm")}
              <button className="nn-link danger" onClick={remove}>{t("notes.delete")}</button>
              <button className="nn-link" onClick={() => setConfirmDelete(false)}>{t("notes.cancel")}</button>
            </span>
          ) : (
            <button className="nn-icon" onClick={() => setConfirmDelete(true)} aria-label={t("notes.delete")} title={t("notes.delete")}><Trash2 size={11} /></button>
          )}
        </div>
        <textarea
          ref={areaRef}
          className="nn-area notes-scroll"
          placeholder={t("notes.placeholder")}
          value={draft}
          maxLength={MAX_NOTE_TEXT}
          onMouseDown={(e) => grabKeys(e.currentTarget)}
          onChange={(e) => edit(e.target.value)}
          onBlur={flush}
        />
        {full && <div className="nn-warn">{t("notes.full")}</div>}
      </div>
    );
  }

  const list = visibleNotes(notes);
  return (
    <div className="nn-body">
      <div className="nn-list notes-scroll">
        {list.length === 0 && <div className="nn-empty">{t("notes.empty")}</div>}
        {list.map((n) => (
          <button key={n.id} className="nn-note" onClick={() => openNote(n.id, n.text)}>
            <span>{noteTitle(n.text)}</span>
            <i>{new Date(n.updatedAt).toLocaleDateString(dateLocale(), { day: "numeric", month: "short" })}</i>
          </button>
        ))}
      </div>
      {full && <div className="nn-warn">{t("notes.full")}</div>}
      <button className="nn-new" onClick={newNote}><Plus size={12} /> {t("notes.new")}</button>
    </div>
  );
}
