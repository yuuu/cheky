<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import Editor from "$lib/components/Editor.svelte";
  import Overlay from "$lib/components/Overlay.svelte";

  // Both the main and overlay windows load the same index.html,
  // so switch the content based on the window label.
  let label = $state<string | null>(null);

  onMount(() => {
    label = getCurrentWindow().label;
    if (label === "overlay") document.body.classList.add("overlay");
  });
</script>

{#if label === "overlay"}
  <Overlay />
{:else if label}
  <Editor />
{/if}
