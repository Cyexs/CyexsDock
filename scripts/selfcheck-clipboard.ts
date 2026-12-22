// Self-check for the clipboard helpers: bun scripts/selfcheck-clipboard.ts
import { clipPreview, visibleClips, type Clip } from "../src/clipboard.ts";

const eq = (a: unknown, b: unknown, m: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) {
    console.error("FAIL", m, a, b);
    process.exit(1);
  }
};

const clip = (id: number, time: number, extra: Partial<Clip> = {}): Clip => ({ id, kind: "text", text: `t${id}`, w: 0, h: 0, pinned: false, time, ...extra });
const list = [clip(1, 10), clip(2, 30), clip(3, 20, { pinned: true }), clip(4, 40, { kind: "image", text: undefined })];

eq(visibleClips(list, "").map((c) => c.id), [3, 4, 2, 1], "pinned first, then newest");
eq(visibleClips(list, "  T2 ").map((c) => c.id), [2], "search ignores case and spaces");
eq(visibleClips(list, "t").map((c) => c.id), [3, 2, 1], "images hide while searching");
eq(visibleClips([clip(5, 1, { text: "İSTANBUL" })], "istanbul").map((c) => c.id), [5], "Turkish dotted I");
eq(list.map((c) => c.id), [1, 2, 3, 4], "input not mutated");
eq(clipPreview("\n\n  merhaba   dünya \nikinci"), "merhaba dünya", "first line");
eq(clipPreview("a".repeat(200)).length, 120, "preview clip");
eq(clipPreview("   \n "), "", "blank");
console.log("clipboard ok");
