# AGENTS.md

Instructions for AI coding agents working in TallyChat.

## UI and Design Workflow

1. For any UI, copy, overlay HTML, or styling work, read `DESIGN.md` first for visual direction and tokens.
2. Apply `antislop`, `antislop-ui`, `antislop-copywriting`, `antislop-layoutmobile`, and `antislop-code` as filters.
3. Never use em dashes (`\u2014`) in UI copy, overlay text, or documentation.
4. Every interactive control must execute a real action against the Rust engine (zero placebo toasts or mock arrays).
5. Always maintain both `[data-theme="dark"]` and `[data-theme="light"]` themes with WCAG AA contrast.

## Rust Architecture Boundaries

Preserve strict unidirectional dependencies across workspace crates:

- `crates/tally-core`: pure domain models, error types, ports (`ChatConnector` trait), IRC/text parser, filter engine, ring buffer, and config schema. Zero HTTP, WebSocket, filesystem, or GUI dependencies.
- `crates/tally-connectors`: platform adapters (Twitch IRCv3 WS, Kick Pusher WS, YouTube Data API v3, VK Video Live, DonationAlerts, Simulator) and 7TV emote resolver. Depends only on `tally-core`.
- `crates/tally-engine`: application supervisor (`AppEngine`), atomic JSON config storage, task lifecycle with `CancellationToken`, event broadcast bus. Depends on `tally-core` and `tally-connectors`.
- `crates/tally-overlay`: Axum HTTP + WebSocket server bound strictly to `127.0.0.1`, serving embedded OBS Browser Source overlays (`/overlay/chat`, `/overlay/alerts`), `/ws`, and local control API (`/api/*`). Depends on `tally-core` and `tally-engine`.
- `src-tauri`: Tauri v2 desktop wrapper bridging `AppEngine` commands and events to the React frontend. Depends on `tally-core`, `tally-engine`, and `tally-overlay`.

## Code Quality Rules

- `#![forbid(unsafe_code)]` across the workspace.
- Library crates deny `clippy::unwrap_used`, `clippy::expect_used`, and `clippy::panic` outside tests.
- Never log or expose API keys or OAuth tokens (custom `Debug` redaction on `ConnectorConfig`).
- Run `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` after backend changes.
- Run `npm run build` in `ui/` after frontend changes.
