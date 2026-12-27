import { useEffect, useState } from "react";
import { overlayBaseUrl } from "../api/client";
import type {
  ChatAnimation,
  ChatLayoutMode,
  OverlayConfig,
  OverlayTheme,
  Platform,
} from "../api/types";
import { StudioColorField, StudioRange, StudioSelect, StudioSwitch } from "../components/StudioControls";

interface OverlayViewProps {
  overlay: OverlayConfig;
  overlayClients: number;
  onUpdateOverlay: (next: OverlayConfig) => Promise<void>;
  onSendTestMessage: (platform: Platform, author: string, text: string) => Promise<void>;
}

type OverlayTab = "setup" | "colors" | "layout";
type PreviewMode = "chat" | "viewers";
type ViewerAlign = "left" | "center" | "right";

const PRESETS: Record<OverlayTheme, Partial<OverlayConfig>> = {
  "broadcast-lower-third": {
    theme: "broadcast-lower-third",
    message_bg_color: "#181A1E",
    message_bg_opacity: 86,
    chat_bg_color: "#111214",
    chat_bg_opacity: 0,
    text_color: "#F2F0EB",
    border_color: "#2C3038",
    show_message_border: true,
    message_radius_px: 6,
    message_gap_px: 6,
    message_padding_px: 10,
    layout_mode: "inline",
    message_animation: "slide-up",
  },
  "compact-rail": {
    theme: "compact-rail",
    message_bg_color: "#111214",
    message_bg_opacity: 76,
    chat_bg_color: "#111214",
    chat_bg_opacity: 0,
    text_color: "#F2F0EB",
    border_color: "#2C3038",
    show_message_border: false,
    message_radius_px: 4,
    message_gap_px: 4,
    message_padding_px: 7,
    layout_mode: "inline",
  },
  "clean-paper": {
    theme: "clean-paper",
    message_bg_color: "#FCFBF8",
    message_bg_opacity: 95,
    chat_bg_color: "#F4F2ED",
    chat_bg_opacity: 0,
    text_color: "#18191C",
    border_color: "#D5CFC3",
    show_message_border: true,
    message_radius_px: 6,
    message_gap_px: 6,
    message_padding_px: 10,
    layout_mode: "stacked",
  },
};

export function OverlayView({
  overlay,
  overlayClients,
  onUpdateOverlay,
  onSendTestMessage,
}: OverlayViewProps) {
  const [tab, setTab] = useState<OverlayTab>("setup");
  const [previewMode, setPreviewMode] = useState<PreviewMode>("chat");
  const [viewersBreakdown, setViewersBreakdown] = useState(true);
  const [viewersAlign, setViewersAlign] = useState<ViewerAlign>("left");
  const [draft, setDraft] = useState<OverlayConfig>(overlay);
  const [copiedChat, setCopiedChat] = useState(false);
  const [copiedViewers, setCopiedViewers] = useState(false);
  const [saveMessage, setSaveMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  useEffect(() => {
    setDraft(overlay);
  }, [overlay]);

  const baseUrl = overlayBaseUrl(overlay.port);
  const chatUrl = `${baseUrl}/overlay/chat`;
  const viewersParams = new URLSearchParams();
  if (viewersBreakdown) viewersParams.set("breakdown", "1");
  if (viewersAlign !== "left") viewersParams.set("align", viewersAlign);
  const viewersQs = viewersParams.toString();
  const viewersUrl = `${baseUrl}/overlay/viewers${viewersQs ? `?${viewersQs}` : ""}`;

  const applyPatch = async (patch: Partial<OverlayConfig>, notice = "Изменения применены.") => {
    const next = { ...draft, ...patch };
    setDraft(next);
    setErrorMessage(null);
    setSaveMessage(null);
    try {
      await onUpdateOverlay(next);
      setSaveMessage(notice);
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
    }
  };

  const applyPreset = async (theme: OverlayTheme) => {
    await applyPatch(PRESETS[theme], "Применён пресет оформления.");
  };

  const copyUrl = async (url: string, target: PreviewMode) => {
    setErrorMessage(null);
    try {
      await navigator.clipboard.writeText(url);
      if (target === "chat") {
        setCopiedChat(true);
        window.setTimeout(() => setCopiedChat(false), 1800);
      } else {
        setCopiedViewers(true);
        window.setTimeout(() => setCopiedViewers(false), 1800);
      }
    } catch {
      setErrorMessage("Не удалось скопировать в буфер обмена. Выделите ссылку вручную.");
    }
  };

  return (
    <>
      <header className="view-header">
        <div className="view-header-title">
          <h1>OBS и вид чата</h1>
          <span className="hint-text mono">Подключено к оверлею: {overlayClients}</span>
        </div>
        <div className="view-header-actions">
          <button
            type="button"
            className="btn btn-sm btn-primary"
            onClick={() => void onSendTestMessage("twitch", "obs_check", "Тест оформления в реальном времени.")}
          >
            Отправить тест-сообщение
          </button>
        </div>
      </header>

      <div className="scroll-view">
        <div className="overlay-grid">
          <div className="section-stack">
            <div className="subtabs" role="tablist" aria-label="Разделы настройки вида чата">
              {(
                [
                  ["setup", "Подключение OBS"],
                  ["colors", "Цвета и фон"],
                  ["layout", "Шрифт и элементы"],
                ] as Array<[OverlayTab, string]>
              ).map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  role="tab"
                  aria-selected={tab === id}
                  className={`subtab-btn${tab === id ? " active" : ""}`}
                  onClick={() => setTab(id)}
                >
                  {label}
                </button>
              ))}
            </div>

            {tab === "setup" && (
              <section className="panel-section section-stack" style={{ gap: 16 }}>
                <h2>Ссылка Browser Source для OBS</h2>
                <div className="field">
                  <label htmlFor="obs-chat-url">Адрес чата эфира (прозрачный фон)</label>
                  <div className="url-copy-row">
                    <input id="obs-chat-url" className="input" readOnly value={chatUrl} />
                    <button
                      type="button"
                      className="btn btn-primary"
                      onClick={() => void copyUrl(chatUrl, "chat")}
                    >
                      {copiedChat ? "Скопировано" : "Копировать"}
                    </button>
                  </div>
                </div>

                <div
                  className="section-stack"
                  style={{ gap: 12, borderTop: "1px solid var(--border)", paddingTop: 14 }}
                >
                  <h3>Счётчик зрителей для OBS</h3>
                  <div className="field">
                    <label htmlFor="obs-viewers-url">Адрес виджета зрителей (прозрачный фон)</label>
                    <div className="url-copy-row">
                      <input id="obs-viewers-url" className="input" readOnly value={viewersUrl} />
                      <button
                        type="button"
                        className="btn btn-primary"
                        onClick={() => void copyUrl(viewersUrl, "viewers")}
                      >
                        {copiedViewers ? "Скопировано" : "Копировать"}
                      </button>
                    </div>
                  </div>
                  <div className="form-grid">
                    <StudioSwitch
                      id="ov-viewers-breakdown"
                      label="Разбивка по платформам"
                      checked={viewersBreakdown}
                      onChange={setViewersBreakdown}
                    />
                    <div className="field">
                      <label htmlFor="ov-viewers-align">Выравнивание виджета</label>
                      <StudioSelect<ViewerAlign>
                        id="ov-viewers-align"
                        value={viewersAlign}
                        options={[
                          { value: "left", label: "Слева" },
                          { value: "center", label: "По центру" },
                          { value: "right", label: "Справа" },
                        ]}
                        onChange={setViewersAlign}
                      />
                    </div>
                  </div>
                </div>

                <ol className="step-list">
                  <li>В OBS Studio нажмите "+" в списке источников и выберите "Браузер".</li>
                  <li>Вставьте скопированную ссылку в поле URL и задайте размеры: для чата удобно 420 x 650, для счётчика зрителей 320 x 80.</li>
                  <li>Оверлей автоматически прижимает новые сообщения вниз и скрывает верхние строки, если они не помещаются целиком.</li>
                  <li>Все настройки ниже применяются сразу, перезагружать источник в OBS не нужно.</li>
                </ol>

                <div style={{ borderTop: "1px solid var(--border)", paddingTop: 14 }}>
                  <div className="inspector-heading" style={{ marginBottom: 10 }}>
                    <h3>Готовые пресеты</h3>
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={() => void applyPreset("broadcast-lower-third")}
                    >
                      Сбросить стиль
                    </button>
                  </div>
                  <div className="preset-row" role="group" aria-label="Пресеты оформления">
                    {(
                      [
                        ["broadcast-lower-third", "Broadcast Lower-Third"],
                        ["compact-rail", "Compact Rail"],
                        ["clean-paper", "Clean Paper"],
                      ] as Array<[OverlayTheme, string]>
                    ).map(([id, label]) => (
                      <button
                        key={id}
                        type="button"
                        className={`btn btn-sm${draft.theme === id ? " btn-primary" : ""}`}
                        onClick={() => void applyPreset(id)}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>
              </section>
            )}

            {tab === "colors" && (
              <section className="panel-section section-stack" style={{ gap: 16 }}>
                <h2>Цвета и прозрачность</h2>
                <div className="form-grid">
                  <StudioColorField
                    id="ov-msg-bg"
                    label="Фон сообщений"
                    value={draft.message_bg_color}
                    onChange={(message_bg_color) => void applyPatch({ message_bg_color })}
                  />
                  <StudioRange
                    id="ov-msg-op"
                    label="Непрозрачность сообщений"
                    value={draft.message_bg_opacity}
                    min={0}
                    max={100}
                    unit="%"
                    onChange={(message_bg_opacity) => void applyPatch({ message_bg_opacity })}
                  />
                  <StudioColorField
                    id="ov-chat-bg"
                    label="Фон всего чата"
                    value={draft.chat_bg_color}
                    onChange={(chat_bg_color) => void applyPatch({ chat_bg_color })}
                  />
                  <StudioRange
                    id="ov-chat-op"
                    label="Непрозрачность фона чата"
                    value={draft.chat_bg_opacity}
                    min={0}
                    max={100}
                    unit="%"
                    onChange={(chat_bg_opacity) => void applyPatch({ chat_bg_opacity })}
                  />
                  <StudioColorField
                    id="ov-text-color"
                    label="Цвет текста"
                    value={draft.text_color}
                    onChange={(text_color) => void applyPatch({ text_color })}
                  />
                  <StudioColorField
                    id="ov-border-color"
                    label="Цвет рамки"
                    value={draft.border_color}
                    onChange={(border_color) => void applyPatch({ border_color })}
                  />
                </div>
                <StudioSwitch
                  id="ov-show-border"
                  label="Рамка вокруг сообщений"
                  checked={draft.show_message_border}
                  onChange={(show_message_border) => void applyPatch({ show_message_border })}
                />
              </section>
            )}

            {tab === "layout" && (
              <section className="panel-section section-stack" style={{ gap: 16 }}>
                <h2>Шрифт, отступы и элементы</h2>
                <div className="form-grid">
                  <div className="field">
                    <label htmlFor="ov-layout">Раскладка строк</label>
                    <StudioSelect<ChatLayoutMode>
                      id="ov-layout"
                      value={draft.layout_mode}
                      options={[
                        { value: "inline", label: "В одну строку" },
                        { value: "stacked", label: "Автор сверху, текст ниже" },
                      ]}
                      onChange={(layout_mode) => void applyPatch({ layout_mode })}
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="ov-anim">Анимация появления</label>
                    <StudioSelect<ChatAnimation>
                      id="ov-anim"
                      value={draft.message_animation ?? "slide-up"}
                      options={[
                        { value: "slide-up", label: "Выезд снизу" },
                        { value: "slide-left", label: "Выезд слева" },
                        { value: "fade", label: "Плавное появление" },
                        { value: "pop", label: "Мягкий масштаб" },
                        { value: "none", label: "Без анимации" },
                      ]}
                      onChange={(message_animation) => void applyPatch({ message_animation })}
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="ov-fade">Затухание (сек, 0 = постоянно)</label>
                    <input
                      id="ov-fade"
                      type="number"
                      className="input mono"
                      min={0}
                      max={300}
                      value={draft.fade_after_secs}
                      onChange={(e) => void applyPatch({ fade_after_secs: Number(e.target.value) || 0 })}
                    />
                  </div>
                  <StudioRange
                    id="ov-font"
                    label="Размер шрифта"
                    value={draft.font_size_px}
                    min={11}
                    max={28}
                    unit=" px"
                    onChange={(font_size_px) => void applyPatch({ font_size_px })}
                  />
                  <StudioRange
                    id="ov-radius"
                    label="Скругление углов"
                    value={draft.message_radius_px}
                    min={0}
                    max={20}
                    unit=" px"
                    onChange={(message_radius_px) => void applyPatch({ message_radius_px })}
                  />
                  <StudioRange
                    id="ov-gap"
                    label="Отступ между сообщениями"
                    value={draft.message_gap_px}
                    min={2}
                    max={20}
                    unit=" px"
                    onChange={(message_gap_px) => void applyPatch({ message_gap_px })}
                  />
                  <StudioRange
                    id="ov-pad"
                    label="Внутренний отступ карточки"
                    value={draft.message_padding_px}
                    min={4}
                    max={18}
                    unit=" px"
                    onChange={(message_padding_px) => void applyPatch({ message_padding_px })}
                  />
                  <StudioRange
                    id="ov-max"
                    label="Максимум строк в OBS"
                    value={draft.max_messages}
                    min={4}
                    max={30}
                    onChange={(max_messages) => void applyPatch({ max_messages })}
                  />
                </div>

                <div className="section-stack" style={{ gap: 4 }}>
                  <StudioSwitch
                    id="ov-apply-desktop"
                    label="Применять стиль к ленте в консоли"
                    description="Синхронизирует цвета, скругления и раскладку с экраном Чат эфира."
                    checked={draft.apply_to_desktop}
                    onChange={(apply_to_desktop) => void applyPatch({ apply_to_desktop })}
                  />
                  <StudioSwitch
                    id="ov-ts"
                    label="Показывать время"
                    checked={draft.show_timestamps}
                    onChange={(show_timestamps) => void applyPatch({ show_timestamps })}
                  />
                  <StudioSwitch
                    id="ov-plat"
                    label="Показывать иконки платформ"
                    checked={draft.show_platform_badges}
                    onChange={(show_platform_badges) => void applyPatch({ show_platform_badges })}
                  />
                  <StudioSwitch
                    id="ov-roles"
                    label="Показывать графические бейджи ролей"
                    checked={draft.show_role_badges}
                    onChange={(show_role_badges) => void applyPatch({ show_role_badges })}
                  />
                  <StudioSwitch
                    id="ov-author-colors"
                    label="Цвета ников с платформ"
                    checked={draft.use_author_colors}
                    onChange={(use_author_colors) => void applyPatch({ use_author_colors })}
                  />
                </div>

                <div className="field">
                  <label htmlFor="ov-css">Свой CSS (только для OBS Browser Source)</label>
                  <textarea
                    id="ov-css"
                    className="textarea"
                    value={draft.custom_css}
                    onChange={(e) => setDraft({ ...draft, custom_css: e.target.value })}
                    placeholder=".msg { letter-spacing: 0.01em; }"
                  />
                </div>

                <div>
                  <button
                    type="button"
                    className="btn btn-primary"
                    onClick={() => void applyPatch({ custom_css: draft.custom_css }, "CSS сохранён.")}
                  >
                    Применить CSS
                  </button>
                </div>
              </section>
            )}

            {errorMessage && <p className="error-text" role="alert">{errorMessage}</p>}
            {saveMessage && <p className="success-text" role="status">{saveMessage}</p>}
          </div>

          <section className="panel-section section-stack sticky-preview" style={{ gap: 12 }}>
            <div className="inspector-heading">
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <span className={`tally-dot${overlayClients > 0 ? " live" : ""}`} aria-hidden="true" />
                <h2>Живое превью</h2>
              </div>
              <div className="preview-switcher" role="tablist" aria-label="Выбор виджета превью">
                <button
                  type="button"
                  role="tab"
                  aria-selected={previewMode === "chat"}
                  className={`preview-switch-btn${previewMode === "chat" ? " active" : ""}`}
                  onClick={() => setPreviewMode("chat")}
                >
                  Чат
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={previewMode === "viewers"}
                  className={`preview-switch-btn${previewMode === "viewers" ? " active" : ""}`}
                  onClick={() => setPreviewMode("viewers")}
                >
                  Зрители
                </button>
              </div>
            </div>
            <div className="preview-frame-wrap">
              <iframe
                key={previewMode === "chat" ? chatUrl : viewersUrl}
                src={previewMode === "chat" ? chatUrl : viewersUrl}
                title={
                  previewMode === "chat"
                    ? "Живое превью OBS оверлея чата"
                    : "Живое превью счётчика зрителей"
                }
                width={640}
                height={400}
              />
            </div>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, flexWrap: "wrap" }}>
              <p className="hint-text">
                {previewMode === "chat"
                  ? "Тот же источник, что получает OBS. Действия модераторов скрыты."
                  : "Обновляется в реальном времени по WebSocket вместе с общим онлайном."}
              </p>
              <a
                className="hint-text"
                href={previewMode === "chat" ? chatUrl : viewersUrl}
                target="_blank"
                rel="noreferrer"
              >
                Открыть в браузере
              </a>
            </div>
          </section>
        </div>
      </div>
    </>
  );
}
