# cheky

A Skitch-style screenshot capture and annotation tool for macOS. Built with Rust + Tauri v2 + Svelte + Konva.js.

> Spec: implements the "working foundation + core flow" phase of [`screenshot_tool_spec.md`](../../../Downloads/screenshot_tool_spec.md).

## Implemented Features (MVP Core)

- **Tray resident**: Capture from the menu bar icon. The app starts with its window hidden.
- **Global shortcuts**: `⌘⇧5` region selection / `⌘⇧6` full screen / `⌘⇧7` window selection (also shown in the tray menu).
- **Capture**: Region selection (drag on a frozen screen with dimensions display) / full screen / window selection (frame highlight).
- **Annotation editor (Konva.js, non-destructive)**: Arrow, text, rectangle, rounded rectangle, ellipse, line; select/move/resize/delete; undo/redo.
- **Output**: Save as PNG (save dialog) / copy image to clipboard / drag-out to other apps.

## Requirements

- macOS (Apple silicon native)
- Rust / Cargo, Node.js, pnpm (the Tauri CLI is bundled as a devDependency)

## Development & Running

```bash
pnpm install
pnpm tauri dev      # start in development
pnpm tauri build    # release build (.app / .dmg)
```

## Tests

```bash
pnpm test                                       # frontend unit tests (Vitest)
cd src-tauri && cargo test -p cheky-core        # Rust unit tests (platform-independent core)
```

`cheky-core` has no Tauri / xcap / macOS dependency, so its tests run on any OS (CI runs them on Linux).

Once started, the cheky icon appears in the menu bar (the window stays hidden until you capture).

## macOS Permissions (Important)

The first capture requires **Screen Recording** permission.
Grant `cheky` (during development, the terminal/built executable) under **System Settings → Privacy & Security → Screen Recording**. A restart of the app may be required after granting permission.

## About Shortcut Conflicts

cheky avoids `⌘⇧3` / `⌘⇧4` (macOS's own full-screen / region screenshots). `⌘⇧5` is also the macOS screenshot toolbar and `⌘⇧6` the Touch Bar screenshot; if a key is taken by the OS or another app, registration fails without stopping the app and you can still **capture from the menu bar tray menu**. The bindings are defined in one place: `BINDINGS` in `src-tauri/crates/cheky-core/src/shortcuts.rs` (display labels in `src/lib/shortcuts.ts`).

## Editor Controls

| Action | Key |
|--------|-----|
| Selection tool | `V` / `Esc` |
| Arrow / Text / Rectangle / Line / Ellipse | `A` / `T` / `R` / `L` / `E` |
| Undo / Redo | `⌘Z` / `⌘⇧Z` |
| Copy / Save | `⌘C` / `⌘S` |
| Delete selected annotation | `Delete` / `Backspace` |
| Edit text | Double-click the text |

## Architecture

- **Rust (`src-tauri/`)**: Screen capture (`xcap`), global shortcuts, tray, saving, clipboard, transparent overlay window creation.
  - `src/lib.rs` — Tauri builder (plugins, commands, setup)
  - `src/flow.rs` — capture flow (trigger → capture → overlay → editor), one capture at a time
  - `src/commands.rs` — `#[tauri::command]`s (save / copy / drag-out / overlay confirm)
  - `src/capture.rs` — xcap capture; `src/tray.rs` — tray & app menu; `src/shortcuts.rs` — global shortcuts
  - `crates/cheky-core/` — platform-independent logic with unit tests (geometry, imaging, capture session, shortcut table, IPC payloads)
- **Frontend (`src/`)**: Annotation editor and selection overlay built with Svelte + Konva.js.
  - `src/lib/editor.ts` — the Konva-based non-destructive editor core
  - `src/lib/components/Editor.svelte` — editor UI
  - `src/lib/components/Overlay.svelte` — region/window selection UI
  - `src/lib/{selection,keymap,history,exclusive}.ts` — framework-free logic with Vitest tests (`*.test.ts`)
  - The `main` window (editor) and the `overlay` window load the same page and switch their display based on `window.label`.

## Current Limitations & Roadmap

- The region/window selection overlay supports the **primary monitor only** (multi-display selection is planned). Full-screen capture is also limited to the primary monitor.
- Not yet implemented (the spec's "future"/later phases): pen, highlight, blur/mosaic, crop, delayed capture, image/PDF import, PDF export, scrolling capture, recording, OCR, stamps, sequential step numbers, shortcut settings UI.
