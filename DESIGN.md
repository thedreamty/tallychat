# TallyChat: DESIGN.md

Design Read: Desktop streamer multichat and OBS overlay control console for live broadcasters, in a Broadcast Control Room visual language.

Dial: ENERGY 2 / RHYTHM 2 / MOTION 1

## Identity and Branding

- Product name: **TallyChat** (wordmark only in UI header).
- Logo/icon placeholder: minimal geometric horizontal tally bar mark (`[LOGO]` placeholder until user provides final brand assets per R-23).
- No fabricated metrics, no fictional testimonials, no decorative emoji, no buzzwords.
- Copy language: Russian (UI) with clean platform codes (`TW`, `YT`, `KK`, `VK`, `DA`, `SIM`). Zero em dashes anywhere in UI text or docs (R-02).

## Color Palette (R-29: 2 core neutrals + 1 accent + functional tally states)

Dark mode is the default because broadcasters keep chat consoles beside OBS and games on secondary monitors where low screen glare reduces eye fatigue (R-21). A full working light mode toggle is shipped and verified across all components (R-34).

### Dark Theme (`[data-theme="dark"]`)
- `--bg-ground`: `#111214` (base canvas)
- `--bg-panel`: `#181A1E` (navigation rail, inspector, cards)
- `--bg-inset`: `#202329` (inputs, hover surfaces, message highlight row)
- `--border`: `#2C3038` (hairline structural divider)
- `--text-primary`: `#F2F0EB` (warm off-white ink; contrast > 14:1 on ground)
- `--text-muted`: `#A4A8B1` (timestamps, hints, secondary labels; contrast > 6.5:1 on panel)
- `--accent`: `#E0912B` (amber broadcast key accent for active tally, primary buttons, focus rings)
- `--accent-ink`: `#111214` (dark text on amber button; contrast > 7.5:1)
- `--accent-soft`: `rgba(224, 145, 43, 0.14)` (subtle selected surface)
- `--tally-live`: `#2FA866` (connected status indicator)
- `--tally-error`: `#D9483B` (error, disconnected fault, destructive action)
- `--tally-error-soft`: `rgba(217, 72, 59, 0.14)` (error callout background)

### Light Theme (`[data-theme="light"]`)
- `--bg-ground`: `#F4F2ED` (warm paper canvas)
- `--bg-panel`: `#FCFBF8` (navigation rail, inspector, cards)
- `--bg-inset`: `#EAE6DD` (inputs, hover surfaces, message highlight row)
- `--border`: `#D5CFC3` (hairline structural divider)
- `--text-primary`: `#18191C` (deep charcoal ink; contrast > 15:1 on ground)
- `--text-muted`: `#575B66` (timestamps, hints, secondary labels; contrast > 6:1 on panel)
- `--accent`: `#B86A0E` (deep amber accent for readable contrast on light ground)
- `--accent-ink`: `#FCFBF8` (light text on amber button; contrast > 4.5:1)
- `--accent-soft`: `rgba(184, 106, 14, 0.12)` (subtle selected surface)
- `--tally-live`: `#1D7A46` (connected status indicator)
- `--tally-error`: `#B83227` (error, destructive action)
- `--tally-error-soft`: `rgba(184, 50, 39, 0.10)` (error callout background)

## Typography (R-06)

- Primary UI and chat stream font: `IBM Plex Sans` (weights 400, 500, 600, bundled locally via `@fontsource/ibm-plex-sans`). Chosen for high legibility at compact broadcast densities and balanced Cyrillic glyphs.
- Monospace font: `IBM Plex Mono` (weights 400, 500, bundled locally via `@fontsource/ibm-plex-mono`). Used strictly for `tabular-nums` timecodes, port numbers, donation amounts, and copyable OBS URLs. Never used for large headings or terminal decoration.
- Fluid scale: `clamp()` on view headings so narrow streamer docks keep comfortable proportions.
- User-configurable interface scale (`data-scale`): `compact` (14px base, 36px controls), `comfortable` (default, 15.5px base, 40px controls), and `large` (17px base, 44px controls).
- Intuitive controls: platform filter chips display icon + label above 560px, channel setup uses a visual 6-tile platform picker, and OBS appearance splits into 3 sub-tabs beside a sticky live preview.

## Shape, Elevation, and Effects

- Radii (R-11):
  - `--radius-tag`: `2px` (platform badges and tally bars)
  - `--radius-control`: `6px` (buttons, inputs, chat rows, panels)
  - `--radius-dialog`: `10px` (modal sheets and drawers)
- Shadows (R-12): flat ground plane for core workspaces; subtle elevation shadow strictly for open drawers and modal dialogs.
- Glassmorphism (R-10): none in the desktop console; optional subtle scrim only when a mobile drawer overlays the feed.
- Glow (R-13): none. Zero ambient glows, zero neon borders.
- Background texture (R-07): solid flat matte surfaces; zero grid lines or blueprint patterns.

## Identity Motif

- **Broadcast Tally Indicator Bar**: a crisp 3px vertical bar rendered only where it communicates real state:
  - Active navigation item (amber `#E0912B` / `#B86A0E`).
  - Channel connection state (green = connected, amber = connecting/reconnecting, muted = offline, vermilion = error).
  - Pinned or highlighted broadcast message row.
- No decorative left stripes on arbitrary cards, and zero endless pulse loops (R-19).

## Layout Rhythm and Responsive States (R-03, R-05)

- **Wide Studio Console (`>= 1080px`)**: collapsible left navigation rail (212px expanded, 60px collapsed icon-only), dominant live chat workspace, right-hand inspector column (320px) for pinned message, latest donation, and quick test controls.
- **Medium Split (`720px to 1079px`)**: slim collapsible navigation rail, live chat workspace fills viewport, inspector opens as a toggleable slide-over drawer closable with `Escape`.
- **Narrow Streamer Dock (`< 720px`, tested down to `360px`)**: bottom navigation bar with reserved bottom scroll padding so the last chat message stays reachable, single-column stacked views, touch targets minimum `44px x 44px`, zero horizontal overflow (`min-width: 0` + `overflow-wrap: anywhere` on message content, `flex-shrink: 0` on timestamps and action buttons).

## Motion (R-19)

- Dial: MOTION 1 (hover, active, and brief state transitions only, `120ms to 160ms ease-out`).
- No infinite pulse animations, no floating elements, no stacked fade-up choreography.
- Full `prefers-reduced-motion: reduce` support.

## Platform Icons and Custom Browser Controls

- Platform icons replace abbreviated text codes (`TW`, `YT`, `KK`, `VK`, `DA`, `SIM`) with compact inline SVG brand marks (`Twitch #9146FF`, `YouTube #FF0000`, `Kick #53FC18`, `VK Video #0077FF`, `DonationAlerts #F57507`, and a neutral oscilloscope monitor for the local Simulator).
- Native browser chrome is replaced with matching Broadcast Control Room controls:
  - Slim arrowless scrollbars (`6px`, transparent track, subtle rounded thumb turning amber while active).
  - Studio toggle switches (`role="switch"`, tactile rectangular housing with amber active track).
  - Broadcast fader range sliders (`12px x 18px` thumb cap with grip notch and amber fill).
  - Custom `select` dropdown chevron with explicit dark/light option surfaces.
  - Bordered color swatch + monospace `#RRGGBB` input pairs.

## One-Line Decision Rationale (R-31)

- Color: Graphite neutral base avoids distracting from video previews and gameplay while amber signals broadcast attention without neon fatigue.
- Layout: Navigation rail + dominant message feed + focused inspector mirrors the real broadcaster decision loop (read chat, moderate/pin, check OBS output).
- Typography: IBM Plex Sans offers neutral clarity in both Russian and English chat streams; IBM Plex Mono keeps timestamps vertically aligned.
- Spacing: Tight message rows paired with generous inspector separation keep high-velocity chat scannable without visual crowding.
- Icons: Custom geometric SVG icons keep stroke weight uniform and avoid the generic Lucide library aesthetic.
- Cards: Flat hairline-bordered panels replace nested floating boxes so the message feed remains the single clear focal point.
