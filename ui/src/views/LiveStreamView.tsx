import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import type {
  ChatEvent,
  ChatMessage,
  ConnectorConfig,
  ConnectorStatus,
  FilterConfig,
  ModerationCommandKind,
  OverlayConfig,
  Platform,
} from "../api/types";
import { PLATFORM_LABELS } from "../api/types";
import { BadgeIcon } from "../components/BadgeIcon";
import {
  IconBan,
  IconClose,
  IconHide,
  IconMute,
  IconPin,
  IconSend,
  IconTimeout,
  IconTrash,
} from "../components/Icons";
import { PlatformIcon } from "../components/PlatformIcon";
import { StudioSelect } from "../components/StudioControls";

interface LiveStreamViewProps {
  events: ChatEvent[];
  channels: ConnectorConfig[];
  statuses: ConnectorStatus[];
  pinnedMessage: ChatMessage | null;
  overlay: OverlayConfig;
  filters: FilterConfig;
  overlayClients: number;
  compactMode: boolean;
  loading: boolean;
  onPinMessage: (id: string) => Promise<void>;
  onUnpinMessage: () => Promise<void>;
  onHideMessage: (id: string) => Promise<void>;
  onMuteAuthor: (username: string) => Promise<void>;
  onClearHistory: () => Promise<void>;
  onSendChatMessage: (channelId: string, text: string) => Promise<void>;
  onModerateChat: (payload: {
    platform: Platform;
    channel: string;
    action: ModerationCommandKind;
    message_id?: string | null;
    username?: string | null;
    duration_secs?: number | null;
    reason?: string | null;
    is_test: boolean;
  }) => Promise<void>;
  onSendTestMessage: (platform: Platform, author: string, text: string) => Promise<void>;
  onStartSimulator: () => Promise<void>;
  onOpenChannels: () => void;
  onRetryChannel: (id: string) => Promise<void>;
}

const FILTER_PLATFORMS: Array<{ id: Platform; label: string }> = [
  { id: "twitch", label: "Twitch" },
  { id: "you_tube", label: "YouTube" },
  { id: "kick", label: "Kick" },
  { id: "vk_video", label: "VK" },
  { id: "donation_alerts", label: "Донаты" },
];

function hexToRgba(hex: string, opacityPct: number, fallback: string): string {
  const valid = /^#[0-9a-fA-F]{6}$/.test(hex) ? hex : fallback;
  const r = Number.parseInt(valid.slice(1, 3), 16);
  const g = Number.parseInt(valid.slice(3, 5), 16);
  const b = Number.parseInt(valid.slice(5, 7), 16);
  const alpha = Math.max(0, Math.min(100, opacityPct)) / 100;
  return `rgba(${r}, ${g}, ${b}, ${alpha.toFixed(2)})`;
}

function formatTime(iso: string): string {
  try {
    return new Date(iso).toLocaleTimeString("ru-RU", {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  } catch {
    return "";
  }
}

export function LiveStreamView({
  events,
  channels,
  statuses,
  pinnedMessage,
  overlay,
  filters,
  overlayClients,
  compactMode,
  loading,
  onPinMessage,
  onUnpinMessage,
  onHideMessage,
  onMuteAuthor,
  onClearHistory,
  onSendChatMessage,
  onModerateChat,
  onSendTestMessage,
  onStartSimulator,
  onOpenChannels,
  onRetryChannel,
}: LiveStreamViewProps) {
  const [search, setSearch] = useState("");
  const [activePlatforms, setActivePlatforms] = useState<Platform[]>([]);
  const [inspectorOpen, setInspectorOpen] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [confirmBanId, setConfirmBanId] = useState<string | null>(null);
  const [composerChannelId, setComposerChannelId] = useState("");
  const [composerText, setComposerText] = useState("");
  const [composerBusy, setComposerBusy] = useState(false);
  const [composerError, setComposerError] = useState<string | null>(null);
  const [autoScroll, setAutoScroll] = useState(true);
  const [testAuthor, setTestAuthor] = useState("viewer_preview");
  const [testText, setTestText] = useState("Проверка вывода в консоль и OBS.");
  const [testPlatform, setTestPlatform] = useState<Platform>("twitch");
  const [testFeedback, setTestFeedback] = useState<string | null>(null);
  const [testError, setTestError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const feedRef = useRef<HTMLDivElement | null>(null);
  const initializedRef = useRef(false);
  const knownIdsRef = useRef<Set<string>>(new Set());
  const animatedIdsRef = useRef<Set<string>>(new Set());

  const writableChannels = useMemo(
    () =>
      channels.filter((ch) => {
        const status = statuses.find((s) => s.connector_id === ch.id);
        const isConnected = status?.state.state === "connected";
        if (!isConnected) return false;
        if (ch.platform === "simulator") return true;
        return ch.platform === "twitch" && Boolean(ch.token?.trim());
      }),
    [channels, statuses]
  );

  const activeComposerChannel = useMemo(() => {
    if (writableChannels.length === 0) return null;
    return (
      writableChannels.find((c) => c.id === composerChannelId) ?? writableChannels[0]
    );
  }, [writableChannels, composerChannelId]);

  const hasModeratableTwitch = useMemo(
    () =>
      channels.some(
        (ch) =>
          ch.platform === "twitch" &&
          Boolean(ch.token?.trim()) &&
          Boolean(ch.client_id?.trim())
      ),
    [channels]
  );

  useEffect(() => {
    if (!confirmBanId) return;
    const timer = window.setTimeout(() => setConfirmBanId(null), 4000);
    return () => window.clearTimeout(timer);
  }, [confirmBanId]);

  const styledDesktop = overlay.apply_to_desktop;
  const stacked = styledDesktop && overlay.layout_mode === "stacked";

  const feedStyle = useMemo<CSSProperties | undefined>(() => {
    if (!styledDesktop) return undefined;
    return {
      gap: `${overlay.message_gap_px}px`,
      backgroundColor:
        overlay.chat_bg_opacity > 0
          ? hexToRgba(overlay.chat_bg_color, overlay.chat_bg_opacity, "#111214")
          : undefined,
    };
  }, [styledDesktop, overlay.message_gap_px, overlay.chat_bg_color, overlay.chat_bg_opacity]);

  const msgRowStyle = useMemo<CSSProperties | undefined>(() => {
    if (!styledDesktop) return undefined;
    const isDefaultDark =
      overlay.message_bg_color.toUpperCase() === "#181A1E" &&
      overlay.text_color.toUpperCase() === "#F2F0EB" &&
      overlay.border_color.toUpperCase() === "#2C3038";
    if (isDefaultDark) {
      return {
        fontSize: `${overlay.font_size_px}px`,
        padding: `${overlay.message_padding_px}px ${overlay.message_padding_px + 4}px`,
        borderRadius: `${overlay.message_radius_px}px`,
        borderWidth: overlay.show_message_border ? "1px" : "0px",
        borderStyle: overlay.show_message_border ? "solid" : "none",
        borderColor: overlay.show_message_border ? "var(--border)" : "transparent",
        backgroundColor: overlay.message_bg_opacity > 0 ? "var(--bg-panel)" : "transparent",
      };
    }
    return {
      fontSize: `${overlay.font_size_px}px`,
      padding: `${overlay.message_padding_px}px ${overlay.message_padding_px + 4}px`,
      borderRadius: `${overlay.message_radius_px}px`,
      backgroundColor: hexToRgba(overlay.message_bg_color, overlay.message_bg_opacity, "#181A1E"),
      color: /^#[0-9a-fA-F]{6}$/.test(overlay.text_color) ? overlay.text_color : undefined,
      borderWidth: overlay.show_message_border ? "1px" : "0px",
      borderStyle: overlay.show_message_border ? "solid" : "none",
      borderColor:
        overlay.show_message_border && /^#[0-9a-fA-F]{6}$/.test(overlay.border_color)
          ? overlay.border_color
          : "transparent",
    };
  }, [styledDesktop, overlay]);

  const errorStatuses = useMemo(
    () => statuses.filter((s) => s.state.state === "error"),
    [statuses]
  );

  const visibleEvents = useMemo(() => {
    const query = search.trim().toLowerCase();
    return events.filter((ev) => {
      if (ev.type === "message") {
        if (ev.hidden && !filters.show_mod_actions_locally) return false;
        if (activePlatforms.length > 0 && !activePlatforms.includes(ev.platform)) return false;
        if (!query) return true;
        return (
          ev.raw_text.toLowerCase().includes(query) ||
          ev.author.display_name.toLowerCase().includes(query) ||
          ev.platform.toLowerCase().includes(query)
        );
      }
      if (ev.type === "donation") {
        if (!filters.show_donations) return false;
        if (activePlatforms.length > 0 && !activePlatforms.includes(ev.platform)) return false;
        if (!query) return true;
        return (
          ev.sender.toLowerCase().includes(query) ||
          ev.message.toLowerCase().includes(query)
        );
      }
      if (ev.type === "channel_event") {
        if (activePlatforms.length > 0 && !activePlatforms.includes(ev.platform)) return false;
        if (!query) return true;
        return (
          ev.message.toLowerCase().includes(query) ||
          ev.actor.toLowerCase().includes(query)
        );
      }
      if (ev.type === "moderation") {
        if (!filters.show_mod_actions_locally) return false;
        if (activePlatforms.length > 0 && !activePlatforms.includes(ev.platform)) return false;
        if (!query) return true;
        return ev.reason.toLowerCase().includes(query);
      }
      if (ev.type === "system_notice") {
        if (!query) return true;
        return ev.text.toLowerCase().includes(query);
      }
      return false;
    });
  }, [events, search, activePlatforms, filters.show_donations, filters.show_mod_actions_locally]);

  useEffect(() => {
    if (autoScroll && feedRef.current) {
      feedRef.current.scrollTop = feedRef.current.scrollHeight;
    }
  }, [visibleEvents.length, autoScroll]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (confirmClear) setConfirmClear(false);
        else if (inspectorOpen) setInspectorOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [inspectorOpen, confirmClear]);

  const togglePlatform = (p: Platform) => {
    animatedIdsRef.current.clear();
    setActivePlatforms((prev) =>
      prev.includes(p) ? prev.filter((item) => item !== p) : [...prev, p]
    );
  };

  if (!loading && !initializedRef.current) {
    initializedRef.current = true;
    for (const ev of events) {
      if ("id" in ev && ev.id) knownIdsRef.current.add(ev.id);
    }
  } else if (events.length === 0) {
    knownIdsRef.current.clear();
    animatedIdsRef.current.clear();
  }

  const getEnterClass = (id: string): string => {
    if (!initializedRef.current) return "";
    if (!knownIdsRef.current.has(id)) {
      knownIdsRef.current.add(id);
      animatedIdsRef.current.add(id);
    }
    return animatedIdsRef.current.has(id) ? " msg-enter" : "";
  };

  const handleScroll = () => {
    const el = feedRef.current;
    if (!el) return;
    const distance = el.scrollHeight - el.scrollTop - el.clientHeight;
    setAutoScroll(distance < 48);
  };

  const handleSendTest = async (e: React.FormEvent) => {
    e.preventDefault();
    setTestError(null);
    setTestFeedback(null);
    if (!testText.trim()) {
      setTestError("Введите текст сообщения для отправки.");
      return;
    }
    try {
      await onSendTestMessage(testPlatform, testAuthor, testText);
      setTestFeedback("Тест-сообщение добавлено в чат и OBS.");
    } catch (err) {
      setTestError(err instanceof Error ? err.message : String(err));
    }
  };

  const runModAction = async (fn: () => Promise<void>) => {
    setActionError(null);
    try {
      await fn();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleConfirmClear = async () => {
    setConfirmClear(false);
    await runModAction(onClearHistory);
  };

  const handleSendComposer = async (e: React.FormEvent) => {
    e.preventDefault();
    setComposerError(null);
    if (!activeComposerChannel) {
      setComposerError("Нет подключённого канала для отправки сообщений.");
      return;
    }
    const text = composerText.trim();
    if (!text) return;
    setComposerBusy(true);
    try {
      await onSendChatMessage(activeComposerChannel.id, text);
      setComposerText("");
    } catch (err) {
      setComposerError(err instanceof Error ? err.message : String(err));
    } finally {
      setComposerBusy(false);
    }
  };

  const handleModCommand = async (
    ev: ChatMessage,
    action: ModerationCommandKind,
    durationSecs?: number
  ) => {
    if (action === "ban" && confirmBanId !== ev.id) {
      setConfirmBanId(ev.id);
      return;
    }
    setConfirmBanId(null);
    await runModAction(() =>
      onModerateChat({
        platform: ev.platform,
        channel: ev.channel,
        action,
        message_id: action === "delete_message" ? ev.id : null,
        username: ev.author.login,
        duration_secs: durationSecs ?? null,
        reason: null,
        is_test: ev.is_test,
      })
    );
  };

  const renderSegments = (ev: ChatMessage) =>
    ev.segments.map((seg, i) => {
      if (seg.kind === "emote") {
        return (
          <img
            key={`${ev.id}-em-${i}`}
            className="msg-emote"
            src={seg.url}
            alt={seg.code}
            width={24}
            height={24}
          />
        );
      }
      if (seg.kind === "mention") {
        return (
          <span key={`${ev.id}-mn-${i}`} className="msg-mention">
            {seg.value}
          </span>
        );
      }
      if (seg.kind === "link") {
        return (
          <a key={`${ev.id}-lk-${i}`} href={seg.url} target="_blank" rel="noreferrer">
            {seg.display}
          </a>
        );
      }
      return <span key={`${ev.id}-tx-${i}`}>{seg.value}</span>;
    });

  const renderBadges = (ev: ChatMessage) => {
    if (styledDesktop && !overlay.show_role_badges) return null;
    if (!ev.author.badges || ev.author.badges.length === 0) return null;
    return ev.author.badges.map((badge) => (
      <BadgeIcon key={`${ev.id}-bdg-${badge.id}`} badge={badge} size={16} />
    ));
  };

  return (
    <>
      {!compactMode && (
        <header className="view-header">
          <div className="view-header-title">
            <h1>Чат эфира</h1>
            <span className="hint-text mono">OBS: {overlayClients}</span>
          </div>
          <div className="view-header-actions">
            {!confirmClear ? (
              <button
                type="button"
                className="btn btn-danger btn-sm"
                disabled={events.length === 0}
                onClick={() => setConfirmClear(true)}
                title="Очистить сообщения из окна, OBS и базы SQLite"
              >
                Очистить чат
              </button>
            ) : (
              <div className="confirm-inline" role="alertdialog" aria-label="Подтверждение очистки чата">
                <span className="confirm-inline-label">Очистить всё?</span>
                <button
                  type="button"
                  className="btn btn-sm btn-danger"
                  onClick={() => void handleConfirmClear()}
                >
                  Очистить
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => setConfirmClear(false)}
                >
                  Отмена
                </button>
              </div>
            )}

            <button
              type="button"
              className="btn btn-sm inspector-toggle-btn"
              onClick={() => setInspectorOpen(true)}
              aria-expanded={inspectorOpen}
            >
              Инспектор
            </button>
            <button type="button" className="btn btn-sm btn-primary" onClick={onOpenChannels}>
              Добавить канал
            </button>
          </div>
        </header>
      )}

      {!compactMode && errorStatuses.length > 0 && (
        <div className="error-banner" role="alert">
          <span>
            Ошибка подключения ({PLATFORM_LABELS[errorStatuses[0].platform]}:{" "}
            {errorStatuses[0].state.state === "error" ? errorStatuses[0].state.message : ""})
          </span>
          <button
            type="button"
            className="btn btn-sm"
            onClick={() => void runModAction(() => onRetryChannel(errorStatuses[0].connector_id))}
          >
            Повторить
          </button>
        </div>
      )}

      {actionError && (
        <div className="error-banner" role="alert">
          <span>{actionError}</span>
          <button type="button" className="btn btn-sm" onClick={() => setActionError(null)}>
            Закрыть
          </button>
        </div>
      )}

      <div className="live-layout">
        <section className="live-main" aria-label="Единая лента сообщений">
          {!compactMode && (
            <div className="filter-toolbar">
              <div className="search-box">
                <label htmlFor="chat-search" className="sr-only">
                  Поиск по сообщениям и никам
                </label>
                <input
                  id="chat-search"
                  type="search"
                  className="input"
                  placeholder="Поиск по тексту или автору..."
                  value={search}
                  onChange={(e) => {
                    animatedIdsRef.current.clear();
                    setSearch(e.target.value);
                  }}
                />
              </div>

              <div className="chip-row" role="group" aria-label="Фильтр по платформам">
                <button
                  type="button"
                  className={`chip-btn${activePlatforms.length === 0 ? " active" : ""}`}
                  aria-pressed={activePlatforms.length === 0}
                  onClick={() => {
                    animatedIdsRef.current.clear();
                    setActivePlatforms([]);
                  }}
                >
                  Все
                </button>
                {FILTER_PLATFORMS.map((p) => {
                  const active = activePlatforms.includes(p.id);
                  return (
                    <button
                      key={p.id}
                      type="button"
                      className={`chip-btn${active ? " active" : ""}`}
                      aria-pressed={active}
                      aria-label={PLATFORM_LABELS[p.id]}
                      title={PLATFORM_LABELS[p.id]}
                      onClick={() => togglePlatform(p.id)}
                    >
                      <PlatformIcon platform={p.id} size={15} />
                      <span className="chip-label">{p.label}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          <div
            className="feed-scroll"
            ref={feedRef}
            onScroll={handleScroll}
            style={feedStyle}
            data-anim={overlay.message_animation ?? "slide-up"}
          >
            {loading ? (
              <div className="empty-state" role="status">
                <h2>Загрузка чата</h2>
                <p>Восстанавливаем историю из локальной базы SQLite и проверяем подключения.</p>
              </div>
            ) : visibleEvents.length === 0 ? (
              <div className="empty-state">
                <h2>
                  {events.length === 0
                    ? "Чат пока пуст"
                    : "По этому фильтру сообщений нет"}
                </h2>
                <p>
                  {events.length === 0
                    ? channels.length === 0
                      ? "Подключите свой канал Twitch, YouTube или Kick, либо запустите тестовый чат для настройки вида."
                      : "Ожидаем новые сообщения от подключённых каналов. Можно также отправить тестовую строку из панели справа."
                    : "Сбросьте строку поиска или нажмите кнопку Все, чтобы увидеть остальные сообщения."}
                </p>
                {!compactMode && (
                  <div className="empty-actions">
                    {events.length === 0 ? (
                      <>
                        <button type="button" className="btn btn-primary" onClick={onOpenChannels}>
                          Подключить Twitch / YouTube
                        </button>
                        <button
                          type="button"
                          className="btn"
                          onClick={() => void runModAction(onStartSimulator)}
                        >
                          Запустить тестовый чат
                        </button>
                      </>
                    ) : (
                      <button
                        type="button"
                        className="btn"
                        onClick={() => {
                          setSearch("");
                          setActivePlatforms([]);
                        }}
                      >
                        Показать все сообщения
                      </button>
                    )}
                  </div>
                )}
              </div>
            ) : (
              visibleEvents.map((ev) => {
                if (ev.type === "donation") {
                  return (
                    <div key={ev.id} className={`msg-row donation${getEnterClass(ev.id)}`}>
                      <div className="msg-content">
                        {(!styledDesktop || overlay.show_timestamps) && (
                          <span className="msg-ts">{formatTime(ev.timestamp)}</span>
                        )}
                        {(!styledDesktop || overlay.show_platform_badges) && (
                          <PlatformIcon platform="donation_alerts" size={16} />
                        )}
                        <div className="msg-text-wrap">
                          <span className="msg-author">{ev.sender}</span>
                          <strong className="mono" style={{ color: "var(--accent)", marginRight: 6 }}>
                            {ev.amount.toFixed(0)} {ev.currency}
                          </strong>
                          <span>{ev.message}</span>
                        </div>
                        {ev.is_test && <span className="test-tag">TEST</span>}
                      </div>
                    </div>
                  );
                }

                if (ev.type === "channel_event") {
                  return (
                    <div key={ev.id} className={`msg-row channel-event${getEnterClass(ev.id)}`}>
                      <div className="msg-content">
                        {(!styledDesktop || overlay.show_timestamps) && (
                          <span className="msg-ts">{formatTime(ev.timestamp)}</span>
                        )}
                        {(!styledDesktop || overlay.show_platform_badges) && (
                          <PlatformIcon platform={ev.platform} size={16} />
                        )}
                        <div className="msg-text-wrap">{ev.message}</div>
                        {ev.is_test && <span className="test-tag">TEST</span>}
                      </div>
                    </div>
                  );
                }

                if (ev.type === "moderation") {
                  return (
                    <div key={ev.id} className={`msg-row mod-only${getEnterClass(ev.id)}`}>
                      <div className="msg-content">
                        <span className="msg-ts">{formatTime(ev.timestamp)}</span>
                        <PlatformIcon platform={ev.platform} size={16} />
                        <div className="msg-text-wrap">{ev.reason}</div>
                        <span className="audience-tag">ТОЛЬКО ВАМ</span>
                        {ev.is_test && <span className="test-tag">TEST</span>}
                      </div>
                    </div>
                  );
                }

                if (ev.type === "system_notice") {
                  return (
                    <div
                      key={ev.id}
                      className={`msg-row${ev.is_error ? " system-error" : ""}`}
                    >
                      <div className="msg-content">
                        <span className="msg-ts">{formatTime(ev.timestamp)}</span>
                        <span className="plat-tag">SYS</span>
                        <span className="msg-text-wrap">{ev.text}</span>
                      </div>
                    </div>
                  );
                }

                if (ev.type !== "message") return null;

                const isPinned = pinnedMessage?.id === ev.id;
                const isHighlight = Boolean(ev.highlight || isPinned);
                const rowStyle: CSSProperties | undefined = msgRowStyle
                  ? {
                      ...msgRowStyle,
                      borderLeftColor: isHighlight ? "var(--accent)" : undefined,
                      borderLeftWidth: isHighlight ? "3px" : msgRowStyle.borderWidth,
                      borderLeftStyle: isHighlight
                        ? "solid"
                        : overlay.show_message_border
                          ? "solid"
                          : "none",
                    }
                  : undefined;

                const authorColor =
                  (!styledDesktop || overlay.use_author_colors) && ev.author.color
                    ? { color: ev.author.color }
                    : undefined;

                return (
                  <article
                    key={ev.id}
                    className={`msg-row${isHighlight ? " highlight" : ""}${stacked ? " stacked" : ""}${ev.hidden ? " deleted-local" : ""}${getEnterClass(ev.id)}`}
                    style={rowStyle}
                  >
                    <div className="msg-content">
                      {stacked ? (
                        <>
                          <div className="msg-head">
                            {overlay.show_timestamps && (
                              <span className="msg-ts">{formatTime(ev.timestamp)}</span>
                            )}
                            {overlay.show_platform_badges && (
                              <PlatformIcon platform={ev.platform} size={16} />
                            )}
                            {renderBadges(ev)}
                            <span className="msg-author" style={authorColor}>
                              {ev.author.display_name}
                            </span>
                            {isPinned && <span className="pin-live-badge">В OBS</span>}
                            {ev.hidden && <span className="audience-tag">удалено</span>}
                            {ev.is_test && <span className="test-tag">TEST</span>}
                          </div>
                          <div className="msg-text-wrap">{renderSegments(ev)}</div>
                        </>
                      ) : (
                        <>
                          {(!styledDesktop || overlay.show_timestamps) && (
                            <span className="msg-ts">{formatTime(ev.timestamp)}</span>
                          )}
                          {(!styledDesktop || overlay.show_platform_badges) && (
                            <PlatformIcon platform={ev.platform} size={16} />
                          )}
                          <div className="msg-text-wrap">
                            {renderBadges(ev)}
                            <span className="msg-author" style={{ ...authorColor, marginLeft: 4 }}>
                              {ev.author.display_name}:
                            </span>
                            {renderSegments(ev)}
                          </div>
                          {isPinned && <span className="pin-live-badge">В OBS</span>}
                          {ev.hidden && <span className="audience-tag">удалено</span>}
                          {ev.is_test && <span className="test-tag">TEST</span>}
                        </>
                      )}
                    </div>

                    {!compactMode && !ev.hidden && (
                      <div className="msg-actions" role="group" aria-label={`Действия для ${ev.author.display_name}`}>
                        <button
                          type="button"
                          className={`icon-btn${isPinned ? " active" : ""}`}
                          onClick={() =>
                            void runModAction(() =>
                              isPinned ? onUnpinMessage() : onPinMessage(ev.id)
                            )
                          }
                          aria-label={isPinned ? "Снять закрепление из OBS" : "Закрепить сообщение в OBS"}
                          title={isPinned ? "Снять закрепление" : "Закрепить в OBS"}
                        >
                          <IconPin size={16} />
                        </button>
                        <button
                          type="button"
                          className="icon-btn"
                          onClick={() => void runModAction(() => onHideMessage(ev.id))}
                          aria-label="Скрыть сообщение"
                          title="Скрыть локально"
                        >
                          <IconHide size={16} />
                        </button>
                        <button
                          type="button"
                          className="icon-btn"
                          onClick={() => void runModAction(() => onMuteAuthor(ev.author.login))}
                          aria-label={`Скрыть автора ${ev.author.display_name}`}
                          title={`Заглушить ${ev.author.display_name}`}
                        >
                          <IconMute size={16} />
                        </button>

                        {(ev.is_test || (ev.platform === "twitch" && hasModeratableTwitch)) && (
                          <>
                            <span className="msg-actions-sep" aria-hidden="true" />
                            <button
                              type="button"
                              className="icon-btn danger"
                              onClick={() => void handleModCommand(ev, "delete_message")}
                              aria-label="Удалить сообщение в чате"
                              title={ev.is_test ? "Удалить сообщение (тест)" : "Удалить сообщение в Twitch"}
                            >
                              <IconTrash size={15} />
                            </button>
                            <button
                              type="button"
                              className="icon-btn danger"
                              onClick={() => void handleModCommand(ev, "timeout", 600)}
                              aria-label={`Таймаут 10 минут для ${ev.author.display_name}`}
                              title={ev.is_test ? "Таймаут 10 мин (тест)" : "Таймаут 10 мин в Twitch"}
                            >
                              <IconTimeout size={15} />
                            </button>
                            {confirmBanId === ev.id ? (
                              <button
                                type="button"
                                className="btn-ban-confirm"
                                onClick={() => void handleModCommand(ev, "ban")}
                                aria-label={`Подтвердить бан ${ev.author.display_name}`}
                              >
                                Бан?
                              </button>
                            ) : (
                              <button
                                type="button"
                                className="icon-btn danger"
                                onClick={() => void handleModCommand(ev, "ban")}
                                aria-label={`Забанить ${ev.author.display_name}`}
                                title={ev.is_test ? "Бан (тест)" : "Бан в Twitch"}
                              >
                                <IconBan size={15} />
                              </button>
                            )}
                          </>
                        )}
                      </div>
                    )}
                  </article>
                );
              })
            )}
          </div>

          {!autoScroll && (
            <div className="resume-banner">
              <button
                type="button"
                className="btn btn-sm btn-primary"
                onClick={() => {
                  setAutoScroll(true);
                  if (feedRef.current) {
                    feedRef.current.scrollTop = feedRef.current.scrollHeight;
                  }
                }}
              >
                К новым сообщениям
              </button>
            </div>
          )}

          {activeComposerChannel ? (
            <form
              className="chat-composer"
              onSubmit={(e) => void handleSendComposer(e)}
              aria-label="Отправка сообщения в чат"
            >
              <div className="composer-row">
                {writableChannels.length > 1 ? (
                  <div className="composer-select">
                    <StudioSelect<string>
                      id="composer-channel"
                      value={activeComposerChannel.id}
                      options={writableChannels.map((ch) => ({
                        value: ch.id,
                        label: ch.label || ch.channel,
                      }))}
                      onChange={setComposerChannelId}
                    />
                  </div>
                ) : (
                  <span
                    className="composer-target"
                    title={activeComposerChannel.label || activeComposerChannel.channel}
                  >
                    <PlatformIcon platform={activeComposerChannel.platform} size={15} />
                    <span className="composer-target-name">
                      {activeComposerChannel.label || activeComposerChannel.channel}
                    </span>
                  </span>
                )}

                <input
                  type="text"
                  className="input composer-input"
                  value={composerText}
                  maxLength={500}
                  onChange={(e) => setComposerText(e.target.value)}
                  placeholder="Написать в чат..."
                  aria-label="Текст сообщения"
                />

                <button
                  type="submit"
                  className="btn btn-primary composer-send-btn"
                  disabled={composerBusy || !composerText.trim()}
                  title="Отправить сообщение"
                >
                  <IconSend size={15} />
                  <span className="composer-send-label">Отправить</span>
                </button>
              </div>
              {composerError && <p className="error-text">{composerError}</p>}
            </form>
          ) : (
            !compactMode && (
              <div className="chat-composer composer-disabled">
                <div className="composer-row">
                  <input
                    type="text"
                    className="input composer-input"
                    disabled
                    placeholder="Для отправки сообщений добавьте OAuth-токен Twitch в разделе Каналы"
                    aria-label="Отправка недоступна"
                  />
                  <button type="button" className="btn btn-sm" onClick={onOpenChannels}>
                    Каналы
                  </button>
                </div>
              </div>
            )
          )}
        </section>

        {!compactMode && (
          <>
            <div
              className={`drawer-scrim${inspectorOpen ? " open" : ""}`}
              onClick={() => setInspectorOpen(false)}
              aria-hidden="true"
            />

            <aside
              className={`inspector-panel${inspectorOpen ? " open" : ""}`}
              aria-label="Инспектор эфира"
            >
              <div className="inspector-block">
                <div className="inspector-heading">
                  <h2>Закреплено в OBS</h2>
                  <button
                    type="button"
                    className="icon-btn inspector-close-btn"
                    onClick={() => setInspectorOpen(false)}
                    aria-label="Закрыть инспектор"
                  >
                    <IconClose />
                  </button>
                </div>
                {pinnedMessage ? (
                  <div className="pinned-card">
                    <div style={{ display: "flex", alignItems: "center", gap: 6, fontWeight: 600, marginBottom: 6 }}>
                      <PlatformIcon platform={pinnedMessage.platform} size={15} />
                      <span>{pinnedMessage.author.display_name}</span>
                    </div>
                    <p>{pinnedMessage.raw_text}</p>
                    <button
                      type="button"
                      className="btn btn-sm"
                      style={{ marginTop: 10 }}
                      onClick={() => void runModAction(onUnpinMessage)}
                    >
                      Снять закрепление
                    </button>
                  </div>
                ) : (
                  <p className="hint-text">
                    Нажмите значок булавки справа от сообщения, чтобы вывести его поверх чата в OBS.
                  </p>
                )}
              </div>

              <div className="inspector-block">
                <h2>Отправить тест в чат</h2>
                <form onSubmit={(e) => void handleSendTest(e)} className="section-stack" style={{ gap: 12 }}>
                  <div className="field">
                    <label htmlFor="test-platform">Платформа</label>
                    <StudioSelect<Platform>
                      id="test-platform"
                      value={testPlatform}
                      options={[
                        { value: "twitch", label: "Twitch" },
                        { value: "you_tube", label: "YouTube" },
                        { value: "kick", label: "Kick" },
                        { value: "vk_video", label: "VK Video Live" },
                      ]}
                      onChange={setTestPlatform}
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="test-author">Имя отправителя</label>
                    <input
                      id="test-author"
                      type="text"
                      className="input"
                      value={testAuthor}
                      onChange={(e) => setTestAuthor(e.target.value)}
                      placeholder="viewer_preview"
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="test-message">Текст</label>
                    <input
                      id="test-message"
                      type="text"
                      className="input"
                      value={testText}
                      onChange={(e) => setTestText(e.target.value)}
                    />
                  </div>
                  {testError && <p className="error-text">{testError}</p>}
                  {testFeedback && <p className="success-text">{testFeedback}</p>}
                  <div>
                    <button type="submit" className="btn btn-primary btn-sm">
                      Отправить в чат и OBS
                    </button>
                  </div>
                </form>
              </div>
            </aside>
          </>
        )}
      </div>
    </>
  );
}
