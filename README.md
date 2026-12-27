<div align="center">

<img src="docs/banner.svg" alt="TallyChat: мультичат и OBS-оверлеи для стримов на Rust" width="100%" />

<p>
  <a href="https://github.com/thedreamty/tallychat/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/thedreamty/tallychat/ci.yml?branch=main&style=flat-square&label=CI" alt="CI" />
  </a>
  <a href="https://github.com/thedreamty/tallychat/releases">
    <img src="https://img.shields.io/github/v/release/thedreamty/tallychat?style=flat-square&label=release" alt="Latest Release" />
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/license-MIT-E0912B?style=flat-square" alt="License MIT" />
  </a>
  <img src="https://img.shields.io/badge/Rust-1.88%2B-C85A32?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.88+" />
  <img src="https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/OBS-Browser%20Source-302E31?style=flat-square&logo=obsstudio&logoColor=white" alt="OBS Browser Source" />
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows x64" />
</p>

**Лёгкая, быстрая и строгая альтернатива RutonyChat на Rust.**<br />
Единая лента чата для стримеров, прозрачные оверлеи для OBS Studio, счётчик зрителей, эмоуты 7TV/BTTV/FFZ и локальная история в SQLite. Без всплывающих алертов донатов и лишнего шума.

<p>
  <a href="https://github.com/thedreamty/tallychat/releases"><strong>Скачать установщик (Windows)</strong></a>
  ·
  <a href="#скриншоты">Скриншоты</a>
  ·
  <a href="#поддерживаемые-платформы">Платформы</a>
  ·
  <a href="#подключение-в-obs-studio">OBS Studio</a>
  ·
  <a href="#сборка-из-исходников">Сборка</a>
</p>

</div>

---

## Возможности

- **Мультичат в одном окне**: объединяет сообщения Twitch, YouTube Live, Kick, VK Video Live и текстовые строки DonationAlerts с официальными SVG-иконками платформ и графическими бейджами ролей.
- **Фокус только на чате**: нет окон и алертов донатов; при необходимости строки донатов полностью отключаются одним переключателем.
- **Отправка сообщений и модерация Twitch**: встроенное поле ввода (Helix API и IRCv3 fallback) и кнопки **Удалить**, **Таймаут 10 мин**, **Бан** с двухшаговым подтверждением.
- **Разделение приватности**: события канала (рейды, подписки, bits) уходят в OBS, а действия модераторов (`CLEARMSG`, `CLEARCHAT`, `ROOMSTATE`, EventSub `channel.ban`) помечаются `ТОЛЬКО ВАМ` и никогда не попадают в оверлей.
- **Счётчик зрителей и виджет**: живой общий онлайн и разбивка по каналам в шапке окна, плюс отдельный прозрачный виджет `/overlay/viewers` для OBS.
- **Эмоуты 7TV, BTTV, FFZ и Twitch**: одновременная подгрузка глобальных и канальных эмоутов с нативными спанами.
- **Живое оформление и анимации**: настройка цветов, прозрачности, рамок, шрифтов, раскладки (`inline` / `stacked`), пресеты (`Broadcast Lower-Third`, `Compact Rail`, `Clean Paper`) и GPU-анимации появления новых сообщений (`slide-up`, `slide-left`, `fade`, `pop`, `none`).
- **Автоподгонка в OBS**: оверлей прижимает свежие сообщения к низу и скрывает верхние строки, которые не помещаются целиком, поэтому карточки не обрезаются при любом размере Browser Source.
- **Компактный режим и кастомный titlebar**: безрамочное окно Tauri v2, переключение «только чат», режим «Поверх всех окон», 3 масштаба интерфейса (`100%` / `110%` / `120%`), тёмная и светлая темы, кнопка быстрого перехода в этот репозиторий.
- **История в SQLite (WAL)**: автоматическое сохранение переписки в `history.db`, экспорт в `.TXT` / `.JSON` и очистка с подтверждением.
- **Строго локальная работа**: HTTP/WebSocket-сервер привязан исключительно к `127.0.0.1`, токены не выводятся в debug-логи (`[REDACTED]`).

## Скриншоты

### Чат эфира, закрепление в OBS и модерация
<p align="center">
  <img src="docs/screenshots/live-chat.png" alt="TallyChat: главный экран чата эфира с закреплённым сообщением и модерацией" width="100%" />
</p>

### Настройка OBS-оверлеев и живое превью
<p align="center">
  <img src="docs/screenshots/obs-overlay.png" alt="TallyChat: настройка ссылок Browser Source для OBS и предпросмотр" width="100%" />
</p>

### Подключение платформ
<p align="center">
  <img src="docs/screenshots/channels.png" alt="TallyChat: выбор платформы и форма подключения канала" width="100%" />
</p>

## Поддерживаемые платформы

| Платформа | Чтение чата | Онлайн зрителей | Эмоуты и бейджи | Дополнительно |
| :--- | :--- | :--- | :--- | :--- |
| **Twitch** | IRCv3 WS (анонимно или OAuth) | Helix API / публичный GQL | Нативные + 7TV, BTTV, FFZ | EventSub WS, отправка сообщений, удаление / таймаут / бан |
| **YouTube Live** | Innertube (без ключа) или Data API v3 | HTML + `updated_metadata` / Data v3 | Графические бейджи ролей | Работает по ссылке, `@канал/live` или Video ID |
| **Kick** | Публичный Pusher WS | API v2 (при подключении по slug) | Глобальные 7TV, BTTV, FFZ | Поддержка slug и числового `chatroom ID` |
| **VK Video Live** | По API / Centrifugo токену | В плане | Базовый парсинг | Без токена возвращает честную ошибку |
| **DonationAlerts** | OAuth Bearer-токен | Не применимо | Строка доната в чат | Без всплывающих алертов, скрывается фильтром |
| **Симулятор** | Встроенный офлайн | Тестовый онлайн | Графические бейджи ролей | Сообщения, рейд, донат и модерация для настройки без эфира |

## Подключение в OBS Studio

1. Откройте раздел **«OBS и вид чата»** в TallyChat и скопируйте нужную ссылку.
2. В OBS Studio добавьте источник **«Браузер»**, вставьте URL и укажите размеры прямо в **Свойствах** (не растягивайте рамку мышкой, чтобы текст оставался чётким):

| Виджет | URL по умолчанию | Рекомендуемый размер | Параметры запроса |
| :--- | :--- | :--- | :--- |
| **Чат эфира** | `http://127.0.0.1:48120/overlay/chat` | `420 x 650` | Настраивается из консоли в реальном времени |
| **Счётчик зрителей** | `http://127.0.0.1:48120/overlay/viewers` | `320 x 80` | `?breakdown=1`, `?align=left\|center\|right`, `?bg=0` |

> Все настройки вида, фильтров и анимаций применяются мгновенно по WebSocket, перезагружать источник в OBS не требуется.

## Установка

### Готовый установщик (Windows)
Скачайте последний `TallyChat_0.1.0_x64-setup.exe` на странице [Releases](https://github.com/thedreamty/tallychat/releases) и запустите установку (русский и английский языки).

### Сборка из исходников

Требования: **Rust 1.88+**, **Node.js 20+** и **WebView2** (встроен в Windows 10/11).

```powershell
# 1. Установить зависимости и собрать интерфейс
cd ui
npm ci
npm run build
cd ..

# 2. Собрать настольное приложение и локальный сервер
cargo build --bin tally-server --bin tallychat

# 3. Собрать Windows-установщик (NSIS)
npx --yes @tauri-apps/cli@2 build --bundles nsis
```

Готовый установщик появится в `target/release/bundle/nsis/`.

## Архитектура

```text
tallychat/
├── crates/
│   ├── tally-core/        # Доменная модель, фильтры, парсер, буфер и схема конфигурации
│   ├── tally-connectors/  # Twitch (IRCv3/EventSub/Helix), YouTube, Kick, VK, DA, 7TV/BTTV/FFZ, Simulator
│   ├── tally-engine/      # Супервизор AppEngine, атомарный config.json и история SQLite WAL
│   └── tally-overlay/     # Axum HTTP/WS-сервер на 127.0.0.1 + /overlay/chat и /overlay/viewers
├── src-tauri/             # Оболочка Tauri v2 (безрамочное окно, команды IPC, NSIS)
├── ui/                    # Интерфейс React 19 + TypeScript + Vite
├── docs/                  # Векторный баннер и скриншоты для README
└── .github/workflows/     # GitHub Actions CI (UI build, Clippy, tests)
```

Принципы качества в рабочем пространстве: `unsafe_code = "forbid"`, а в библиотечных крейтах запрещены `unwrap()`, `expect()` и `panic!()` вне тестов.

## Проверки качества

```powershell
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd ui; npm run build
```

## Лицензия

Проект распространяется под лицензией [MIT](LICENSE).

<p align="center">
  <sub>Сделано <a href="https://github.com/thedreamty">thedreamty</a> · <a href="https://github.com/thedreamty/tallychat/issues">Сообщить о проблеме</a></sub>
</p>
