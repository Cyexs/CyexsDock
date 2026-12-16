import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useSettingsSync } from "./useSettingsSync";
import { NOTES_KEY, sanitizeNotes, type Note } from "../notes";

/** Notes, live across windows (settings-changed). onIncoming lets the open editor keep its draft. */
export function useNotes(onIncoming?: (incoming: Note[]) => Note[]) {
  const [notes, setNotes] = useState<Note[]>([]);

  // Until the stored list is known, a save would overwrite it with a near-empty one.
  const loaded = useRef(false);
  useEffect(() => {
    let alive = true;
    invoke<Record<string, unknown>>("load_settings")
      .then((s) => {
        if (!alive || loaded.current) return; // a newer value already came in through settings-changed
        loaded.current = true;
        setNotes(sanitizeNotes(s?.[NOTES_KEY]));
      })
      .catch(() => {
        loaded.current = true; // nothing readable to protect; let the user save
      });
    return () => {
      alive = false;
    };
  }, []);

  useSettingsSync({
    [NOTES_KEY]: (v) => {
      loaded.current = true;
      const incoming = sanitizeNotes(v);
      setNotes(onIncoming ? onIncoming(incoming) : incoming);
    },
  });

  const save = (next: Note[]) => {
    if (!loaded.current) return;
    setNotes(next);
    invoke("save_setting", { key: NOTES_KEY, value: next }).catch(() => {});
  };

  return { notes, save };
}
