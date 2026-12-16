# Notlar ve Yapılacaklar Uygulama Planı

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Notch'a "Notlar | Yapılacaklar" sekmeli yeni bir `notes` paneli eklemek; günü olan işleri takvimde göstermek, saatli işleri hatırlatmak.

**Architecture:** Saf mantık `src/todos.ts` ve `src/notes.ts` içinde (React yok, bun ile çalışır). Kayıt mevcut `save_setting` / `load_settings` / `useSettingsSync` yoluyla `settings.json`'a. Takvim, `useLocalCalendar` içine eklenen yeni `__todos` kaynağıyla işleri görür; hatırlatma App.tsx'teki mevcut 30 sn kontrolüne eklenir. Arayüz tek bileşen dosyası `src/components/NotchNotes.tsx` (+ CSS), yalnızca panel seçiliyken yüklenir.

**Tech Stack:** React 19 + TS, Tauri 2 `invoke`/`emit`/`listen`, lucide-react simgeleri, bun self-check betikleri.

**Spec:** `docs/superpowers/specs/2026-12-16-notlar-yapilacaklar-design.md`

## Global Constraints

- Yeni npm ya da Rust paketi yok.
- Ayar anahtarları: `cyexs-todos`, `cyexs-notes`, `cyexs-panel-notes-enabled` (varsayılan açık); sekme hafızası `cyexs-notes-tab` (localStorage, `"notes" | "todos"`).
- Sınırlar: en fazla 300 iş, iş başına 500 karakter; en fazla 100 not, not başına 20.000 karakter.
- Not kaydı 600 ms gecikmeli; panel kapanınca / bileşen kalkınca hemen.
- Takvim kaynağı kimliği `__todos`; takvimden düzenlenmez.
- Panel kapalıyken bileşen yüklenmez; yeni `setInterval` yok.
- Altı dil dosyası (`tr en de es fr ar`) aynı anahtarları alır. Kullanıcıya "Nectar" adı gösterilmez.
- İç adlar (`nectar-*` anahtarlar, `nectarMode`, `setCyexsMode`) yeniden adlandırılmaz.
- Test: proje düzeni `bun test` değil, `scripts/selfcheck-*.ts` betikleri (`bun scripts/selfcheck-x.ts`, hata = `exit 1`). Spec'teki "bun test" buna karşılık gelir.

## Review Focus

1. Not yazarken notch kapanırsa (600 ms dolmadan) yazı kaybolmamalı → kapanışta flush; Task 5 elle deneme adımı.
2. İki monitörde aynı not açıkken diğer notch kaydederse yazılan taslak ezilmemeli → `mergeIncomingNotes` testi, Task 2.
3. Bozuk ya da eski kayıt (JSON metin, eksik alan, yanlış tarih biçimi) çökertmemeli, temizlenmeli → `sanitizeTodos`/`sanitizeNotes` testleri.
4. "Bu hafta" bugün haftanın son günüyse bugün olmalı; pazar ve pazartesi başlangıcında doğru gün → `weekEndDay` testleri.
5. Hatırlatma bir kez gelmeli; biten ya da silinen iş hatırlatılmamalı; günü bugün ama saatsiz iş gün bitmeden kırmızı olmamalı → `dueTodoReminders` ve `isOverdue` testleri.

---

### Task 1: Yapılacaklar mantığı (`src/todos.ts`)

**Files:**
- Create: `src/todos.ts`
- Create: `scripts/selfcheck-todos.ts`
- Modify: `src/hooks/useCaldav.ts:15` (`source` tipine `"todo"` ekle)

**Interfaces:**
- Consumes: `CalEvent` (`src/hooks/useCaldav.ts`), `DueReminder` (`src/localCalendar.ts`), `daysSinceWeekStart(day: Date, weekStart: number): number` (`src/weekStart.ts`).
- Produces:
  - `TODOS_KEY = "cyexs-todos"`, `TODO_SOURCE = "__todos"`, `TODO_COLOR = "#ff9f0a"`, `MAX_TODOS = 300`, `MAX_TODO_TEXT = 500`
  - `type TodoDue = { day: string; time?: string }` (`"YYYY-MM-DD"`, `"HH:MM"`)
  - `interface Todo { id: string; text: string; due?: TodoDue; done: boolean; doneAt?: number; addedAt: number }`
  - `dayKey(d: Date): string` (yerel tarih → `"YYYY-MM-DD"`)
  - `sanitizeTodos(raw: unknown): Todo[]`
  - `sortTodos(list: Todo[]): { open: Todo[]; done: Todo[] }`
  - `isOverdue(t: Todo, now: Date): boolean`
  - `weekEndDay(today: Date, weekStart: number): string`
  - `addTodo(list: Todo[], text: string, due: TodoDue | undefined, now: number): Todo[] | null` (`null` = 300 sınırı; boş metin → listeyi aynen döndür)
  - `todosToCalEvents(list: Todo[], from: number, to: number): CalEvent[]`
  - `dueTodoReminders(list: Todo[], now: number, windowMs?: number): DueReminder[]`
  - `newTodoId(): string` (`newEventId` deseni, önek `td`)

- [ ] **Step 1: Failing self-check yaz** — `scripts/selfcheck-todos.ts`, `selfcheck-calendar.ts`'teki `eq` yardımcısıyla. Yardımcı: `const td = (o: Partial<Todo>): Todo => ({ id: "a", text: "T", done: false, addedAt: 0, ...o })`.

```ts
// sanitize: string JSON, bozuk satırlar, yanlış biçimler
eq(sanitizeTodos('[{"id":"a","text":"x","done":false,"addedAt":1}]').length, 1, "json string");
eq(sanitizeTodos([{ id: 1, text: "x" }, null, { id: "b", text: "y", addedAt: 2, due: { day: "2026-13", time: "9:00" } }])
  .map((t) => [t.id, t.due ?? null]), [["b", null]], "bad day drops due");
eq(sanitizeTodos([{ id: "c", text: "y", addedAt: 2, due: { day: "2026-12-16", time: "25" } }])[0].due, { day: "2026-12-16" }, "bad time dropped");
eq(sanitizeTodos([{ id: "d", text: "z".repeat(600), addedAt: 1 }])[0].text.length, 500, "text clipped");
eq(sanitizeTodos(Array.from({ length: 320 }, (_, i) => ({ id: `i${i}`, text: "t", addedAt: i }))).length, 300, "max 300");

// sort: saatli < saatsiz aynı gün; günlüler önce; günsüzler en yeni üstte; bitenler doneAt azalan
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

// week end (2026-12-16 Çarşamba)
eq(weekEndDay(now, 1), "2026-12-20", "monday start -> sunday");
eq(weekEndDay(now, 0), "2026-12-19", "sunday start -> saturday");
eq(weekEndDay(new Date(2026, 11, 20), 1), "2026-12-20", "today is last day");

// add
eq(addTodo([], "  ", undefined, 1), [], "blank ignored");
eq(addTodo(Array.from({ length: 300 }, (_, i) => td({ id: `x${i}` })), "a", undefined, 1), null, "limit");
eq(addTodo([], " Ekmek ", undefined, 5)![0].text, "Ekmek", "trimmed");

// calendar: biten ve günsüz gelmez; saatsiz = tam gün; saatli = 30 dk
const ev = todosToCalEvents([
  td({ id: "a", due: { day: "2026-12-16" } }), td({ id: "b", due: { day: "2026-12-16", time: "09:30" } }),
  td({ id: "c" }), td({ id: "d", due: { day: "2026-12-16" }, done: true }),
], new Date(2026, 11, 1).getTime(), new Date(2027, 0, 1).getTime());
eq(ev.map((e) => [e.uid, e.allDay, e.calendar, e.source]), [["todo:a", true, "__todos", "todo"], ["todo:b", false, "__todos", "todo"]], "cal events");
eq(ev[1].end - ev[1].start, 30 * 60_000, "30 min");

// reminders: pencere içinde tek, biten yok, saatsiz yok
const at = new Date(2026, 11, 16, 9, 30).getTime();
const list = [td({ id: "r", due: { day: "2026-12-16", time: "09:30" } }), td({ id: "x", due: { day: "2026-12-16", time: "09:30" }, done: true }), td({ id: "y", due: { day: "2026-12-16" } })];
eq(dueTodoReminders(list, at + 60_000).map((r) => r.key), [`todo:r:${at}`], "due once");
eq(dueTodoReminders(list, at + 5 * 60_000).length, 0, "outside window");
console.log("todos ok");
```

- [ ] **Step 2: Çalıştır, hata verdiğini gör** — `bun scripts/selfcheck-todos.ts` → modül bulunamadı hatası.
- [ ] **Step 3: `src/todos.ts` yaz** — `localCalendar.ts` biçimini izle (`sanitizeEvents` deseni). Notlar:
  - `sortTodos` açık için anahtar: günlüler `day + " " + (time ?? "99:99")` artan; günsüzler `addedAt` azalan, günlülerden sonra.
  - `isOverdue`: `done` → false; `day < dayKey(now)` → true; `day === dayKey(now) && time && time < HH:MM(now)` → true.
  - `weekEndDay`: `today + (6 - daysSinceWeekStart(today, weekStart))` gün, `dayKey` ile.
  - `todosToCalEvents`: `title: "○ " + text`, `color: TODO_COLOR`, `localId: id`, `location: null`; saatsiz başlangıç yerel gece yarısı, bitiş ertesi gece yarısı; `[from,to)` ile kesişmeyenleri ele.
  - `dueTodoReminders`: `DueReminder { key: "todo:"+id+":"+at, title: text, start: at, minutes: 0 }`, koşul `at <= now && at > now - windowMs`, varsayılan `windowMs = 120_000`.
  - `useCaldav.ts`: `source?: "local" | "holiday" | "todo";`
  - `weekStart.ts` bun altında içe aktarılamazsa (React/i18n yan etkisi) formülü satır içine al: `(d.getDay() - weekStart + 7) % 7`, yorumla `same formula as daysSinceWeekStart`.
- [ ] **Step 4: Çalıştır** — `bun scripts/selfcheck-todos.ts` → `todos ok`. Ayrıca `bun scripts/selfcheck-calendar.ts` hâlâ geçmeli.
- [ ] **Step 5: Commit** — `git add src/todos.ts scripts/selfcheck-todos.ts src/hooks/useCaldav.ts; git commit -m "feat(todos): pure to-do logic and self-check"`

### Task 2: Not mantığı (`src/notes.ts`)

**Files:**
- Create: `src/notes.ts`
- Create: `scripts/selfcheck-notes.ts`

**Interfaces:**
- Produces:
  - `NOTES_KEY = "cyexs-notes"`, `MAX_NOTES = 100`, `MAX_NOTE_TEXT = 20_000`
  - `interface Note { id: string; text: string; updatedAt: number }`
  - `sanitizeNotes(raw: unknown): Note[]` (boş metinliler atılır, metin 20.000'e kırpılır, en fazla 100)
  - `noteTitle(text: string): string` (ilk dolu satır, trim, en fazla 60 karakter)
  - `visibleNotes(list: Note[]): Note[]` (`updatedAt` azalan)
  - `upsertNote(list: Note[], id: string, text: string, now: number): Note[] | null` (boş metin → notu sil; yeni not ve liste 100 → `null`)
  - `mergeIncomingNotes(incoming: Note[], editing: { id: string; text: string } | null): Note[]` (düzenlenen not varsa onun `text`'i yerelde kalır, diğerleri gelenden)
  - `newNoteId(): string` (önek `nt`)

- [ ] **Step 1: Failing self-check yaz**

```ts
eq(sanitizeNotes('[{"id":"a","text":"x","updatedAt":1},{"id":"b","text":"  ","updatedAt":2},{"id":3}]').map((n) => n.id), ["a"], "sanitize");
eq(sanitizeNotes([{ id: "a", text: "y".repeat(20_500), updatedAt: 1 }])[0].text.length, 20_000, "clip");
eq(noteTitle("\n\n  Alışveriş  \nsüt"), "Alışveriş", "title");
eq(noteTitle("a".repeat(80)).length, 60, "title clip");
eq(visibleNotes([{ id: "a", text: "x", updatedAt: 1 }, { id: "b", text: "y", updatedAt: 5 }]).map((n) => n.id), ["b", "a"], "order");
eq(upsertNote([{ id: "a", text: "x", updatedAt: 1 }], "a", "   ", 9), [], "blank deletes");
eq(upsertNote([{ id: "a", text: "x", updatedAt: 1 }], "a", "z", 9), [{ id: "a", text: "z", updatedAt: 9 }], "update");
eq(upsertNote(Array.from({ length: 100 }, (_, i) => ({ id: `n${i}`, text: "t", updatedAt: i })), "new", "t", 1), null, "limit");
// iki monitör: düzenlenen not ezilmez, diğerleri güncellenir
const incoming = [{ id: "a", text: "başka pencere", updatedAt: 9 }, { id: "b", text: "yeni b", updatedAt: 9 }];
eq(mergeIncomingNotes(incoming, { id: "a", text: "benim taslak" }).map((n) => n.text), ["benim taslak", "yeni b"], "keep draft");
eq(mergeIncomingNotes(incoming, null).map((n) => n.text), ["başka pencere", "yeni b"], "no edit");
console.log("notes ok");
```

- [ ] **Step 2: Çalıştır** — `bun scripts/selfcheck-notes.ts` → hata.
- [ ] **Step 3: `src/notes.ts` yaz.** `mergeIncomingNotes`: düzenlenen not gelende yoksa (öbür pencere sildi) taslağı yine listede tut.
- [ ] **Step 4: Çalıştır** — `notes ok`.
- [ ] **Step 5: Commit** — `git commit -m "feat(notes): pure notes logic and self-check"`

### Task 3: Kayıt kancaları, takvim kaynağı, hatırlatma

**Files:**
- Create: `src/hooks/useTodos.ts`, `src/hooks/useNotes.ts`
- Modify: `src/hooks/useLocalCalendar.ts` (todo kaynağı)
- Modify: `src/Calendar.tsx:72,133,149` (kaynak listesi, tıklama)
- Modify: `src/App.tsx:815-842` (hatırlatma)
- Modify: `src/locales/*.json` (`todos.calendarName`)

**Interfaces:**
- Consumes: Task 1 ve 2'nin tümü.
- Produces:
  - `useTodos(): { todos: Todo[]; save(next: Todo[]): void }` — `useLocalEvents` deseni: `load_settings` → `sanitizeTodos(s[TODOS_KEY])`, `useSettingsSync({ [TODOS_KEY]: v => setTodos(sanitizeTodos(v)) })`, `save` = `setTodos` + `invoke("save_setting", { key: TODOS_KEY, value: next })`.
  - `useNotes(): { notes: Note[]; save(next: Note[]): void }` — aynı desen, `NOTES_KEY`.
  - Olay adı `"open-todos"` (yük yok): takvimden yayılır, notch dinler (Task 4/5).

- [ ] **Step 1: Kancaları yaz** (`useLocalEvents` kopyası, mantık yok).
- [ ] **Step 2: `useLocalCalendar`** — `useTodos()` çağır, `occurrences` listesine `todosToCalEvents(todos, from, to)` ekle; ad eşlemesine `TODO_SOURCE → t("todos.calendarName")` ekle; `useMemo` bağımlılıklarına `todos`.
- [ ] **Step 3: `Calendar.tsx`** — `sourceKey`: `e.source === "todo" ? TODO_SOURCE`; kaynak listesine `{ key: TODO_SOURCE, name: t("todos.calendarName"), color: TODO_COLOR }` (aç/kapa mevcut mekanizmayla); olay seçme yolunda (`pick`, satır 149 civarı) `e.source === "todo"` ise `emit("open-todos")` ve çık, düzenleme penceresi açılmaz.
- [ ] **Step 4: App.tsx hatırlatma** — `const todoState = useTodos(); const todosRef = useRef(todoState.todos); todosRef.current = todoState.todos;`. `check` içinde: `[...dueReminders(localEventsRef.current, now), ...dueTodoReminders(todosRef.current, now)].find(r => !fired[r.key])`. `notifyReminder`: `r.key.startsWith("todo:")` ise `app: t("todos.calendarName")` ve `body` saat; değilse eskisi gibi.
- [ ] **Step 5: Dil** — altı dosyaya `"todos.calendarName"`: tr `Yapılacaklar`, en `To-do`, de `Aufgaben`, es `Tareas`, fr `À faire`, ar `المهام`.
- [ ] **Step 6: Doğrula** — `bunx tsc --noEmit` hatasız; `bun scripts/selfcheck-calendar.ts` ve `selfcheck-todos.ts` geçer.
- [ ] **Step 7: Commit** — `git commit -m "feat(todos): calendar source and reminders"`

### Task 4: Panel bileşeni (`NotchNotes`)

**Files:**
- Create: `src/components/NotchNotes.tsx`, `src/components/NotchNotes.css`
- Modify: `src/locales/*.json` (aşağıdaki anahtarlar)

**Interfaces:**
- Consumes: `useTodos`, `useNotes`, Task 1/2 fonksiyonları, `useWeekStart()` (`src/weekStart.ts`), `useT`, `dateLocale` (`src/i18n.ts`).
- Produces: `export function NotchNotes(props: { open: boolean; hour12: boolean }): JSX.Element` — `open` = notch açık mı (false olunca taslak hemen kaydedilir).

Davranış (spec'ten, karar verilmiş olanlar):
- Üstte iki sekme; seçim `localStorage["cyexs-notes-tab"]`, varsayılan `"todos"`. Bileşen `listen("open-todos")` ile Yapılacaklar sekmesine geçer.
- Kaydırılabilir listeler `className="notes-scroll"` taşır (Task 5 tekerlek kuralı).
- Klavye: herhangi bir `input`/`textarea`'ya `onMouseDown` → `invoke("set_window_keyboard_focus", { enabled: true })`; unmount'ta `enabled: false` (NotchChat deseni; hover'da odak çalınmaz).
- **Yapılacaklar:** metin kutusu (`maxLength=500`, Enter ekler); altında `Bugün` `Yarın` `Bu hafta` `📅` düğmeleri (tek seçili; seçiliye tekrar basmak kaldırır; `Bu hafta` = `weekEndDay(new Date(), weekStart)`); `📅` küçük ay ızgarası açar (kurucunun seçimi: `NotchCalendar` ay ızgarasından uyarlamak ya da 7×6 basit ızgara); saat `<input type="time">`, gün seçili değilse `disabled`. `addTodo` `null` dönerse `todos.full` gösterilir. Satır: daire tik (`done` ↔, `doneAt = Date.now()`), metin, gün etiketi (bugün/yarın sözcük, 7 gün içi kısa gün adı, sonrası `toLocaleDateString(dateLocale(), { day: "numeric", month: "short" })`, saat varsa `hour12`'ye göre), `isOverdue` ise kırmızı sınıf; satıra tıklayınca metin yerinde düzenlenir (Enter/blur kaydeder, boş bırakmak eski metni korur), gün düğmeleri o satır için kullanılır; çöp simgesi siler. Bitenler `todos.doneCount` başlığı altında katlı, açınca liste + `todos.clearDone`.
- **Notlar:** liste (`visibleNotes`, başlık `noteTitle`, altında kısa tarih); `notes.new` düğmesi; boşsa `notes.empty`. Not açılınca `textarea` (`maxLength=20000`) + geri + sil (satır içi onay: `notes.deleteConfirm` + `notes.delete`/`notes.cancel`). Kayıt: her tuşta 600 ms `setTimeout` yeniden kurulur; `open` false olunca, geri düğmesinde ve unmount'ta bekleyen kayıt hemen yapılır (`upsertNote` → `save`). `upsertNote` `null` dönerse `notes.full`. Dışarıdan gelen `notes` değişince açık taslak `mergeIncomingNotes` ile korunur: taslak kaydedilmemişse (`dirty`) taslak kalır, değilse metin gelenden yenilenir.
- Simgeler lucide-react (`StickyNote`, `ListTodo`, `Trash2`, `CalendarDays`, `Clock`, `ChevronLeft`, `Plus`); renkler mevcut CSS değişkenleri (`--nectar-*`) ile, takvim paneliyle uyumlu.

Dil anahtarları (tr / en; de, es, fr, ar aynı anlamla çevrilir):

| anahtar | tr | en |
|---|---|---|
| `panel.notes` | Notlar | Notes |
| `notes.tabNotes` | Notlar | Notes |
| `notes.tabTodos` | Yapılacaklar | To-do |
| `notes.new` | Yeni not | New note |
| `notes.empty` | Henüz not yok | No notes yet |
| `notes.placeholder` | Yaz... | Write... |
| `notes.back` | Geri | Back |
| `notes.delete` | Sil | Delete |
| `notes.deleteConfirm` | Bu not silinsin mi? | Delete this note? |
| `notes.cancel` | Vazgeç | Cancel |
| `notes.full` | En fazla 100 not tutulabilir | You can keep up to 100 notes |
| `todos.placeholder` | Yeni iş... | New task... |
| `todos.today` | Bugün | Today |
| `todos.tomorrow` | Yarın | Tomorrow |
| `todos.thisWeek` | Bu hafta | This week |
| `todos.pickDate` | Tarih seç | Pick a date |
| `todos.time` | Saat | Time |
| `todos.doneCount` | {n} bitti | {n} done |
| `todos.clearDone` | Bitenleri temizle | Clear done |
| `todos.empty` | Yapılacak iş yok | Nothing to do |
| `todos.full` | En fazla 300 iş tutulabilir | You can keep up to 300 tasks |

- [ ] **Step 1: Dil anahtarlarını altı dosyaya ekle.**
- [ ] **Step 2: Bileşeni ve CSS'i yaz.**
- [ ] **Step 3: Doğrula** — `bunx tsc --noEmit` hatasız.
- [ ] **Step 4: Commit** — `git commit -m "feat(notes): notch notes and to-do panel component"`

### Task 5: Notch'a bağlama ve ayarlar

**Files:**
- Modify: `src/panelOrder.ts:1` — `DEFAULT_PANEL_ORDER` sonuna `"notes"`
- Modify: `src/App.tsx` — satır 573 (mod tipi), 749-752 (durum), 1043-1046 (senkron), 1257-1270 (`availableNotchModes`), 2134 civarı (kapalı panelden çıkış), 2170-2226 (genişlik/yükseklik), 2248 (`isPanelOpen`), 1279 (tekerlek), render (shelf bloğunun yanına), `chat-hotkey` dinleyicisinin yanına `open-todos`
- Modify: `src/settings/useSettings.ts` (`panelNotes`, `togglePanelNotes`, senkron; `panelShelf` deseni)
- Modify: `src/settings/NotchTab.tsx:46-52,491-492` (simge `StickyNote`, `enabled`/`onToggle` eşlemesi)

**Interfaces:**
- Consumes: `NotchNotes` (Task 4), `"open-todos"` olayı (Task 3).

- [ ] **Step 1: panelOrder ve ayarlar** — `"notes"` ekle; `useSettings`'e `panelNotes` (anahtar `cyexs-panel-notes-enabled`, `!== "false"` → varsayılan açık), toggle, `useSettingsSync` satırı; `NotchTab` eşlemelerine `notes: panelNotes` / `notes: togglePanelNotes`; prop tipleri.
- [ ] **Step 2: App.tsx durum ve mod listesi** — mod birleşimine `'notes'`; `panelNotes` durumu + senkron (shelf deseni); `availableNotchModes` içindeki iki sabit dizinin sonuna `'notes'` ve tip; filtre `if (m === 'notes' && (!isNotchWindow || !panelNotes)) return false;`; kapalı panel effect'ine `(nectarMode === 'notes' && !panelNotes)`.
- [ ] **Step 3: Boyut ve görünüm** — `getDynamicWidth`: `if (nectarMode === 'notes') return Math.max(400, widgetsRowWidth);`; yükseklik: `if (nectarMode === 'notes') return 340;`; `isPanelOpen`'a `nectarMode === 'notes'`; `handleWheel` seçicisi `'.cal-scroll, .cv-list, .notes-scroll'`.
- [ ] **Step 4: Render** — shelf `AnimatePresence` deseniyle: `{nectarMode === 'notes' && <motion.div key="notes" ... onClick={e => e.stopPropagation()}><NotchNotes open={isHovered} hour12={!timeFormat24h} /></motion.div>}`.
- [ ] **Step 5: `open-todos`** — yalnız `windowLabel === 'main'`: `localStorage.setItem("cyexs-notes-tab", "todos"); clearTimeout(shelfCollapseTimer.current); setIsHovered(true); setCyexsMode('notes');` (`openChat` deseni). `panelNotes` kapalıysa hiçbir şey yapma.
- [ ] **Step 6: Doğrula** — `bunx tsc --noEmit`; tüm self-check'ler (`calendar`, `todos`, `notes`, `stacks`, `chat`, `widgets`, `mascot`) geçer; `cd src-tauri; cargo test` (bilinen eski hata `native_uninstall::tests::dedicated_dir_needs_nectar_in_its_name` dışında) geçer.
- [ ] **Step 7: Elle deneme** (release derleme + kurulum, kullanıcıyla):
  - Panel tekerlekle gelir; ayarlardan kapatınca kaybolur, sıralamada görünür.
  - İş ekle (günsüz, Bugün, Yarın, Bu hafta, 📅, saatli); sıralama spec'e uyar; geçmiş saat kırmızı.
  - Tik at → "1 bitti" altına iner; temizle siler; takvimden de düşer.
  - Saatli iş 1-2 dk sonraya → notch bildirimi bir kez gelir.
  - Takvim penceresinde iş satırına tık → notch Yapılacaklar açılır.
  - Not yaz, 600 ms dolmadan fareyi notch'tan çek → yeniden açınca yazı duruyor.
  - İki monitörde aynı not: birinde yazarken diğerinde değiştir → taslak ezilmiyor.
  - Dili İngilizce ve Arapça yap → metinler çevrili, düzen bozulmuyor.
  - `scripts/measure.ps1` ile boşta CPU/RAM `docs/footprint.md` son satırına yakın.
- [ ] **Step 8: Commit** — `git commit -m "feat(notes): notes and to-do notch panel"`
