<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { startDrag } from "@crabnebula/tauri-plugin-drag";
  import { ChekyEditor } from "$lib/editor";
  import { exclusive } from "$lib/exclusive";
  import { CAPTURE_IMAGE_EVENT, type CaptureMode, type CapturePayload, type DragFiles } from "$lib/ipc";
  import { resolveEditorKey } from "$lib/keymap";
  import { CAPTURE_SHORTCUTS } from "$lib/shortcuts";
  import { tool, color, strokeWidth, fontSize, type Tool } from "$lib/stores";

  let canvasEl: HTMLDivElement;
  let editor: ChekyEditor | undefined;
  let hasImage = $state(false);
  let canUndo = $state(false);
  let canRedo = $state(false);
  let toast = $state<string | null>(null);

  // Tool definitions (labels and single-key shortcuts). Spec 3.5.
  const tools: { id: Tool; label: string; key: string; icon: string }[] = [
    { id: "select", label: "Select", key: "V", icon: "↖" },
    { id: "arrow", label: "Arrow", key: "A", icon: "↗" },
    { id: "text", label: "Text", key: "T", icon: "T" },
    { id: "rect", label: "Rectangle", key: "R", icon: "▭" },
    { id: "roundrect", label: "Rounded", key: "", icon: "▢" },
    { id: "ellipse", label: "Ellipse", key: "", icon: "◯" },
    { id: "line", label: "Line", key: "", icon: "／" },
  ];

  const palette = ["#ff3b30", "#ff9500", "#ffcc00", "#34c759", "#007aff", "#5856d6", "#000000", "#ffffff"];

  let unlisten: UnlistenFn | undefined;

  function refresh() {
    if (!editor) return;
    hasImage = editor.hasImage();
    canUndo = editor.canUndo();
    canRedo = editor.canRedo();
  }

  function showToast(msg: string) {
    toast = msg;
    setTimeout(() => (toast = null), 2000);
  }

  onMount(async () => {
    editor = new ChekyEditor(canvasEl);
    editor.onChange = refresh;
    // Reflect internal tool switches (e.g. auto-"select" after drawing) into the toolbar
    editor.onToolChange = (t) => tool.set(t);
    editor.setTool($tool);
    editor.setColor($color);
    editor.setStrokeWidth($strokeWidth);
    editor.setFontSize($fontSize);

    unlisten = await listen<CapturePayload>(CAPTURE_IMAGE_EVENT, (e) => {
      editor!.loadImage(e.payload.dataUrl, e.payload.width, e.payload.height);
      refresh();
    });

    // Recover the last capture so the image survives a remount (HMR / reload).
    const last = await invoke<CapturePayload | null>("get_last_capture");
    if (last) {
      editor.loadImage(last.dataUrl, last.width, last.height);
      refresh();
    }

    window.addEventListener("keydown", onKeydown);
    window.addEventListener("resize", onResize);
  });

  onDestroy(() => {
    unlisten?.();
    window.removeEventListener("keydown", onKeydown);
    window.removeEventListener("resize", onResize);
    editor?.destroy();
  });

  function onResize() {
    editor?.fit();
  }

  // Reflect store changes into the editor
  $effect(() => {
    editor?.setColor($color);
  });
  $effect(() => {
    editor?.setStrokeWidth($strokeWidth);
  });
  $effect(() => {
    editor?.setFontSize($fontSize);
  });

  function selectTool(t: Tool) {
    tool.set(t);
    editor?.setTool(t);
  }

  // Output actions are exclusive: e.g. repeated ⌘S while the save dialog is open is ignored.
  const doSave = exclusive(async () => {
    if (!editor?.hasImage()) return;
    try {
      const saved = await invoke<boolean>("save_png", { base64: editor.exportBase64() });
      if (saved) showToast("Saved");
    } catch (err) {
      showToast(`Save failed: ${err}`);
    }
  });

  const doCopy = exclusive(async () => {
    if (!editor?.hasImage()) return;
    try {
      await invoke("copy_png", { base64: editor.exportBase64() });
      showToast("Copied to clipboard");
    } catch (err) {
      showToast(`Copy failed: ${err}`);
    }
  });

  async function newCapture(mode: CaptureMode) {
    try {
      await invoke("start_capture", { mode });
    } catch (err) {
      showToast(`Capture failed: ${err}`);
    }
  }

  // Drag-out (S-03): write the annotated image to a temp file and start the OS native drag
  const dragOut = exclusive(async () => {
    if (!editor?.hasImage()) return;
    try {
      const files = await invoke<DragFiles>("save_temp_png", { base64: editor.exportBase64() });
      await startDrag({ item: [files.path], icon: files.icon });
    } catch (err) {
      showToast(`Drag failed: ${err}`);
    }
  });

  function onDragOut(e: DragEvent) {
    e.preventDefault();
    dragOut();
  }

  function onKeydown(e: KeyboardEvent) {
    const action = resolveEditorKey({
      key: e.key,
      metaKey: e.metaKey,
      ctrlKey: e.ctrlKey,
      shiftKey: e.shiftKey,
      targetTag: (e.target as HTMLElement | null)?.tagName,
    });
    if (!action) return;
    if (action.type !== "tool") e.preventDefault();
    switch (action.type) {
      case "undo":
        editor?.undo();
        break;
      case "redo":
        editor?.redo();
        break;
      case "save":
        doSave();
        break;
      case "copy":
        doCopy();
        break;
      case "delete":
        editor?.deleteSelected();
        break;
      case "tool":
        selectTool(action.tool);
        break;
    }
  }
</script>

<div class="app">
  <!-- Top toolbar -->
  <div class="toolbar">
    {#each tools as t (t.id)}
      <button
        class="tool"
        class:active={$tool === t.id}
        title={t.key ? `${t.label} (${t.key})` : t.label}
        onclick={() => selectTool(t.id)}
      >
        <span class="ic">{t.icon}</span>
        <span class="lb">{t.label}</span>
      </button>
    {/each}
    <div class="spacer"></div>
    <button class="cap" onclick={() => newCapture("region")} title="Region ({CAPTURE_SHORTCUTS.region})">+ Region</button>
    <button class="cap" onclick={() => newCapture("fullscreen")} title="Full screen ({CAPTURE_SHORTCUTS.fullscreen})">+ Full screen</button>
    <button class="cap" onclick={() => newCapture("window")} title="Window ({CAPTURE_SHORTCUTS.window})">+ Window</button>
  </div>

  <!-- Canvas -->
  <div class="stage-wrap">
    <div class="stage" bind:this={canvasEl}></div>
    {#if !hasImage}
      <div class="empty">
        <p>Capture from the menu bar icon or a shortcut</p>
        <p class="keys">
          {CAPTURE_SHORTCUTS.region} Region · {CAPTURE_SHORTCUTS.fullscreen} Full screen · {CAPTURE_SHORTCUTS.window} Window
        </p>
        <div class="empty-actions">
          <button onclick={() => newCapture("region")}>Select region</button>
          <button onclick={() => newCapture("fullscreen")}>Full screen</button>
          <button onclick={() => newCapture("window")}>Window</button>
        </div>
      </div>
    {/if}
  </div>

  <!-- Bottom bar: color / stroke width / Undo/Redo / output -->
  <div class="bottombar">
    <div class="colors">
      {#each palette as c (c)}
        <button
          class="swatch"
          class:active={$color === c}
          style="background:{c}"
          aria-label={c}
          onclick={() => color.set(c)}
        ></button>
      {/each}
      <input type="color" value={$color} oninput={(e) => color.set(e.currentTarget.value)} />
    </div>

    <label class="width">
      Stroke
      <input type="range" min="1" max="30" value={$strokeWidth} oninput={(e) => strokeWidth.set(+e.currentTarget.value)} />
      <span>{$strokeWidth}</span>
    </label>

    <label class="width">
      Text
      <input type="range" min="10" max="96" value={$fontSize} oninput={(e) => fontSize.set(+e.currentTarget.value)} />
      <span>{$fontSize}</span>
    </label>

    <div class="spacer"></div>

    <button class="act" disabled={!canUndo} onclick={() => editor?.undo()} title="Undo (⌘Z)">↶ Undo</button>
    <button class="act" disabled={!canRedo} onclick={() => editor?.redo()} title="Redo (⌘⇧Z)">↷ Redo</button>
    <button
      class="act drag"
      class:disabled={!hasImage}
      draggable={hasImage}
      ondragstart={onDragOut}
      title="Drag from here to hand off to another app"
    >↗ Drag</button>
    <button class="act" disabled={!hasImage} onclick={doCopy} title="Copy (⌘C)">Copy</button>
    <button class="act primary" disabled={!hasImage} onclick={doSave} title="Save (⌘S)">Save</button>
  </div>

  {#if toast}
    <div class="toast">{toast}</div>
  {/if}
</div>

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100vh;
    background: #ececec;
    color: #1d1d1f;
  }
  .toolbar,
  .bottombar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    background: #f7f7f7;
    border-bottom: 1px solid #d9d9d9;
  }
  .bottombar {
    border-bottom: none;
    border-top: 1px solid #d9d9d9;
  }
  .spacer {
    flex: 1;
  }
  .tool {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-width: 52px;
    padding: 4px 6px;
    border: 1px solid transparent;
    border-radius: 8px;
    background: transparent;
    cursor: pointer;
    font-size: 11px;
    color: #333;
  }
  .tool .ic {
    font-size: 18px;
    line-height: 1.1;
  }
  .tool:hover {
    background: #e6e6e6;
  }
  .tool.active {
    background: #ffffff;
    border-color: #007aff;
    color: #007aff;
  }
  .cap {
    padding: 6px 10px;
    border: 1px solid #cfcfcf;
    border-radius: 8px;
    background: #fff;
    cursor: pointer;
    font-size: 12px;
  }
  .cap:hover {
    background: #f0f0f0;
  }
  .stage-wrap {
    position: relative;
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    background: #d0d0d0;
  }
  .stage {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
  }
  .empty {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: #666;
    pointer-events: none;
  }
  .empty .keys {
    font-size: 13px;
    color: #888;
  }
  .empty-actions {
    display: flex;
    gap: 8px;
    margin-top: 12px;
    pointer-events: auto;
  }
  .empty-actions button {
    padding: 8px 14px;
    border: 1px solid #bbb;
    border-radius: 8px;
    background: #fff;
    cursor: pointer;
  }
  .colors {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .swatch {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 2px solid #fff;
    box-shadow: 0 0 0 1px #bbb;
    cursor: pointer;
    padding: 0;
  }
  .swatch.active {
    box-shadow: 0 0 0 2px #007aff;
  }
  input[type="color"] {
    width: 26px;
    height: 26px;
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
  }
  .width {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: #444;
  }
  .width span {
    width: 22px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .act {
    padding: 6px 12px;
    border: 1px solid #cfcfcf;
    border-radius: 8px;
    background: #fff;
    cursor: pointer;
    font-size: 12px;
  }
  .act:hover:not(:disabled) {
    background: #f0f0f0;
  }
  .act:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .act.drag {
    cursor: grab;
  }
  .act.drag:active {
    cursor: grabbing;
  }
  .act.drag.disabled {
    opacity: 0.4;
    cursor: default;
  }
  .act.primary {
    background: #007aff;
    border-color: #007aff;
    color: #fff;
  }
  .act.primary:hover:not(:disabled) {
    background: #0069d9;
  }
  .toast {
    position: absolute;
    bottom: 60px;
    left: 50%;
    transform: translateX(-50%);
    background: rgba(0, 0, 0, 0.8);
    color: #fff;
    padding: 8px 16px;
    border-radius: 20px;
    font-size: 13px;
    pointer-events: none;
  }

  @media (prefers-color-scheme: dark) {
    .app {
      background: #2a2a2a;
      color: #f0f0f0;
    }
    .toolbar,
    .bottombar {
      background: #333;
      border-color: #444;
    }
    .tool {
      color: #ddd;
    }
    .tool:hover {
      background: #3d3d3d;
    }
    .tool.active {
      background: #1c1c1c;
    }
    .cap,
    .act {
      background: #3a3a3a;
      border-color: #555;
      color: #eee;
    }
    .stage-wrap {
      background: #1f1f1f;
    }
  }
</style>
