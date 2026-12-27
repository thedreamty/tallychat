import { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ChannelViewers } from "../api/types";
import { BrandMark, IconEye } from "./Icons";
import { PlatformIcon } from "./PlatformIcon";

const isTauriEnv = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

interface TitleBarProps {
  connectedCount: number;
  emoteCount: number;
  viewers: ChannelViewers[];
  totalViewers: number;
  compactMode: boolean;
  alwaysOnTop: boolean;
  hasMessages: boolean;
  onToggleCompact: () => void;
  onToggleAlwaysOnTop: () => void;
  onClearHistory: () => Promise<void>;
}

export function TitleBar({
  connectedCount,
  emoteCount,
  viewers,
  totalViewers,
  compactMode,
  alwaysOnTop,
  hasMessages,
  onToggleCompact,
  onToggleAlwaysOnTop,
  onClearHistory,
}: TitleBarProps) {
  const [maximized, setMaximized] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [viewersOpen, setViewersOpen] = useState(false);
  const pillRef = useRef<HTMLButtonElement | null>(null);
  const popoverRef = useRef<HTMLDivElement | null>(null);
  const tauri = isTauriEnv();

  useEffect(() => {
    if (!tauri) return;
    const win = getCurrentWindow();
    let mounted = true;
    win.isMaximized().then((m) => {
      if (mounted) setMaximized(m);
    });
    const unlistenPromise = win.onResized(async () => {
      try {
        const m = await win.isMaximized();
        if (mounted) setMaximized(m);
      } catch {
        // ignore closed window race
      }
    });
    return () => {
      mounted = false;
      unlistenPromise.then((fn) => fn());
    };
  }, [tauri]);

  useEffect(() => {
    if (!confirmClear) return;
    const timer = window.setTimeout(() => setConfirmClear(false), 4000);
    return () => window.clearTimeout(timer);
  }, [confirmClear]);

  useEffect(() => {
    if (!viewersOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        popoverRef.current?.contains(target) ||
        pillRef.current?.contains(target)
      ) {
        return;
      }
      setViewersOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setViewersOpen(false);
    };
    document.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [viewersOpen]);

  useEffect(() => {
    if (viewers.length === 0 && viewersOpen) {
      setViewersOpen(false);
    }
  }, [viewers.length, viewersOpen]);

  const handleMinimize = () => {
    if (tauri) void getCurrentWindow().minimize();
  };

  const handleToggleMaximize = () => {
    if (tauri) void getCurrentWindow().toggleMaximize();
  };

  const handleClose = () => {
    if (tauri) void getCurrentWindow().close();
  };

  const handleCompactClear = async () => {
    if (!confirmClear) {
      setConfirmClear(true);
      return;
    }
    setConfirmClear(false);
    await onClearHistory();
  };

  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="titlebar-left" data-tauri-drag-region>
        <BrandMark size={18} />
        <span className="titlebar-name">TallyChat</span>
        <span
          className={`tally-dot${connectedCount > 0 ? " live" : ""}`}
          title={
            connectedCount > 0
              ? `Подключено каналов: ${connectedCount}, эмоутов: ${emoteCount}`
              : `Нет активных подключений, эмоутов: ${emoteCount}`
          }
          aria-hidden="true"
        />
        {!compactMode && emoteCount > 0 && (
          <span className="titlebar-meta mono" data-tauri-drag-region>
            эмоуты: {emoteCount}
          </span>
        )}
        {viewers.length > 0 && (
          <button
            ref={pillRef}
            type="button"
            className={`viewer-pill${viewersOpen ? " active" : ""}`}
            data-tauri-drag-region="false"
            aria-expanded={viewersOpen}
            aria-haspopup="dialog"
            aria-label={`Зрителей онлайн: ${totalViewers}`}
            title="Зрители по подключённым каналам"
            onClick={() => setViewersOpen((v) => !v)}
          >
            <IconEye size={14} />
            <span className="mono">{totalViewers.toLocaleString("ru-RU")}</span>
          </button>
        )}
      </div>

      {viewersOpen && viewers.length > 0 && (
        <div
          ref={popoverRef}
          className="viewer-popover"
          role="dialog"
          aria-label="Онлайн по платформам"
          data-tauri-drag-region="false"
        >
          <div className="viewer-popover-head">
            <span>Зрители онлайн</span>
            <strong className="mono">{totalViewers.toLocaleString("ru-RU")}</strong>
          </div>
          <div className="viewer-popover-list">
            {viewers.map((ch) => (
              <div key={ch.connector_id} className="viewer-popover-row">
                <div className="viewer-popover-chan">
                  <PlatformIcon platform={ch.platform} size={15} />
                  <span className="viewer-popover-name">{ch.label || ch.channel}</span>
                  {ch.is_test && <span className="test-tag">TEST</span>}
                </div>
                <span className={`mono viewer-popover-count${ch.is_live ? " live" : ""}`}>
                  {ch.is_live ? ch.count.toLocaleString("ru-RU") : "офлайн"}
                </span>
              </div>
            ))}
          </div>
        </div>
      )}

      <div className="titlebar-actions" data-tauri-drag-region="false">
        {compactMode && (
          <button
            type="button"
            className="titlebar-btn danger"
            disabled={!hasMessages}
            onClick={() => void handleCompactClear()}
            title="Очистить чат и историю"
          >
            <span>{confirmClear ? "Точно очистить?" : "Очистить"}</span>
          </button>
        )}

        <button
          type="button"
          className={`titlebar-btn${compactMode ? " active" : ""}`}
          aria-pressed={compactMode}
          aria-label={compactMode ? "Выйти из компактного режима" : "Компактный режим"}
          title={compactMode ? "Вернуться в полную консоль (Esc)" : "Оставить только чат"}
          onClick={onToggleCompact}
        >
          <svg width="15" height="15" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <rect x="2" y="3" width="12" height="10" rx="1.5" stroke="currentColor" strokeWidth="1.4" />
            <path d="M5 7h6M5 9.5h4" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
          </svg>
          <span>{compactMode ? "Полный" : <span className="titlebar-btn-label">Компактный режим</span>}</span>
        </button>

        <button
          type="button"
          className={`titlebar-btn${alwaysOnTop ? " active" : ""}`}
          aria-pressed={alwaysOnTop}
          aria-label="Поверх всех окон"
          title="Поверх всех окон"
          onClick={onToggleAlwaysOnTop}
        >
          <svg width="15" height="15" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path d="M5 2.5h6l-1 4 2 1.8v1.2H4V8.3l2-1.8-1-4Z" stroke="currentColor" strokeWidth="1.35" strokeLinejoin="round" />
            <path d="M8 9.5v4" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
          </svg>
        </button>

        {tauri && (
          <div className="win-controls">
            <button
              type="button"
              className="win-btn"
              onClick={handleMinimize}
              aria-label="Свернуть окно"
              title="Свернуть"
            >
              <svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
                <path d="M2 6h8" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
              </svg>
            </button>
            <button
              type="button"
              className="win-btn"
              onClick={handleToggleMaximize}
              aria-label={maximized ? "Восстановить размер" : "Развернуть окно"}
              title={maximized ? "Восстановить" : "Развернуть"}
            >
              <svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
                {maximized ? (
                  <>
                    <rect x="2" y="3.5" width="6.5" height="6.5" rx="0.8" stroke="currentColor" strokeWidth="1.25" />
                    <path d="M4 3.5V2.2h6v6h-1.3" stroke="currentColor" strokeWidth="1.25" />
                  </>
                ) : (
                  <rect x="2" y="2" width="8" height="8" rx="1" stroke="currentColor" strokeWidth="1.3" />
                )}
              </svg>
            </button>
            <button
              type="button"
              className="win-btn win-close"
              onClick={handleClose}
              aria-label="Закрыть TallyChat"
              title="Закрыть"
            >
              <svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
                <path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
              </svg>
            </button>
          </div>
        )}
      </div>
    </header>
  );
}
