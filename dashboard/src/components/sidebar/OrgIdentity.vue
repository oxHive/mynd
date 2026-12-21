<script setup>
import { computed } from 'vue'
import { useUiStore } from '../../stores/ui.js'
import { orgIdentity } from '../../lib/org.js'

// MYND-014 connected state only; the "Wardn not connected" button is MYND-015 (#150).
const ui = useUiStore()
const org = computed(() => orgIdentity(ui.orgInfo))
const label = computed(() => org.value && `${org.value.name}, signed in with Wardn as ${org.value.account}`)
</script>

<template>
  <div
    v-if="org"
    data-testid="org-identity"
    :title="label"
    class="mx-3 mt-3 flex items-center gap-2.5 rounded-[4px] border border-side-border bg-side-raised px-2.5 py-2 rail:mx-auto rail:justify-center rail:border-0 rail:bg-transparent rail:p-0"
  >
    <span
      aria-hidden="true"
      class="flex h-7 w-7 shrink-0 items-center justify-center rounded-[4px] bg-side-org font-headline text-micro font-extrabold tracking-[0.02em] text-side rail:h-8 rail:w-8"
    >{{ org.initials }}</span>
    <span aria-hidden="true" class="flex min-w-0 flex-1 flex-col rail:hidden">
      <span class="truncate text-ui font-semibold text-side-fg">{{ org.name }}</span>
      <span class="truncate text-caption text-side-muted">{{ org.account }}</span>
    </span>
    <span class="sr-only">{{ label }}</span>
  </div>
</template>
