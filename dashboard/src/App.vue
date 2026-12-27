<script setup>
import { onMounted, onBeforeUnmount, watch } from 'vue'
import { useUiStore } from './stores/ui.js'
import { useMemoriesStore } from './stores/memories.js'
import { useGraphStore } from './stores/graph.js'
import { useFeedbackStore } from './stores/feedback.js'
import { useTagSettingsStore } from './stores/tagSettings.js'
import { useThemeStore } from './stores/theme.js'
import { useFontScaleStore } from './stores/fontScale.js'
import { useAnalyticsStore } from './stores/analytics.js'
import { useAuditStore } from './stores/audit.js'
import { useUpdateStore } from './stores/update.js'
import { useHiveStore } from './stores/hive.js'
import { openEvents } from './api/client.js'
import AppSidebar from './components/sidebar/AppSidebar.vue'
import AuditPanel from './components/audit/AuditPanel.vue'
import UpdateModal from './components/update/UpdateModal.vue'
import Toast from './components/shared/Toast.vue'
import AnalyticsView from './views/AnalyticsView.vue'
import MemoriesView from './views/MemoriesView.vue'
import FeedbackView from './views/FeedbackView.vue'
import SettingsView from './views/SettingsView.vue'

const ui = useUiStore()
const memories = useMemoriesStore()
const graph = useGraphStore()
const fb = useFeedbackStore()
const tagSettings = useTagSettingsStore()
const analytics = useAnalyticsStore()
const audit = useAuditStore()
const update = useUpdateStore()
const hive = useHiveStore()
useThemeStore() // applies data-theme to <html> as soon as the store is created
useFontScaleStore() // applies zoom to <html> as soon as the store is created

const VIEWS = ['analytics', 'memories', 'feedback', 'settings']
const apiBase = window.MYND_API || 'http://localhost:3456'
let pollInterval
let eventSource
let unmounted = false

// Graph was a page of its own: its address opens Memories on the graph.
const isGraphAddress = () => location.hash === '#/graph'
const viewInAddress = () => (isGraphAddress() ? 'memories' : location.hash.replace('#/', ''))

function applyHash() {
  const view = viewInAddress()
  if (!VIEWS.includes(view)) return
  ui.requestActiveView(view)
  if (isGraphAddress()) ui.memoriesView = 'graph'
}

// Rewriting an address that already leads here would add a history entry Back can't get past.
watch(() => ui.activeView, v => { if (viewInAddress() !== v) location.hash = '#/' + v })

onMounted(async () => {
  applyHash()
  window.addEventListener('hashchange', applyHash)

  await ui.pollServerStatus()

  if (ui.serverStatus !== 'unreachable') {
    await Promise.all([
      memories.fetchAll(),
      graph.fetchEdges(),
      fb.fetchConflicts(),
      fb.fetchFeedback(),
      tagSettings.fetchNamespaces(),
      analytics.fetchSessionLogs(),
      audit.hydrate(),
      update.refresh(),
      hive.fetchStatus(),
    ])
    hive.primeOnlineSnapshot()
  }

  if (unmounted) return // the hosted demo can be left while this loads
  pollInterval = setInterval(() => ui.pollServerStatus(), 30_000)

  if (ui.serverStatus !== 'unreachable') {
    // Silently reflects memories/edges changed elsewhere (e.g. via MCP tool
    // calls) without a visible reload — the browser reconnects on its own
    // if the connection drops.
    eventSource = await openEvents()
    if (unmounted) return eventSource.close()
    eventSource.onmessage = (e) => {
      let data
      try { data = JSON.parse(e.data) } catch { data = { type: 'changed' } }
      if (data.type === 'audit_session') audit.handleEvent(data)
      if (data.type === 'audit_proposals') audit.fetchProposals()
      if (data.type === 'changed' || data.type === 'audit_session') {
        memories.refreshSilently()
        graph.fetchEdges()
        fb.fetchConflicts()
        fb.fetchFeedback()
        ui.pollServerStatus() // the sidebar's counts
      }
      if (data.type === 'update_available' || data.type === 'update_progress' || data.type === 'update_failed') {
        update.handleEvent(data)
      }
      if (data.type === 'hive_peer_status_changed') hive.handlePeerStatusChanged()
    }
  }
})

onBeforeUnmount(() => {
  unmounted = true
  clearInterval(pollInterval)
  eventSource?.close()
  window.removeEventListener('hashchange', applyHash)
})
</script>

<template>
  <div class="hm-shell">

    <!-- First-load loader while we confirm the backend is reachable -->
    <div v-if="ui.serverStatus === 'checking'"
      class="flex flex-col items-center justify-center w-full gap-3"
      style="color:var(--hm-text-tertiary)">
      <div class="hm-hex hm-skeleton" style="width:28px; height:28px"></div>
      <p style="font-size:var(--fs-caption)">Connecting to Mynd server…</p>
    </div>

    <!-- Full-screen error when server unreachable on first load -->
    <div v-else-if="ui.serverStatus === 'unreachable' && !memories.all.length"
      class="flex flex-col items-center justify-center w-full gap-4"
      style="color:var(--hm-text-secondary)">
      <p style="font-size:var(--fs-body)">Cannot connect to Mynd server at
        <code class="font-mono">{{ apiBase }}</code>.</p>
      <p style="font-size:var(--fs-caption); color:var(--hm-text-tertiary)">Run <code class="font-mono">mynd up</code> and then retry.</p>
      <button class="hm-btn hm-btn-default mt-2" @click="ui.pollServerStatus().then(() => memories.fetchAll())">
        Retry
      </button>
    </div>

    <template v-else>
      <AppSidebar />
      <div class="flex min-w-0 flex-1 flex-col">
        <slot name="notice" />
        <main class="flex min-h-0 flex-1 overflow-hidden">
          <AnalyticsView v-show="ui.activeView === 'analytics'" />
          <MemoriesView v-show="ui.activeView === 'memories'" />
          <FeedbackView v-show="ui.activeView === 'feedback'" />
          <SettingsView v-show="ui.activeView === 'settings'" />
        </main>
      </div>
      <!-- Global: open from any page whenever there are fixes or suggestions to review. -->
      <AuditPanel v-if="audit.panelOpen" />
      <UpdateModal
        v-if="update.changelogOpen || update.status === 'updating'"
        @close="update.changelogOpen = false"
      />
    </template>

    <Toast />
  </div>
</template>
