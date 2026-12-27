<script setup>
// The Memories screen on its own, for the landing page to show in a frame (MYND-028).
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { openEvents } from '../api/client.js'
import Toast from '../components/shared/Toast.vue'
import { useGraphStore } from '../stores/graph.js'
import { useMemoriesStore } from '../stores/memories.js'
import { useTagSettingsStore } from '../stores/tagSettings.js'
import { useThemeStore } from '../stores/theme.js'
import { useUiStore } from '../stores/ui.js'
import MemoriesView from '../views/MemoriesView.vue'
import { forgetLastVisit } from './lastVisit.js'
import { EMBED_START } from './sampleData.js'
import './embed.css'

forgetLastVisit()

const ui = useUiStore()
const memories = useMemoriesStore()
const graph = useGraphStore()
const tagSettings = useTagSettingsStore()

// The landing page's theme, not the one the visitor chose in the demo.
useThemeStore().forced = new URLSearchParams(location.search).get('theme') === 'dark' ? 'dark' : 'light'
ui.embed = true
ui.detailsWide = false

const ready = ref(false)
const failed = ref(false)
const reload = () => location.reload()
let events, unmounted = false
onMounted(() => load().catch(() => { failed.value = true }))
async function load() {
  // Audit fixes are left out: the panel that shows them isn't here.
  await Promise.all([ui.pollServerStatus(), memories.fetchAll(), graph.fetchEdges(), tagSettings.fetchNamespaces()])
  memories.select(memories.all.find(m => m.id === EMBED_START))
  events = await openEvents()
  if (unmounted) return events.close()
  events.onmessage = () => { memories.refreshSilently(); graph.fetchEdges() }
  ready.value = true
}
onBeforeUnmount(() => { unmounted = true; events?.close() })
</script>

<template>
  <main class="hm-shell embed">
    <MemoriesView v-if="ready" />
    <div v-else-if="failed" role="alert" class="m-auto flex flex-col items-center gap-3 text-ui text-fg-muted">
      The demo could not load.
      <button type="button" class="hm-btn hm-btn-sm hm-btn-default" @click="reload">Retry</button>
    </div>
    <Toast />
  </main>
</template>
