<script setup>
import { useId } from 'vue'

// Small "i" button next to a setting label; the explanation shows on hover or keyboard focus.
defineProps({ label: { type: String, required: true }, text: { type: String, required: true } })
const id = useId()
</script>

<template>
  <span class="group/infotip relative ml-1 inline-flex align-[-3px]">
    <button
      type="button"
      class="inline-flex size-5 cursor-help items-center justify-center rounded-full text-fg-faint hover:bg-chip hover:text-fg"
      :aria-label="`About ${label}`"
      :aria-describedby="id"
      @keydown.esc="$event.currentTarget.blur()"
    >
      <span class="material-symbols-outlined text-[16px]!" aria-hidden="true">info</span>
    </button>
    <!-- Visibility flips only after the fade, so the pointer can cross the gap onto the bubble. -->
    <span
      :id="id"
      role="tooltip"
      class="invisible absolute -left-1.5 top-[calc(100%+6px)] z-30 w-60 rounded-md border border-side-border-raised bg-side px-2.5 py-2 font-body text-xs font-normal leading-normal text-side-fg opacity-0 shadow-lg [transition:opacity_150ms,visibility_0s_150ms] group-hover/infotip:[transition-delay:0s] group-focus-within/infotip:[transition-delay:0s] group-focus-within/infotip:visible group-focus-within/infotip:opacity-100 group-hover/infotip:visible group-hover/infotip:opacity-100"
    >{{ text }}</span>
  </span>
</template>
