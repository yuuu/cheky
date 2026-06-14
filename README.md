# cheky

A Skitch-style screenshot capture and annotation tool for macOS. Built with Rust + Tauri v2 + Svelte + Konva.js.

> Spec: implements the "working foundation + core flow" phase of [`screenshot_tool_spec.md`](../../../Downloads/screenshot_tool_spec.md).

## Implemented Features (MVP Core)

- **Tray resident**: Capture from the menu bar icon. The app starts with its window hidden.
- **Global shortcuts**: `⌘⇧3` full screen / `⌘⇧4` region selection / `⌘⇧5` region selection (capture-type chooser is planned).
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

Once started, the cheky icon appears in the menu bar (the window stays hidden until you capture).

## macOS Permissions (Important)

The first capture requires **Screen Recording** permission.
Grant `cheky` (during development, the terminal/built executable) under **System Settings → Privacy & Security → Screen Recording**. A restart of the app may be required after granting permission.

## About Shortcut Conflicts

The defaults `⌘⇧3` `⌘⇧4` `⌘⇧5` are the same as the macOS built-in screenshots. Because the OS reserves them, registration may fail; even then the app still launches and you can **capture from the menu bar tray menu**. Disable the built-in feature, or change to different keys (e.g. `⌥⌘4`) via the shortcut settings to be added in the future.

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
  - `src/capture.rs` — capture and PNG/Data URL conversion
  - `src/lib.rs` — commands, tray, shortcuts, window control
- **Frontend (`src/`)**: Annotation editor and selection overlay built with Svelte + Konva.js.
  - `src/lib/editor.ts` — the Konva-based non-destructive editor core
  - `src/lib/components/Editor.svelte` — editor UI
  - `src/lib/components/Overlay.svelte` — region/window selection UI
  - The `main` window (editor) and the `overlay` window load the same page and switch their display based on `window.label`.

## Current Limitations & Roadmap

- The region/window selection overlay supports the **primary monitor only** (multi-display selection is planned). Full-screen capture is also limited to the primary monitor.
- Not yet implemented (the spec's "future"/later phases): pen, highlight, blur/mosaic, crop, delayed capture, image/PDF import, PDF export, scrolling capture, recording, OCR, stamps, sequential step numbers, shortcut settings UI.
