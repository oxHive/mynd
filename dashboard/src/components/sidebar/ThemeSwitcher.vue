<script setup>
import { computed, ref } from 'vue'
import { useThemeStore } from '../../stores/theme.js'

const theme = useThemeStore()

const OPTIONS = [
  { value: 'system', label: 'System theme', short: 'System', icon: 'computer' },
  { value: 'light', label: 'Light theme', short: 'Light', icon: 'light_mode' },
  { value: 'dark', label: 'Dark theme', short: 'Dark', icon: 'dark_mode' },
]
const current = computed(() => OPTIONS.find(o => o.value === theme.mode) ?? OPTIONS[0])

const FLYOUT_OPEN = 'rail:group-hover/theme:visible rail:group-hover/theme:translate-x-0 rail:group-hover/theme:opacity-100 rail:group-focus-within/theme:visible rail:group-focus-within/theme:translate-x-0 rail:group-focus-within/theme:opacity-100 rail:motion-safe:group-hover/theme:[transition:opacity_.14s,translate_.14s,visibility_0s] rail:motion-safe:group-focus-within/theme:[transition:opacity_.14s,translate_.14s,visibility_0s]'

// Escape closes the rail flyout (WCAG 1.4.13) and puts focus on the trigger: hiding the
// options under a focused one would drop focus. Hover, a click on the trigger, or focus
// leaving the switcher opens it again. At full width the options always show, so it's a no-op.
const trigger = ref(null)
const dismissed = ref(false)
function dismiss() {
  dismissed.value = true
  trigger.value?.focus()
}
function onFocusOut(e) {
  if (!e.currentTarget.contains(e.relatedTarget)) dismissed.value = false
}
</script>

<template>
  <!-- MYND-005: same setting as Settings > Appearance > Theme. The sidebar is always dark, so side-* colors in both themes.
       MYND-010: in the rail, a trigger shows the current mode and hover or focus slides the options out to its right. -->
  <div class="group/theme relative mt-2.5" @keydown.esc="dismiss" @focusout="onFocusOut" @mouseenter="dismissed = false">
    <!-- Safari doesn't focus a clicked button; focus is what keeps the flyout open after a tap. -->
    <button
      type="button"
      :aria-label="`Theme: ${current.short}`"
      class="hidden h-9 w-9 items-center justify-center rounded-md border border-side-border-strong bg-side text-side-fg transition-colors duration-150 group-hover/theme:bg-side-hover group-focus-within/theme:bg-side-hover rail:inline-flex"
      ref="trigger"
      @click="dismissed = false; $event.currentTarget.focus()"
    >
      <span class="material-symbols-outlined text-[18px]!" aria-hidden="true">{{ current.icon }}</span>
    </button>
    <!-- Rail flyout: hidden with visibility so its options aren't Tab stops while closed; the ::before bridges the gap so the pointer can cross it. -->
    <div
      role="radiogroup"
      aria-label="Theme"
      class="flex gap-0.5 rounded-[4px] border border-side-border bg-side p-0.5 rail:invisible rail:absolute rail:left-[calc(100%+10px)] rail:top-1/2 rail:z-[2] rail:-translate-x-1.5 rail:-translate-y-1/2 rail:gap-[2px] rail:border-side-border-raised rail:p-[3px] rail:opacity-0 rail:shadow-lg rail:before:absolute rail:before:inset-y-0 rail:before:right-full rail:before:w-3 rail:before:content-[''] rail:motion-safe:[transition:opacity_.14s,translate_.14s,visibility_0s_.14s]"
      :class="dismissed ? '' : FLYOUT_OPEN"
    >
      <button
        v-for="o in OPTIONS"
        :key="o.value"
        type="button"
        role="radio"
        :aria-checked="theme.mode === o.value"
        :aria-label="o.label"
        :title="o.label"
        class="relative flex h-[26px] flex-1 items-center justify-center rounded-[3px] border [transition:background-color_.15s,color_.15s,border-color_.15s,scale_.18s_cubic-bezier(.34,1.56,.64,1)] hover:z-[1] hover:bg-side-active hover:text-white focus-visible:z-[1] focus-visible:bg-side-active focus-visible:text-white focus-visible:outline-primary-dark focus-visible:outline-offset-1 motion-safe:hover:scale-110 motion-safe:focus-visible:scale-110 motion-safe:active:scale-[1.04] rail:h-[30px] rail:flex-none rail:gap-1.5 rail:px-2.5"
        :class="theme.mode === o.value ? 'border-side-border-strong bg-side-active text-white' : 'border-transparent text-side-muted'"
        @click="theme.setMode(o.value)"
      >
        <span class="material-symbols-outlined text-[16px]!" aria-hidden="true">{{ o.icon }}</span>
        <span aria-hidden="true" class="hidden font-body text-ui whitespace-nowrap rail:inline">{{ o.short }}</span>
      </button>
    </div>
  </div>
</template>
