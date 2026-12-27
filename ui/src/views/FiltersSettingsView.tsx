import { useEffect, useState } from "react";
import { api } from "../api/client";
import type { ExportFormat, FilterConfig, UiScale, UiTheme } from "../api/types";
import { IconGitHub } from "../components/Icons";
import { StudioSwitch } from "../components/StudioControls";

interface FiltersSettingsViewProps {
  filters: FilterConfig;
  theme: UiTheme;
  uiScale: UiScale;
  alwaysOnTop: boolean;
  compactMode: boolean;
  persistedCount: number;
  onUpdateFilters: (next: FilterConfig) => Promise<void>;
  onUpdatePreferences: (
    theme: UiTheme,
    alwaysOnTop: boolean,
    compactMode: boolean,
    uiScale: UiScale
  ) => Promise<void>;
  onExportChat: (format: ExportFormat) => Promise<void>;
  onClearHistory: () => Promise<void>;
}

interface TagEditorProps {
  id: string;
  label: string;
  placeholder: string;
  items: string[];
  onChange: (items: string[]) => void;
}

function TagEditor({ id, label, placeholder, items, onChange }: TagEditorProps) {
  const [input, setInput] = useState("");

  const add = () => {
    const value = input.trim();
    if (!value) return;
    if (!items.some((item) => item.toLowerCase() === value.toLowerCase())) {
      onChange([...items, value]);
    }
    setInput("");
  };

  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <div className="url-copy-row">
        <input
          id={id}
          type="text"
          className="input"
          value={input}
          onChange={(e) => setInput(e.target.value)}
          placeholder={placeholder}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              add();
            }
          }}
        />
        <button type="button" className="btn btn-sm" onClick={add}>
          Добавить
        </button>
      </div>
      {items.length > 0 && (
        <div className="tag-list" style={{ marginTop: 6 }}>
          {items.map((item) => (
            <span className="tag-item" key={item}>
              {item}
              <button
                type="button"
                className="tag-remove"
                aria-label={`Удалить ${item}`}
                onClick={() => onChange(items.filter((i) => i !== item))}
              >
                ×
              </button>
            </span>
          ))}
        </div>
      )}
    </div>
  );
}

const SCALE_OPTIONS: Array<{ id: UiScale; label: string; pct: string }> = [
  { id: "compact", label: "Обычный", pct: "100%" },
  { id: "comfortable", label: "Крупный", pct: "110%" },
  { id: "large", label: "Максимум", pct: "120%" },
];

export function FiltersSettingsView({
  filters,
  theme,
  uiScale,
  alwaysOnTop,
  compactMode,
  persistedCount,
  onUpdateFilters,
  onUpdatePreferences,
  onExportChat,
  onClearHistory,
}: FiltersSettingsViewProps) {
  const [draft, setDraft] = useState<FilterConfig>(filters);
  const [feedback, setFeedback] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);

  useEffect(() => {
    setDraft(filters);
  }, [filters]);

  const saveFilters = async (next: FilterConfig) => {
    setDraft(next);
    setError(null);
    setFeedback(null);
    try {
      await onUpdateFilters(next);
      setFeedback("Настройки сохранены.");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleExport = async (format: ExportFormat) => {
    setError(null);
    setFeedback(null);
    try {
      await onExportChat(format);
      setFeedback(`Файл журнала (.${format}) подготовлен для скачивания.`);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleClear = async () => {
    setError(null);
    try {
      await onClearHistory();
      setConfirmClear(false);
      setFeedback("Чат и база истории SQLite очищены.");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <>
      <header className="view-header">
        <div className="view-header-title">
          <h1>Фильтры и настройки</h1>
        </div>
      </header>

      <div className="scroll-view">
        <div className="section-stack" style={{ maxWidth: 960 }}>
          <section className="panel-section section-stack" style={{ gap: 12 }}>
            <h2>Кто видит события</h2>
            <div className="switch-meta" style={{ gap: 10 }}>
              <div>
                <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 2 }}>
                  <span className="audience-tag public">В OBS И У ВАС</span>
                </div>
                <StudioSwitch
                  id="flt-donations"
                  label="Показывать донаты в чате"
                  description="Строки донатов видны и в окне программы, и в источнике OBS."
                  checked={draft.show_donations}
                  onChange={(show_donations) => void saveFilters({ ...draft, show_donations })}
                />
                <StudioSwitch
                  id="flt-ch-events-obs"
                  label="События канала в OBS (рейды, подписки)"
                  description="Показывает публичные события Twitch EventSub и USERNOTICE зрителям."
                  checked={draft.show_channel_events_in_overlay}
                  onChange={(show_channel_events_in_overlay) =>
                    void saveFilters({ ...draft, show_channel_events_in_overlay })
                  }
                />
              </div>

              <div style={{ borderTop: "1px solid var(--border)", paddingTop: 12 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 2 }}>
                  <span className="audience-tag">ТОЛЬКО У ВАС</span>
                </div>
                <StudioSwitch
                  id="flt-mod-local"
                  label="Действия модераторов"
                  description="Удаления, таймауты, баны и режимы комнаты никогда не выводятся в OBS."
                  checked={draft.show_mod_actions_locally}
                  onChange={(show_mod_actions_locally) =>
                    void saveFilters({ ...draft, show_mod_actions_locally })
                  }
                />
              </div>
            </div>
          </section>

          <div className="split-2">
            <section className="panel-section section-stack" style={{ gap: 14 }}>
              <h2>Размер и поведение окна</h2>
              <div className="field">
                <label>Масштаб интерфейса</label>
                <div className="scale-group" role="group" aria-label="Масштаб интерфейса">
                  {SCALE_OPTIONS.map((opt) => (
                    <button
                      key={opt.id}
                      type="button"
                      className={`scale-btn${uiScale === opt.id ? " active" : ""}`}
                      aria-pressed={uiScale === opt.id}
                      onClick={() =>
                        void onUpdatePreferences(theme, alwaysOnTop, compactMode, opt.id)
                      }
                    >
                      <span>{opt.label}</span>
                      <small>{opt.pct}</small>
                    </button>
                  ))}
                </div>
              </div>

              <StudioSwitch
                id="pref-theme"
                label="Светлая тема оформления"
                checked={theme === "light"}
                onChange={(checked) =>
                  void onUpdatePreferences(checked ? "light" : "dark", alwaysOnTop, compactMode, uiScale)
                }
              />
              <StudioSwitch
                id="pref-ontop"
                label="Поверх всех окон"
                checked={alwaysOnTop}
                onChange={(checked) => void onUpdatePreferences(theme, checked, compactMode, uiScale)}
              />
              <StudioSwitch
                id="pref-compact"
                label="Компактный режим (только чат)"
                checked={compactMode}
                onChange={(checked) => void onUpdatePreferences(theme, alwaysOnTop, checked, uiScale)}
              />
            </section>

            <section className="panel-section section-stack" style={{ gap: 14 }}>
              <h2>История чата (SQLite)</h2>
              <p className="hint-text mono">
                Сохранено в базе SQLite: {persistedCount} записей
              </p>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <button type="button" className="btn" onClick={() => void handleExport("txt")}>
                  Скачать .TXT
                </button>
                <button type="button" className="btn" onClick={() => void handleExport("json")}>
                  Скачать .JSON
                </button>
              </div>
              <div style={{ paddingTop: 10, borderTop: "1px solid var(--border)" }}>
                {!confirmClear ? (
                  <button
                    type="button"
                    className="btn btn-danger"
                    onClick={() => setConfirmClear(true)}
                  >
                    Очистить чат и базу SQLite
                  </button>
                ) : (
                  <div className="confirm-inline" role="alertdialog" aria-label="Подтверждение очистки базы">
                    <span className="confirm-inline-label">Удалить всю историю?</span>
                    <button
                      type="button"
                      className="btn btn-sm btn-danger"
                      onClick={() => void handleClear()}
                    >
                      Подтвердить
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
              </div>
            </section>
          </div>

          <section className="panel-section section-stack" style={{ gap: 14 }}>
            <h2>Фильтрация спама и подсветка</h2>
            <StudioSwitch
              id="flt-commands"
              label="Скрывать команды ботов (сообщения с !)"
              checked={draft.hide_commands}
              onChange={(hide_commands) => void saveFilters({ ...draft, hide_commands })}
            />

            <div className="field" style={{ maxWidth: 280 }}>
              <label htmlFor="flt-min-don">Минимальная сумма доната для чата</label>
              <input
                id="flt-min-don"
                type="number"
                className="input mono"
                min={0}
                value={draft.min_donation_amount}
                onChange={(e) =>
                  void saveFilters({
                    ...draft,
                    min_donation_amount: Math.max(0, Number(e.target.value) || 0),
                  })
                }
              />
            </div>

            <TagEditor
              id="flt-muted"
              label="Стоп-слова"
              placeholder="Добавить слово"
              items={draft.muted_words}
              onChange={(muted_words) => void saveFilters({ ...draft, muted_words })}
            />

            <TagEditor
              id="flt-ignored"
              label="Скрытые боты и пользователи"
              placeholder="nightbot"
              items={draft.ignored_users}
              onChange={(ignored_users) => void saveFilters({ ...draft, ignored_users })}
            />

            <TagEditor
              id="flt-highlights"
              label="Слова подсветки (янтарная полоса)"
              placeholder="вопрос"
              items={draft.highlight_keywords}
              onChange={(highlight_keywords) => void saveFilters({ ...draft, highlight_keywords })}
            />

            {error && <p className="error-text" role="alert">{error}</p>}
            {feedback && <p className="success-text" role="status">{feedback}</p>}
          </section>

          <section className="panel-section section-stack" style={{ gap: 12 }}>
            <h2>О проекте</h2>
            <p className="hint-text">
              TallyChat v0.1.0, лицензия MIT. Исходный код, обновления и отчёты об ошибках на GitHub.
            </p>
            <div>
              <button
                type="button"
                className="btn"
                onClick={() => void api.openGithubRepo()}
              >
                <IconGitHub size={16} />
                <span>GitHub: thedreamty/tallychat</span>
              </button>
            </div>
          </section>
        </div>
      </div>
    </>
  );
}
