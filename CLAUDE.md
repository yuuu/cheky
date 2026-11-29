# CLAUDE.md

Guidance for working in this repository.

## Project

**cheky** — a Skitch-style screenshot capture & annotation tool for macOS (Apple silicon).
Stack: **Rust + Tauri v2** (backend) + **Svelte 5 / SvelteKit (SPA) + Konva.js** (frontend). Package manager: **pnpm** (via corepack).

The name nods to *チェキ* (instax-style instant camera); the app icon is camera-themed.

## Commands

```bash
pnpm install          # install JS deps
pnpm tauri dev        # run app (Vite dev server + cargo run)
pnpm tauri build      # release build (.app / .dmg)
pnpm check            # svelte-check (type-check FE) — keep at 0 errors
pnpm test             # Vitest unit tests (src/**/*.test.ts)
cargo build           # (in src-tauri/) compile/link the Rust binary
cargo check           # (in src-tauri/) fast type-check
cargo test -p cheky-core   # (in src-tauri/) Rust unit tests; runs on any OS
```

Regenerate the app icon (edit `icon-src.svg` first):

```bash
rsvg-convert -w 1024 -h 1024 icon-src.svg -o icon-1024.png && pnpm tauri icon icon-1024.png
```

Env notes: `pnpm` is provided by corepack (`corepack enable pnpm`). `esbuild`'s build script is allow-listed in `pnpm-workspace.yaml` (`allowBuilds`).

## Architecture

Two windows, both loading the **same** `index.html`; the page picks its UI from `getCurrentWindow().label` (see `src/routes/+page.svelte`):

- **`main`** — the annotation editor. Declared in `tauri.conf.json`, **hidden at startup** (`visible: false`). Shown when a capture completes; the image arrives via the `capture-image` event.
- **`overlay`** — a transparent, borderless, always-on-top window created in Rust on the **first** region/window capture and then **kept hidden** between captures (never re-created). It reads its state via `get_overlay_state` and re-reads it on the `overlay-refresh` event (sent when a capture starts or ends).

Responsibility split (spec §3.6): **heavy work / OS integration on Rust**, **drawing & interactive editing on the WebView**.

Capture → editor flow (`flow.rs`):
1. Trigger (tray menu / global shortcut / `start_capture` command) → `trigger()` → `CaptureSession::begin` (**ignored if a capture is already in flight**) → hides `main`, waits ~250ms, then captures on the **main thread**.
2. Fullscreen: capture → emit `capture-image` to `main` → show window → `end_capture`.
3. Region/Window: capture a frozen screenshot → store in `AppData` → `start_selecting` → show the `overlay`. The overlay confirms via `finish_region` (fraction crop) / `finish_window` (xcap window capture) or cancels via `cancel_overlay`; all paths (and every error) go through `end_capture()` (hide overlay, clear state, session → idle).

Images cross the IPC boundary as **base64 PNG data URLs** (no asset protocol).

## Key files

Rust (`src-tauri/`, a Cargo workspace):
- `crates/cheky-core/` — **pure logic, no tauri/xcap/macOS deps**, unit-tested: `geometry` (fraction crop, window filtering), `imaging` (PNG/base64/thumbnail/drag files), `session` (capture state machine), `shortcuts` (`BINDINGS` table), `ipc` (serialized payloads), `mode` (`CaptureMode`). Put new testable logic here.
- `src/lib.rs` — Tauri builder: plugins, `invoke_handler!`, setup.
- `src/flow.rs` — trigger / capture / overlay show+hide / deliver to editor / `notify` / `on_main`.
- `src/commands.rs` — all `#[tauri::command]`s.
- `src/capture.rs` — xcap capture (monitor under cursor, window list, single window).
- `src/tray.rs` — app menu + tray; `src/shortcuts.rs` — global shortcut plugin/registration; `src/state.rs` — `AppData`, poison-tolerant `lock()`.

Frontend (`src/`):
- `lib/editor.ts` — **`ChekyEditor`**, the Konva engine (tools, selection, outlines, history, export). Most editor logic lives here.
- `lib/components/Editor.svelte` — editor UI (toolbar, color/width, undo/redo, copy/save/drag-out, keyboard shortcuts).
- `lib/components/Overlay.svelte` — region drag-select (adjustable + "撮影" button) and window hit-test selection.
- `lib/stores.ts` — `tool` / `color` / `strokeWidth` / `fontSize` stores.
- `lib/ipc.ts` — IPC payload types + event names (mirror `cheky_core::ipc`); `lib/shortcuts.ts` — shortcut labels (mirror `BINDINGS`).
- `lib/selection.ts` (overlay geometry), `lib/keymap.ts` (editor keys → actions), `lib/history.ts` (undo/redo), `lib/exclusive.ts` (no concurrent save/copy/drag) — framework-free, tested by `*.test.ts`.
- `routes/+page.svelte` — label-based routing between Editor and Overlay.

Config: `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`.

## Conventions & gotchas (read before changing relevant code)

**xcap coordinate systems** — `Monitor`/`Window` `{x,y,width,height}` are **logical points** (CGDisplayBounds); `capture_image()` returns **physical pixels**. They differ by `scale_factor` on Retina. Region cropping is done with **fractions (0..1)** sent from the FE and multiplied by the physical image size, so it's resolution-independent. Window highlight rects scale by `viewport / monitor_logical`.

**Transparent overlay** requires the `macos-private-api` cargo feature on `tauri` **and** `"macOSPrivateApi": true` in `tauri.conf.json`. Both are set.

**Threading** — global-shortcut/tray callbacks and command handlers may run off the main thread. All window operations (show/hide/close/create) are wrapped in `app.run_on_main_thread(...)`. Keep this when adding window code.

**Menu-bar resident app** — on macOS the activation policy is `Accessory` (no Dock icon; lives in the tray). The `main` window's `CloseRequested` is intercepted (`prevent_close` + `hide`), so closing the editor never quits the app and the (hidden) `main` window keeps the process alive. Quit only via the tray "Quit cheky" (`app.exit(0)`); the tray "Open Editor" re-shows the hidden editor.

**Global shortcuts** are `⌘⇧5` region / `⌘⇧6` full screen / `⌘⇧7` window, defined once in `cheky_core::shortcuts::BINDINGS` (also used for the tray menu's key equivalents; FE labels in `lib/shortcuts.ts`). `⌘⇧3/4` are avoided (macOS built-ins). Registration failure is intentionally **non-fatal** (logged, app still starts; use the tray menu). Don't make it `?`-propagate.

**One capture at a time** — `AppData::session` (`cheky_core::session::CaptureSession`) rejects triggers while capturing/selecting. Every exit path must call `flow::end_capture`, or captures stay blocked.

**Blocking commands** — synchronous `#[tauri::command]`s run on the **main thread**. Anything that waits on the UI (e.g. `blocking_save_file`) must be an `async` command, or the app deadlocks (this was the Save freeze).

**Screen Recording permission (TCC)** is required for any capture. `trigger()` calls `ensure_screen_access()` which **preflights** via `core-graphics` `CGPreflightScreenCaptureAccess` before hiding windows or capturing; if access is missing it shows a dialog **every time** whose "Open System Settings" button calls `CGRequestScreenCaptureAccess` (once per run, to list cheky) and opens the Screen Recording pane (`cheky_core::permissions`); macOS's own prompt appears only once per app, so don't rely on it — it must **not** hide windows when unauthorized (otherwise everything disappears with no capture). macOS only applies a newly granted permission after the process **restarts**. For a **built** app, an unsigned/ad-hoc binary makes TCC re-prompt whenever the binary hash changes (every rebuild); sign with a stable Developer ID identity for the grant to persist across updates.

**Konva editor specifics** (`editor.ts`):
- Non-destructive: annotations are Konva nodes; history is JSON snapshots via `node.toObject()` / `Konva.Node.create()`.
- **White outlines** are drawn by cloning shapes into a background `outlineLayer` with a wider white stroke (`syncOutlines()`) — call it whenever geometry changes. Text uses its own white stroke + `fillAfterStrokeEnabled`.
- **Lines/arrows** are edited with **endpoint anchors** (draggable circles), not the Transformer. Other shapes use `Konva.Transformer`. Transformer `transform`/`transformend` are bound on the transformer directly (they don't bubble to the stage).
- After placing a shape/text the tool auto-switches back to **select** (`onToolChange` syncs the toolbar store) and the new node is selected.
- Text editing uses an overlaid `<textarea>`; **IME composition** is respected (`ev.isComposing || keyCode === 229` skips Enter/Escape) so Japanese conversion-confirm Enter doesn't end editing.
- Display uses fit-to-view stage scaling (`displayScale`); export uses `pixelRatio: 1/displayScale` for full-resolution PNG. Anchors are excluded from history (name `cheky-anchor`).

**Adding a Tauri command**: register it in `invoke_handler![...]` in `lib.rs`. Custom commands are not ACL-gated, but plugin/core IPC needs permissions in `capabilities/default.json` (currently `core:*`, `opener:default`, `drag:default`), and the window must be listed there (`main`, `overlay`).

**Drag-out** (S-03) uses `tauri-plugin-drag` (crate) + `@crabnebula/tauri-plugin-drag` (JS): `save_temp_png` writes a temp PNG, then `startDrag({ item:[path], icon:path })`.

**Code style**: comments and user-facing strings are kept in **English**. Match the surrounding code's idiom and comment density.

## Known issues / roadmap

- **Capture launch latency**: the overlay is now persisted (only the first capture loads the page), but PNG encoding of full-screen and the fixed 250ms wait still contribute. Planned: faster PNG compression, trim the wait.
- Multi-display: capture targets the **monitor under the cursor** (`capture::capture_active` via `Monitor::from_point` + `CGEvent` cursor location). Region selection within a single display works; **spanning a region across displays is not supported**.
- Not yet implemented (spec "future"/later phases): pen, highlight, blur/mosaic, crop, delayed capture, image/PDF import, PDF/TIFF export, OS share sheet, scrolling capture, recording, OCR, stamps, sequential step numbers, user-configurable shortcuts, capture-type chooser for `⌘⇧5`.

## Verifying changes

- FE: `pnpm check` must be 0 errors. Backend: `cargo build` must link.
- Tests: `pnpm test` and `cargo test -p cheky-core` must pass (CI: `.github/workflows/test.yml`).
- On a non-macOS host the full app crate can't be built natively; `cargo check --target aarch64-apple-darwin` type-checks it if a C compiler for objc build scripts is available.
- Functional check requires the GUI + Screen Recording permission, so it's interactive: run `pnpm tauri dev`, capture (tray or shortcut), annotate, then save/copy/drag-out.
