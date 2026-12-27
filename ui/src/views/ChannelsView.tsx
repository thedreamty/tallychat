import { useState } from "react";
import type { ConnectorConfig, ConnectorStatus, Platform } from "../api/types";
import { PLATFORM_LABELS } from "../api/types";
import { PlatformIcon } from "../components/PlatformIcon";
import { StudioRange } from "../components/StudioControls";

interface ChannelsViewProps {
  channels: ConnectorConfig[];
  statuses: ConnectorStatus[];
  onAddChannel: (channel: ConnectorConfig) => Promise<void>;
  onRemoveChannel: (id: string) => Promise<void>;
  onConnectChannel: (id: string) => Promise<void>;
  onDisconnectChannel: (id: string) => Promise<void>;
}

const PLATFORM_TILES: Array<{ id: Platform; name: string; hint: string }> = [
  { id: "twitch", name: "Twitch", hint: "Без токена" },
  { id: "you_tube", name: "YouTube", hint: "По ссылке" },
  { id: "kick", name: "Kick", hint: "Slug или ID" },
  { id: "vk_video", name: "VK Video", hint: "По токену" },
  { id: "donation_alerts", name: "DonationAlerts", hint: "Строки в чат" },
  { id: "simulator", name: "Симулятор", hint: "Тест офлайн" },
];

function statusMeta(status?: ConnectorStatus): { label: string; cls: string; detail: string } {
  if (!status || status.state.state === "disconnected") {
    return { label: "Отключен", cls: "", detail: "" };
  }
  switch (status.state.state) {
    case "connected":
      return { label: "Подключен", cls: "live", detail: "" };
    case "connecting":
      return { label: "Подключение", cls: "connecting", detail: "" };
    case "reconnecting":
      return {
        label: "Переподключение",
        cls: "reconnecting",
        detail: `Попытка ${status.state.attempt}, пауза ${Math.round(status.state.next_retry_ms / 1000)} с`,
      };
    case "error":
      return { label: "Ошибка", cls: "error", detail: status.state.message };
  }
}

function channelHint(platform: Platform): {
  label: string;
  placeholder: string;
  tokenLabel: string;
  help: string;
} {
  switch (platform) {
    case "twitch":
      return {
        label: "Логин канала Twitch",
        placeholder: "например, twitch",
        tokenLabel: "OAuth-токен (необязательно)",
        help: "Без токена работает чтение IRCv3, онлайн зрителей и эмоуты 7TV, BTTV и FFZ. С токеном доступна отправка сообщений; вместе с Client ID включаются EventSub и модерация (удаление, таймаут, бан).",
      };
    case "kick":
      return {
        label: "Slug или chatroom ID",
        placeholder: "например, 123456 или slug",
        tokenLabel: "Токен (не требуется)",
        help: "Если Kick блокирует поиск по slug, укажите числовой chatroom ID напрямую.",
      };
    case "you_tube":
      return {
        label: "URL, @канал/live или Video ID",
        placeholder: "https://youtube.com/watch?v=... или @channel/live",
        tokenLabel: "API-ключ Data v3 (необязательно)",
        help: "Без API-ключа чат читается через встроенный YouTube Live Innertube. При наличии ключа используется официальный Data API v3.",
      };
    case "vk_video":
      return {
        label: "Slug канала VK Video Live",
        placeholder: "например, mychannel",
        tokenLabel: "API / Centrifugo токен",
        help: "Без токена разработчика подключение вернёт явную ошибку вместо имитации.",
      };
    case "donation_alerts":
      return {
        label: "Название источника",
        placeholder: "main-da",
        tokenLabel: "Bearer-токен DonationAlerts",
        help: "Добавляет только текстовые строки донатов в общий чат (без всплывающих алертов).",
      };
    case "simulator":
      return {
        label: "Название тестовой комнаты",
        placeholder: "local-preview",
        tokenLabel: "Не требуется",
        help: "Генерирует тестовые сообщения, рейд, донат-строку и модерацию для проверки оформления офлайн.",
      };
  }
}

export function ChannelsView({
  channels,
  statuses,
  onAddChannel,
  onRemoveChannel,
  onConnectChannel,
  onDisconnectChannel,
}: ChannelsViewProps) {
  const [platform, setPlatform] = useState<Platform>("twitch");
  const [channelName, setChannelName] = useState("");
  const [label, setLabel] = useState("");
  const [token, setToken] = useState("");
  const [clientId, setClientId] = useState("");
  const [intervalMs, setIntervalMs] = useState(2400);
  const [formError, setFormError] = useState<string | null>(null);
  const [formNotice, setFormNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const hint = channelHint(platform);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setFormError(null);
    setFormNotice(null);

    if (!channelName.trim() && platform !== "donation_alerts") {
      setFormError("Укажите имя канала или идентификатор комнаты.");
      return;
    }
    if (platform === "donation_alerts" && !token.trim()) {
      setFormError("Для DonationAlerts нужен OAuth Bearer-токен.");
      return;
    }

    setBusy(true);
    try {
      await onAddChannel({
        id: "",
        platform,
        label: label.trim(),
        channel: channelName.trim() || "alerts",
        token: token.trim() ? token.trim() : null,
        client_id: platform === "twitch" && clientId.trim() ? clientId.trim() : null,
        enabled: true,
        simulator_interval_ms: platform === "simulator" ? intervalMs : null,
      });
      setChannelName("");
      setLabel("");
      setToken("");
      setClientId("");
      setFormNotice("Канал добавлен и запущен.");
    } catch (err) {
      setFormError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <header className="view-header">
        <div className="view-header-title">
          <h1>Каналы</h1>
          <span className="hint-text mono">Всего: {channels.length}</span>
        </div>
      </header>

      <div className="scroll-view">
        <div className="section-stack" style={{ maxWidth: 980 }}>
          <section className="panel-section section-stack" aria-labelledby="add-channel-heading" style={{ gap: 16 }}>
            <h2 id="add-channel-heading">1. Выберите платформу</h2>

            <div className="platform-picker" role="group" aria-label="Выбор платформы">
              {PLATFORM_TILES.map((tile) => {
                const active = platform === tile.id;
                return (
                  <button
                    key={tile.id}
                    type="button"
                    className={`platform-tile${active ? " active" : ""}`}
                    aria-pressed={active}
                    onClick={() => {
                      setPlatform(tile.id);
                      setFormError(null);
                      setFormNotice(null);
                    }}
                  >
                    <div className="platform-tile-head">
                      <PlatformIcon platform={tile.id} size={18} />
                      <span>{tile.name}</span>
                    </div>
                    <span className="platform-tile-hint">{tile.hint}</span>
                  </button>
                );
              })}
            </div>

            <p className="hint-text">{hint.help}</p>

            <form onSubmit={(e) => void handleSubmit(e)} className="section-stack" style={{ gap: 14 }}>
              <h2>2. Параметры подключения ({PLATFORM_LABELS[platform]})</h2>
              <div className="form-grid">
                <div className="field">
                  <label htmlFor="ch-name">{hint.label}</label>
                  <input
                    id="ch-name"
                    type="text"
                    className="input"
                    value={channelName}
                    onChange={(e) => setChannelName(e.target.value)}
                    placeholder={hint.placeholder}
                  />
                </div>

                <div className="field">
                  <label htmlFor="ch-label">Подпись (необязательно)</label>
                  <input
                    id="ch-label"
                    type="text"
                    className="input"
                    value={label}
                    onChange={(e) => setLabel(e.target.value)}
                    placeholder="Основной стрим"
                  />
                </div>

                {platform !== "simulator" && platform !== "kick" && (
                  <div className="field">
                    <label htmlFor="ch-token">{hint.tokenLabel}</label>
                    <input
                      id="ch-token"
                      type="password"
                      className="input"
                      value={token}
                      onChange={(e) => setToken(e.target.value)}
                      autoComplete="off"
                    />
                  </div>
                )}

                {platform === "twitch" && (
                  <div className="field">
                    <label htmlFor="ch-client-id">Client ID EventSub (необязательно)</label>
                    <input
                      id="ch-client-id"
                      type="text"
                      className="input mono"
                      value={clientId}
                      onChange={(e) => setClientId(e.target.value)}
                      autoComplete="off"
                    />
                  </div>
                )}

                {platform === "simulator" && (
                  <StudioRange
                    id="ch-interval"
                    label="Интервал сообщений"
                    value={intervalMs}
                    min={600}
                    max={6000}
                    step={200}
                    unit=" мс"
                    onChange={setIntervalMs}
                  />
                )}
              </div>

              {formError && <p className="error-text" role="alert">{formError}</p>}
              {formNotice && <p className="success-text" role="status">{formNotice}</p>}

              <div>
                <button type="submit" className="btn btn-primary" disabled={busy}>
                  {busy ? "Подключение..." : "Добавить и подключить"}
                </button>
              </div>
            </form>
          </section>

          <section aria-labelledby="active-channels-heading">
            <h2 id="active-channels-heading" style={{ marginBottom: 12 }}>
              Подключённые источники
            </h2>
            {channels.length === 0 ? (
              <div className="panel-section">
                <p className="hint-text">
                  Список каналов пуст. Выберите платформу выше и нажмите Добавить и подключить.
                </p>
              </div>
            ) : (
              <div className="channel-list">
                {channels.map((ch) => {
                  const status = statuses.find((s) => s.connector_id === ch.id);
                  const meta = statusMeta(status);
                  const isActive =
                    status?.state.state === "connected" ||
                    status?.state.state === "connecting" ||
                    status?.state.state === "reconnecting";

                  return (
                    <div key={ch.id} className={`channel-row ${meta.cls}`}>
                      <div className="channel-info">
                        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                          <PlatformIcon platform={ch.platform} size={18} />
                          <strong>{ch.label || PLATFORM_LABELS[ch.platform]}</strong>
                          <span className="hint-text mono">{ch.channel}</span>
                        </div>
                        <div className="channel-meta">
                          <span className={`tally-dot ${meta.cls}`} aria-hidden="true" />
                          <span>{meta.label}</span>
                          {meta.detail && <span>: {meta.detail}</span>}
                        </div>
                      </div>

                      <div className="channel-controls">
                        {isActive ? (
                          <button
                            type="button"
                            className="btn btn-sm"
                            onClick={() => void onDisconnectChannel(ch.id)}
                          >
                            Отключить
                          </button>
                        ) : (
                          <button
                            type="button"
                            className="btn btn-sm btn-primary"
                            onClick={() => void onConnectChannel(ch.id)}
                          >
                            Подключить
                          </button>
                        )}
                        <button
                          type="button"
                          className="btn btn-sm btn-danger"
                          onClick={() => void onRemoveChannel(ch.id)}
                        >
                          Удалить
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        </div>
      </div>
    </>
  );
}
