import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useSettingsSync } from "./useSettingsSync";
import { NOTES_KEY, sanitizeNotes, type Note } from "../notes";

/** Notes, live across windows (settings-changed). onIncoming lets the open editor keep its draft. */
export function useNotes(onIncoming?: (incoming: Note[]) => Note[]) {
  const [notes, setNotes] = useState<Note[]>([]);

  useEffect(() => {
    let alive = true;
    invoke<Record<string, unknown>>("load_settings")
      .then((s) => alive && setNotes(sanitizeNotes(s?.[NOTES_KEY])))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  useSettingsSync({
    [NOTES_KEY]: (v) => {
      const incoming = sanitizeNotes(v);
      setNotes(onIncoming ? onIncoming(incoming) : incoming);
    },
  });

  const save = (next: Note[]) => {
    setNotes(next);
    invoke("save_setting", { key: NOTES_KEY, value: next }).catch(() => {});
  };

  return { notes, save };
}
