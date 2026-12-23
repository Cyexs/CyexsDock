/** One clipboard history entry, as the Rust side (clipboard_history.rs) stores it. */
export interface Clip {
  id: number;
  kind: "text" | "image";
  text?: string;
  thumb?: string;
  w: number;
  h: number;
  pinned: boolean;
  time: number;
}

/** Pinned first, then newest first. A search matches text only, so images hide while searching. */
export function visibleClips(clips: Clip[], query: string): Clip[] {
  const q = fold(query.trim());
  return clips
    .filter((c) => !q || (c.kind === "text" && fold(c.text ?? "").includes(q)))
    .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.time - a.time);
}

/** Same result in a Turkish or English webview: "İ" and "I" both fold to "i". */
const fold = (s: string) => s.toLocaleLowerCase("en").normalize("NFD").replace(/\u0307/g, "");

/** The first non-blank line, with runs of spaces collapsed, for a one-row preview. */
export function clipPreview(text: string, max = 120): string {
  const line = text.split(/\r?\n/).find((l) => l.trim()) ?? "";
  return line.replace(/\s+/g, " ").trim().slice(0, max);
}
