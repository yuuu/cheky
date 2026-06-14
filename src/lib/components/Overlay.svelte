<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";

  type WindowInfo = { id: number; title: string; x: number; y: number; width: number; height: number };
  type OverlayState = {
    mode: "region" | "window";
    dataUrl: string;
    monitorWidth: number;
    monitorHeight: number;
    windows: WindowInfo[];
  };
  type Rect = { left: number; top: number; width: number; height: number };
  type Dir = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";
  type Action = "none" | "new" | "move" | Dir;

  let ov = $state<OverlayState | null>(null);
  let imgEl = $state<HTMLImageElement | undefined>(undefined);

  // Region selection (viewport CSS px). Editable until confirmed.
  let sel = $state<Rect | null>(null);
  let action = $state<Action>("none");
  let startMouse = { x: 0, y: 0 };
  let startSel: Rect = { left: 0, top: 0, width: 0, height: 0 };

  let hoverId = $state<number | null>(null);

  const handles: Dir[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

  // Scale from viewport (logical px) to the window highlight frame
  const winScaleX = $derived(ov ? window.innerWidth / ov.monitorWidth : 1);
  const winScaleY = $derived(ov ? window.innerHeight / ov.monitorHeight : 1);

  // The window under the cursor (on overlap, pick the smallest, i.e. closest to the front)
  const hoverWin = $derived(ov?.windows.find((w) => w.id === hoverId) ?? null);

  function hitTest(px: number, py: number): number | null {
    if (!ov) return null;
    let bestId: number | null = null;
    let bestArea = Infinity;
    for (const w of ov.windows) {
      const l = w.x * winScaleX;
      const t = w.y * winScaleY;
      const r = (w.x + w.width) * winScaleX;
      const b = (w.y + w.height) * winScaleY;
      if (px >= l && px <= r && py >= t && py <= b) {
        const area = w.width * w.height;
        if (area < bestArea) {
          bestArea = area;
          bestId = w.id;
        }
      }
    }
    return bestId;
  }

  // Whether it's OK to show the confirm button
  const ready = $derived(!!sel && sel.width >= 3 && sel.height >= 3);

  function physDims(w: number, h: number): string {
    const ratio = imgEl && imgEl.naturalWidth ? imgEl.naturalWidth / window.innerWidth : 1;
    return `${Math.round(w * ratio)} × ${Math.round(h * ratio)}`;
  }

  function clamp(v: number, min: number, max: number) {
    return Math.max(min, Math.min(max, v));
  }

  function normalize(l: number, t: number, r: number, b: number): Rect {
    const W = window.innerWidth;
    const H = window.innerHeight;
    l = clamp(l, 0, W);
    r = clamp(r, 0, W);
    t = clamp(t, 0, H);
    b = clamp(b, 0, H);
    return { left: Math.min(l, r), top: Math.min(t, b), width: Math.abs(r - l), height: Math.abs(b - t) };
  }

  onMount(async () => {
    ov = await invoke<OverlayState | null>("get_overlay_state");
    window.addEventListener("keydown", onKeydown);
  });
  onDestroy(() => window.removeEventListener("keydown", onKeydown));

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") cancel();
    else if (e.key === "Enter" && ready) confirm();
  }

  async function cancel() {
    await invoke("cancel_overlay");
  }

  async function confirm() {
    if (!ready || !sel) return;
    await invoke("finish_region", {
      x: sel.left / window.innerWidth,
      y: sel.top / window.innerHeight,
      width: sel.width / window.innerWidth,
      height: sel.height / window.innerHeight,
    });
  }

  // Press on the background (empty area) → start a new selection
  function onBgDown(e: MouseEvent) {
    if (ov?.mode !== "region") return;
    action = "new";
    startMouse = { x: e.clientX, y: e.clientY };
    sel = { left: e.clientX, top: e.clientY, width: 0, height: 0 };
  }

  function beginMove(e: MouseEvent) {
    if (!sel) return;
    e.stopPropagation();
    action = "move";
    startMouse = { x: e.clientX, y: e.clientY };
    startSel = { ...sel };
  }

  function beginResize(e: MouseEvent, dir: Dir) {
    if (!sel) return;
    e.stopPropagation();
    action = dir;
    startMouse = { x: e.clientX, y: e.clientY };
    startSel = { ...sel };
  }

  function onMouseMove(e: MouseEvent) {
    if (ov?.mode === "window") {
      hoverId = hitTest(e.clientX, e.clientY);
      return;
    }
    if (action === "none") return;
    const dx = e.clientX - startMouse.x;
    const dy = e.clientY - startMouse.y;

    if (action === "new") {
      sel = normalize(startMouse.x, startMouse.y, e.clientX, e.clientY);
      return;
    }
    if (action === "move") {
      const W = window.innerWidth;
      const H = window.innerHeight;
      const left = clamp(startSel.left + dx, 0, W - startSel.width);
      const top = clamp(startSel.top + dy, 0, H - startSel.height);
      sel = { left, top, width: startSel.width, height: startSel.height };
      return;
    }
    // Resize
    let l = startSel.left;
    let t = startSel.top;
    let r = startSel.left + startSel.width;
    let b = startSel.top + startSel.height;
    if (action.includes("w")) l = startSel.left + dx;
    if (action.includes("e")) r = startSel.left + startSel.width + dx;
    if (action.includes("n")) t = startSel.top + dy;
    if (action.includes("s")) b = startSel.top + startSel.height + dy;
    sel = normalize(l, t, r, b);
  }

  function onMouseUp() {
    action = "none";
  }

  async function onOverlayClick() {
    if (ov?.mode === "window" && hoverId !== null) {
      await invoke("finish_window", { id: hoverId });
    }
  }
</script>

{#if ov}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    class="overlay {ov.mode}"
    onmousedown={onBgDown}
    onmousemove={onMouseMove}
    onmouseup={onMouseUp}
    onclick={onOverlayClick}
  >
    <img bind:this={imgEl} class="bg" src={ov.dataUrl} alt="" draggable="false" />
    <div class="dim"></div>

    {#if ov.mode === "region"}
      {#if sel}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="sel"
          style="left:{sel.left}px; top:{sel.top}px; width:{sel.width}px; height:{sel.height}px"
          onmousedown={beginMove}
        >
          <span class="size">{physDims(sel.width, sel.height)}</span>
          {#if action === "none"}
            {#each handles as d (d)}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="handle {d}" onmousedown={(e) => beginResize(e, d)}></div>
            {/each}
          {/if}
        </div>

        {#if ready && action === "none"}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="actions"
            style="left:{clamp(sel.left + sel.width - 168, 8, window.innerWidth - 176)}px; top:{sel.top + sel.height + 10 > window.innerHeight - 48 ? sel.top - 46 : sel.top + sel.height + 10}px"
            onmousedown={(e) => e.stopPropagation()}
          >
            <button class="ghost" onclick={() => (sel = null)}>Start over</button>
            <button class="primary" onclick={confirm}>Capture</button>
          </div>
        {/if}
      {/if}
      <div class="hint">
        Drag to select a region → fine-tune with the handles → "Capture"  /  Enter to confirm · Esc to cancel
      </div>
    {:else}
      {#if hoverWin}
        <div
          class="win hover"
          style="left:{hoverWin.x * winScaleX}px; top:{hoverWin.y * winScaleY}px; width:{hoverWin.width * winScaleX}px; height:{hoverWin.height * winScaleY}px"
        >
          {#if hoverWin.title}
            <span class="wtitle">{hoverWin.title}</span>
          {/if}
        </div>
      {/if}
      <div class="hint">Hover over a window and click  /  Esc to cancel</div>
    {/if}
  </div>
{/if}

<style>
  .overlay {
    position: fixed;
    inset: 0;
    overflow: hidden;
    cursor: crosshair;
  }
  .overlay.window {
    cursor: default;
  }
  .bg {
    position: absolute;
    inset: 0;
    width: 100vw;
    height: 100vh;
    object-fit: fill;
    pointer-events: none;
  }
  .dim {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.35);
    pointer-events: none;
  }
  /* Region selection frame: use a huge box-shadow spread so only the inside stays bright */
  .sel {
    position: absolute;
    border: 1.5px solid #007aff;
    box-shadow: 0 0 0 100vmax rgba(0, 0, 0, 0.35);
    background: transparent;
    cursor: move;
  }
  .sel .size {
    position: absolute;
    top: -22px;
    left: 0;
    background: #007aff;
    color: #fff;
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 4px;
    white-space: nowrap;
    pointer-events: none;
  }
  .handle {
    position: absolute;
    width: 12px;
    height: 12px;
    background: #fff;
    border: 1.5px solid #007aff;
    border-radius: 50%;
    box-sizing: border-box;
  }
  .handle.nw { left: -6px; top: -6px; cursor: nwse-resize; }
  .handle.n { left: calc(50% - 6px); top: -6px; cursor: ns-resize; }
  .handle.ne { right: -6px; top: -6px; cursor: nesw-resize; }
  .handle.e { right: -6px; top: calc(50% - 6px); cursor: ew-resize; }
  .handle.se { right: -6px; bottom: -6px; cursor: nwse-resize; }
  .handle.s { left: calc(50% - 6px); bottom: -6px; cursor: ns-resize; }
  .handle.sw { left: -6px; bottom: -6px; cursor: nesw-resize; }
  .handle.w { left: -6px; top: calc(50% - 6px); cursor: ew-resize; }
  .actions {
    position: fixed;
    display: flex;
    gap: 8px;
    z-index: 10;
  }
  .actions button {
    padding: 7px 16px;
    border-radius: 8px;
    border: none;
    font-size: 13px;
    cursor: pointer;
  }
  .actions .primary {
    background: #007aff;
    color: #fff;
  }
  .actions .ghost {
    background: rgba(60, 60, 60, 0.9);
    color: #fff;
  }
  .win {
    position: absolute;
    border: 2px solid transparent;
    box-sizing: border-box;
    pointer-events: none;
  }
  .win.hover {
    border-color: #007aff;
    background: rgba(0, 122, 255, 0.18);
  }
  .wtitle {
    position: absolute;
    top: 4px;
    left: 4px;
    background: rgba(0, 0, 0, 0.7);
    color: #fff;
    font-size: 11px;
    padding: 2px 6px;
    border-radius: 4px;
    max-width: 90%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    position: fixed;
    bottom: 28px;
    left: 50%;
    transform: translateX(-50%);
    background: rgba(0, 0, 0, 0.75);
    color: #fff;
    font-size: 13px;
    padding: 8px 16px;
    border-radius: 20px;
    pointer-events: none;
  }
</style>
