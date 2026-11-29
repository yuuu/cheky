<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { OVERLAY_REFRESH_EVENT, type OverlayState } from "$lib/ipc";
  import {
    HANDLES,
    actionsPosition,
    hitTestWindow,
    isReady,
    moveRect,
    normalize,
    physicalLabel,
    resizeRect,
    toFractions,
    windowRect,
    windowScale,
    type Dir,
    type Rect,
  } from "$lib/selection";

  type Action = "none" | "new" | "move" | Dir;

  let ov = $state<OverlayState | null>(null);
  let imgEl = $state<HTMLImageElement | undefined>(undefined);

  // Region selection (viewport CSS px). Editable until confirmed.
  let sel = $state<Rect | null>(null);
  let action = $state<Action>("none");
  let startMouse = { x: 0, y: 0 };
  let startSel: Rect = { left: 0, top: 0, width: 0, height: 0 };

  let hoverId = $state<number | null>(null);

  let unlisten: UnlistenFn | undefined;

  // Viewport size, tracked reactively: a reused overlay may be resized for another display.
  let vw = $state(window.innerWidth);
  let vh = $state(window.innerHeight);
  const view = () => ({ width: vw, height: vh });

  // Scale from monitor logical points to viewport px (for the window highlight frames)
  const winScale = $derived(
    ov ? windowScale(view(), { width: ov.monitorWidth, height: ov.monitorHeight }) : { x: 1, y: 1 },
  );

  // The window under the cursor (on overlap, the smallest, i.e. usually the frontmost)
  const hoverWin = $derived(ov?.windows.find((w) => w.id === hoverId) ?? null);

  // Whether it's OK to show the confirm button
  const ready = $derived(isReady(sel));

  /**
   * (Re)load the overlay state. The overlay window is kept alive (hidden) between
   * captures, so the backend asks us to refresh whenever a capture starts or ends.
   */
  async function load() {
    const next = await invoke<OverlayState | null>("get_overlay_state");
    sel = null;
    action = "none";
    hoverId = null;
    ov = next;
  }

  onMount(async () => {
    unlisten = await listen(OVERLAY_REFRESH_EVENT, load);
    await load();
    window.addEventListener("keydown", onKeydown);
  });
  onDestroy(() => {
    unlisten?.();
    window.removeEventListener("keydown", onKeydown);
  });

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") cancel();
    else if (e.key === "Enter" && ready) confirm();
  }

  async function cancel() {
    await invoke("cancel_overlay");
  }

  async function confirm() {
    if (!isReady(sel)) return;
    await invoke("finish_region", toFractions(sel, view()));
  }

  // Press on the background (empty area) → start a new selection
  function onBgDown(e: MouseEvent) {
    if (ov?.mode !== "region") return;
    action = "new";
    startMouse = { x: e.clientX, y: e.clientY };
    sel = { left: e.clientX, top: e.clientY, width: 0, height: 0 };
  }

  function beginDrag(e: MouseEvent, next: "move" | Dir) {
    if (!sel) return;
    e.stopPropagation();
    action = next;
    startMouse = { x: e.clientX, y: e.clientY };
    startSel = { ...sel };
  }

  function onMouseMove(e: MouseEvent) {
    if (ov?.mode === "window") {
      hoverId = hitTestWindow(ov.windows, e.clientX, e.clientY, winScale);
      return;
    }
    if (action === "none") return;
    const dx = e.clientX - startMouse.x;
    const dy = e.clientY - startMouse.y;
    if (action === "new") sel = normalize(startMouse.x, startMouse.y, e.clientX, e.clientY, view());
    else if (action === "move") sel = moveRect(startSel, dx, dy, view());
    else sel = resizeRect(startSel, action, dx, dy, view());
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

<svelte:window bind:innerWidth={vw} bind:innerHeight={vh} />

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
          onmousedown={(e) => beginDrag(e, "move")}
        >
          <span class="size">{physicalLabel(sel, imgEl?.naturalWidth ?? 0, vw)}</span>
          {#if action === "none"}
            {#each HANDLES as d (d)}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="handle {d}" onmousedown={(e) => beginDrag(e, d)}></div>
            {/each}
          {/if}
        </div>

        {#if ready && action === "none"}
          {@const pos = actionsPosition(sel, view())}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="actions"
            style="left:{pos.left}px; top:{pos.top}px"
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
        {@const r = windowRect(hoverWin, winScale)}
        <div class="win hover" style="left:{r.left}px; top:{r.top}px; width:{r.width}px; height:{r.height}px">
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
