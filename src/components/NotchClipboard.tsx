import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { startDrag } from "@crabnebula/tauri-plugin-drag";
import { Check, Pin, PinOff, Search, Trash2 } from "lucide-react";
import { useT } from "../i18n";
import { clipPreview, visibleClips, type Clip } from "../clipboard";
import "./NotchNotes.css";
import "./NotchClipboard.css";

/** The notch window takes keyboard focus only when the user clicks the search box, so hovering never steals focus. */
function grabKeys(el: HTMLElement | null) {
  invoke("set_window_keyboard_focus", { enabled: true }).catch(() => {}).finally(() => el?.focus());
}

interface Props {
  onDragOutStart: () => void;
  onDragOutEnd: () => void;
}

export function NotchClipboard({ onDragOutStart, onDragOutEnd }: Props) {
  const t = useT();
  const [clips, setClips] = useState<Clip[]>([]);
  const [query, setQuery] = useState("");
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const [failed, setFailed] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const panelRef = useRef<HTMLDivElement>(null);
  const press = useRef<{ clip: Clip; out: boolean } | null>(null);
  const textIcon = useRef<string | null>(null);
  const copiedTimer = useRef<ReturnType<typeof setTimeout>>(undefined);

  useEffect(() => {
    const load = () => invoke<Clip[]>("clip_list").then(setClips).catch(() => {});
    load();
    invoke<string | null>("shelf_drag_icon").then((icon) => { textIcon.current = icon; }).catch(() => {});
    const un = listen("clip-changed", load);
    return () => {
      un.then((f) => f());
      clearTimeout(copiedTimer.current);
      invoke("set_window_keyboard_focus", { enabled: false }).catch(() => {});
    };
  }, []);

  const copy = (clip: Clip) => {
    invoke("clip_copy", { id: clip.id })
      .then(() => {
        setFailed(false);
        setCopiedId(clip.id);
        clearTimeout(copiedTimer.current);
        copiedTimer.current = setTimeout(() => setCopiedId(null), 1200);
      })
      .catch(() => setFailed(true));
  };

  const dragOut = async (clip: Clip) => {
    const icon = clip.thumb ?? textIcon.current;
    const path = clip.kind === "image"
      ? await invoke<string | null>("clip_file", { id: clip.id }).catch(() => null)
      : await invoke<string | null>("shelf_text_file", { text: clip.text ?? "" }).catch(() => null);
    if (!icon || !path) return;
    onDragOutStart();
    try {
      await startDrag({ item: [path], icon, mode: "copy" });
    } catch { /* drag was cancelled or refused */ }
    onDragOutEnd();
  };

  const list = visibleClips(clips, query);
  const hasUnpinned = clips.some((c) => !c.pinned);

  return (
    <div className="nn" ref={panelRef}>
      <label className="nc-search">
        <Search size={11} />
        <input
          value={query}
          placeholder={t("clip.search")}
          onMouseDown={(e) => grabKeys(e.currentTarget)}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Escape") setQuery(""); }}
        />
      </label>
      <div className="nn-list nc-list notes-scroll">
        {list.length === 0 && <div className="nn-empty">{t(clips.length === 0 ? "clip.empty" : "clip.noMatch")}</div>}
        {list.map((clip) => (
          <div
            key={clip.id}
            role="button"
            tabIndex={0}
            className={`nc-row${clip.pinned ? " pinned" : ""}`}
            title={clip.kind === "text" ? clip.text?.slice(0, 500) : `${clip.w} × ${clip.h}`}
            onClick={() => copy(clip)}
            onKeyDown={(e) => { if (e.key === "Enter") copy(clip); }}
            onPointerDown={(e) => {
              if (e.button !== 0) return;
              press.current = { clip, out: false };
              e.currentTarget.setPointerCapture(e.pointerId);
            }}
            onPointerMove={(e) => {
              const state = press.current;
              const rect = panelRef.current?.getBoundingClientRect();
              if (!state || state.out || !rect) return;
              if (e.clientX < rect.left || e.clientX > rect.right || e.clientY > rect.bottom || e.clientY < rect.top - 20) {
                state.out = true;
                e.currentTarget.releasePointerCapture(e.pointerId);
                dragOut(state.clip);
              }
            }}
            onPointerUp={() => { press.current = null; }}
            onPointerCancel={() => { press.current = null; }}
          >
            {clip.kind === "image" && clip.thumb ? (
              <img className="nc-thumb" src={clip.thumb} alt="" draggable={false} />
            ) : (
              <span className="nc-text">{clipPreview(clip.text ?? "")}</span>
            )}
            {clip.kind === "image" && <span className="nc-size">{clip.w} × {clip.h}</span>}
            {copiedId === clip.id ? (
              <span className="nc-copied"><Check size={11} /> {t("clip.copied")}</span>
            ) : (
              <span className="nc-actions">
                <button
                  className="nn-icon"
                  aria-label={t(clip.pinned ? "clip.unpin" : "clip.pin")}
                  title={t(clip.pinned ? "clip.unpin" : "clip.pin")}
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={(e) => { e.stopPropagation(); invoke("clip_pin", { id: clip.id, pinned: !clip.pinned }).catch(() => {}); }}
                >
                  {clip.pinned ? <PinOff size={11} /> : <Pin size={11} />}
                </button>
                <button
                  className="nn-icon"
                  aria-label={t("clip.delete")}
                  title={t("clip.delete")}
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={(e) => { e.stopPropagation(); invoke("clip_delete", { id: clip.id }).catch(() => {}); }}
                >
                  <Trash2 size={11} />
                </button>
              </span>
            )}
          </div>
        ))}
      </div>
      {failed && <div className="nn-warn">{t("clip.failed")}</div>}
      {hasUnpinned && (confirmClear ? (
        <span className="nn-confirm nc-clear">
          {t("clip.clearConfirm")}
          <button className="nn-link danger" onClick={() => { setConfirmClear(false); invoke("clip_clear").catch(() => {}); }}>{t("clip.clear")}</button>
          <button className="nn-link" onClick={() => setConfirmClear(false)}>{t("notes.cancel")}</button>
        </span>
      ) : (
        <button className="nn-link nc-clear" onClick={() => setConfirmClear(true)}>{t("clip.clear")}</button>
      ))}
    </div>
  );
}
