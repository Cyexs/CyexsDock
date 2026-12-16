import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useSettingsSync } from "./useSettingsSync";
import { TODOS_KEY, sanitizeTodos, type Todo } from "../todos";

/** To-do list, live across windows (settings-changed). */
export function useTodos() {
  const [todos, setTodos] = useState<Todo[]>([]);

  // Until the stored list is known, a save would overwrite it with a near-empty one.
  const loaded = useRef(false);
  useEffect(() => {
    let alive = true;
    invoke<Record<string, unknown>>("load_settings")
      .then((s) => {
        if (!alive || loaded.current) return; // a newer value already came in through settings-changed
        loaded.current = true;
        setTodos(sanitizeTodos(s?.[TODOS_KEY]));
      })
      .catch(() => {
        loaded.current = true; // nothing readable to protect; let the user save
      });
    return () => {
      alive = false;
    };
  }, []);

  useSettingsSync({
    [TODOS_KEY]: (v) => {
      loaded.current = true;
      setTodos(sanitizeTodos(v));
    },
  });

  const save = (next: Todo[]) => {
    if (!loaded.current) return;
    setTodos(next);
    invoke("save_setting", { key: TODOS_KEY, value: next }).catch(() => {});
  };

  return { todos, save };
}
