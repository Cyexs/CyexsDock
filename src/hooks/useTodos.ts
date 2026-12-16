import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useSettingsSync } from "./useSettingsSync";
import { TODOS_KEY, sanitizeTodos, type Todo } from "../todos";

/** To-do list, live across windows (settings-changed). */
export function useTodos() {
  const [todos, setTodos] = useState<Todo[]>([]);

  useEffect(() => {
    let alive = true;
    invoke<Record<string, unknown>>("load_settings")
      .then((s) => alive && setTodos(sanitizeTodos(s?.[TODOS_KEY])))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  useSettingsSync({ [TODOS_KEY]: (v) => setTodos(sanitizeTodos(v)) });

  const save = (next: Todo[]) => {
    setTodos(next);
    invoke("save_setting", { key: TODOS_KEY, value: next }).catch(() => {});
  };

  return { todos, save };
}
