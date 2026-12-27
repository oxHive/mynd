import { defineStore } from 'pinia'
import { ref, watch } from 'vue'
import { getStatus } from '../api/memories.js'
import { readStored } from '../lib/localStore.js'

const DETAILS_WIDTH_KEY = 'mynd.details.width'

export const useUiStore = defineStore('ui', () => {
  const activeView = ref('memories')
  const memoriesView = ref('graph') // 'graph' | 'list' | 'tree': the left side of Memories
  const listGroupBy = ref('project') // 'project' | 'layer' | 'updated' | 'none'
  const listCollapsed = ref(new Set()) // '<grouping>:<group key>'
  const listTarget = ref(null) // the key of a project group the list should scroll to and focus, then clear
  const treeFolded = ref(new Set()) // treeKey(project, layer, index id): '' is the project, 'unfiled' its unfiled memories
  const treeTarget = ref(null) // the id of a memory the tree should unfold, scroll to and focus, then clear
  const embed = ref(false) // the landing page's embed (MYND-028). Read it as `__HOSTED__ && ui.embed`, so its code stays out of the build in the binary
  const detailsWide = ref(readStored(DETAILS_WIDTH_KEY) !== 'narrow')
  watch(detailsWide, wide => {
    if (__HOSTED__ && embed.value) return
    try { localStorage.setItem(DETAILS_WIDTH_KEY, wide ? 'half' : 'narrow') } catch { /* not remembered */ }
  })
  const serverStatus = ref('checking') // 'checking'|'running'|'unreachable'|'syncing'|'sync_failed'
  const serverInfo = ref(null)
  const syncInfo = ref(null)
  const orgInfo = ref(null)
  const toast = ref({ message: '', visible: false })

  // Lets a view (currently: Settings > Tags) veto a top-level view switch
  // while it has unsaved edits. Set to a () => boolean function that
  // returns true if it's safe to navigate away (prompting the user itself
  // if needed), false to cancel the navigation. Only one guard at a time;
  // registered/cleared by the view that owns the unsaved state.
  const navigationGuard = ref(null)

  function registerNavigationGuard(fn) {
    navigationGuard.value = fn
  }

  function clearNavigationGuard() {
    navigationGuard.value = null
  }

  // Use this instead of assigning `activeView` directly from anywhere a
  // user-initiated navigation can happen (sidebar clicks, hash changes,
  // "back to memories" shortcuts) so the guard actually gets a chance to run.
  function requestActiveView(view) {
    if (view === activeView.value) return
    if (navigationGuard.value && !navigationGuard.value()) return
    activeView.value = view
  }

  let toastTimer = null

  function showToast(message, duration = 2200) {
    if (toastTimer) clearTimeout(toastTimer)
    toast.value = { message, visible: true }
    toastTimer = setTimeout(() => { toast.value.visible = false }, duration)
  }

  async function copyToClipboard(text) {
    if (__HOSTED__ && text.startsWith('/')) {
      return showToast(`With Mynd installed, this copies ${text} to paste into Claude Code`, 4000)
    }
    try {
      await navigator.clipboard.writeText(text)
    } catch { // blocked, as in a frame without allow="clipboard-write"
      return showToast('Could not copy ' + text)
    }
    showToast('Copied: ' + text)
  }

  async function pollServerStatus() {
    try {
      const data = await getStatus()
      serverStatus.value = 'running'
      serverInfo.value = data.info ?? data
      syncInfo.value = data.sync ?? null
      orgInfo.value = data.org ?? null
    } catch {
      serverStatus.value = 'unreachable'
    }
  }

  return {
    activeView, memoriesView, listGroupBy, listCollapsed, listTarget, treeFolded, treeTarget, embed, detailsWide, serverStatus, serverInfo, syncInfo, orgInfo, toast, navigationGuard,
    registerNavigationGuard, clearNavigationGuard, requestActiveView,
    showToast, copyToClipboard, pollServerStatus,
  }
})
