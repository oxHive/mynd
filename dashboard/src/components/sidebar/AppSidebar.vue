<script setup>
import { computed, ref } from 'vue'
import { useUiStore } from '../../stores/ui.js'
import { useFeedbackStore } from '../../stores/feedback.js'
import { useGraphStore } from '../../stores/graph.js'
import { useAuditStore } from '../../stores/audit.js'
import { useUpdateStore } from '../../stores/update.js'
import ThemeSwitcher from './ThemeSwitcher.vue'
import OrgIdentity from './OrgIdentity.vue'
import { orgActive } from '../../lib/org.js'
import logoUrl from '../../assets/oxhive-logo-white.png'
import { BASE } from '../../api/client.js'
import DemoConnection from '../../hosted/DemoConnection.vue'

// The flag is written out in each file: imported from a shared one, demo code ends up in the embedded build.
const Demo = __HOSTED__ ? DemoConnection : null

const ui = useUiStore()
const feedback = useFeedbackStore()
const graph = useGraphStore()
const audit = useAuditStore()
const update = useUpdateStore()

const NAV_ITEMS = [
  { id: 'memories', label: 'Memories', icon: 'neurology' },
  { id: 'graph', label: 'Graph', icon: 'graph_3' },
  { id: 'analytics', label: 'Analytics', icon: 'insights' },
  { id: 'feedback', label: 'Feedback', icon: 'rate_review' },
  { id: 'settings', label: 'Settings', icon: 'settings' },
]

// Pending audit fixes and connection suggestions: badged on the two pages that surface them
// (both show the review bar), same treatment as the feedback count.
function navBadgeCount(id) {
  if (id === 'feedback') return feedback.conflicts.length + feedback.feedbackItems.length
  if (id === 'memories' || id === 'graph') return graph.pendingEdges.length + audit.proposals.length
  return 0
}

// Reachability of the local server only; sync health is shown separately.
const connected = computed(() => ['running', 'syncing', 'sync_failed'].includes(ui.serverStatus))

const memoryCount = computed(() => {
  if (!ui.serverInfo) return '—'
  const primary = ui.serverInfo?.memory_count ?? ui.serverInfo?.memoryCount ?? 0
  const org = ui.orgInfo?.count ?? 0
  return primary + org
})

const serverAddress = computed(() => (BASE || 'http://localhost:3456').replace(/^https?:\/\//, ''))

const STALE_SEC = 600

function syncedLabel(last) {
  if (!last) return 'not yet synced'
  const diffSec = Math.floor(Date.now() / 1000) - last
  if (diffSec < 60) return 'synced just now'
  return `synced ${Math.floor(diffSec / 60)}m ago`
}

// Synced before, but not in the last 10 minutes: background sync may have stalled.
function isStale(last) {
  return !!last && Math.floor(Date.now() / 1000) - last > STALE_SEC
}

const syncStatusText = computed(() => {
  if (ui.serverStatus === 'sync_failed') return 'sync failed'
  return ui.syncInfo?.enabled ? syncedLabel(ui.syncInfo.last_synced_at) : null
})
const syncWarn = computed(() =>
  ui.serverStatus === 'sync_failed' || (!!ui.syncInfo?.enabled && isStale(ui.syncInfo.last_synced_at))
)

// MYND-014: "Org synced {time}" with a green dot while the org is active.
const orgSyncStatusText = computed(() => {
  if (!ui.orgInfo?.configured) return null
  if (!ui.orgInfo.enabled) return 'Org sync disabled'
  return `Org ${syncedLabel(ui.orgInfo.last_synced_at)}`
})
const orgSyncWarn = computed(() => !!ui.orgInfo?.enabled && isStale(ui.orgInfo.last_synced_at))
const orgSyncDot = computed(() => {
  // No dot before the first sync, or while the server is down (orgInfo is then the last
  // poll's copy): green would vouch for a sync nobody can see.
  if (!connected.value || !orgActive(ui.orgInfo) || !ui.orgInfo.last_synced_at) return null
  // The ok dot carries the same halo as the Connected dot (design: dot--ok).
  return orgSyncWarn.value ? 'bg-gold-dark' : 'bg-ok-dot shadow-[0_0_0_3px_rgba(95,184,122,0.18)]'
})

const conflictCount = computed(() => ui.syncInfo?.conflict_count ?? 0)

// The rail shows only the dot, so its row's title carries the status (MYND-010).
const connectionTitle = computed(() => connected.value
  ? `Connected to ${serverAddress.value}${syncStatusText.value ? `, ${syncStatusText.value}` : ''}`
  : `Disconnected from ${serverAddress.value}`)

// A label that turns into a hover/focus tooltip in the icon rail. Opacity, not display,
// hides it, so it stays its button's accessible name.

const RAIL_TIP = 'nav__label rail:absolute rail:left-[calc(100%+12px)] rail:top-1/2 rail:-translate-y-1/2 rail:px-2.5 rail:py-[5px] rail:whitespace-nowrap rail:pointer-events-none rail:text-ui rail:text-side-fg rail:bg-side rail:border rail:border-side-border-raised rail:rounded-md rail:shadow-lg rail:opacity-0 rail:transition-opacity rail:duration-[120ms]'
const RAIL_TIP_SHOWN = 'rail:group-hover:opacity-100 rail:group-focus-visible:opacity-100'

// Escape hides the focused item's rail tooltip and leaves focus where it is (WCAG 1.4.13);
// the next focus or hover shows tooltips again. Full width has no tooltip, so it's a no-op there.
const hiddenTip = ref(null)
const tipClass = id => [RAIL_TIP, hiddenTip.value === id ? '' : RAIL_TIP_SHOWN]
</script>

<template>
  <aside class="flex h-full w-[248px] shrink-0 flex-col overflow-y-auto border-r border-side-border bg-side text-side-fg [&_:focus-visible]:outline-primary-dark rail:relative rail:z-40 rail:w-[68px] rail:overflow-visible">
    <!-- overflow-y-auto (full width only): on short windows or large text sizes the status card's theme switcher would be clipped. -->
    <!-- shortcut: the rail doesn't scroll, so its tooltips and theme flyout aren't clipped; it needs about 400px of height (575px at a 20px base font), about 440px (630px) with the update row, and about 44px (63px) more with the org identity row. If short windows matter, move the overlays out with Teleport and give the labels aria-labels. -->
    <!-- Brand -->
    <div class="flex items-center gap-3 border-b border-side-border py-[18px] pl-5 pr-4 rail:justify-center rail:px-0">
      <img :src="logoUrl" alt="OxHive" class="h-8 w-8 shrink-0" />
      <div class="min-w-0 rail:hidden">
        <div class="font-headline text-micro font-semibold uppercase leading-none tracking-[0.2em] text-primary-dark">OxHive</div>
        <div class="mt-1 font-headline text-xl font-extrabold leading-none tracking-[-0.035em] text-white">Mynd</div>
      </div>
      <span class="ml-auto rounded-full border border-side-border bg-side-hover px-2 py-1 font-headline text-micro font-medium leading-none tabular-nums text-side-muted rail:hidden">v{{ ui.serverInfo?.version || '—' }}</span>
    </div>
    <OrgIdentity />

    <!-- Nav -->
    <nav class="flex flex-col gap-0.5 px-3 py-2 rail:px-2.5">
      <button
        v-for="it in NAV_ITEMS"
        :key="it.id"
        type="button"
        :aria-current="ui.activeView === it.id ? 'page' : undefined"
        class="group relative flex w-full items-center gap-3 rounded-[4px] px-3 py-2.5 text-left font-body text-sm font-medium transition-colors duration-150 focus-visible:-outline-offset-2 rail:justify-center rail:gap-0 rail:px-0"
        :class="ui.activeView === it.id
          ? 'bg-side-active text-white before:absolute before:-left-3 before:top-1/2 before:h-5 before:w-[3px] before:-translate-y-1/2 before:rounded-r-[2px] before:bg-accent before:content-[\'\'] rail:before:-left-2.5'
          : 'text-side-muted hover:bg-side-hover hover:text-side-fg'"
        @click="ui.requestActiveView(it.id)"
        @keydown.esc="hiddenTip = it.id"
        @blur="hiddenTip = null"
        @mouseenter="hiddenTip = null"
      >
        <span class="material-symbols-outlined text-[21px]!" aria-hidden="true">{{ it.icon }}</span>
        <span :class="tipClass(it.id)">{{ it.label }}</span>
        <span
          v-if="navBadgeCount(it.id) > 0"
          class="ml-auto flex h-5 min-w-[20px] items-center justify-center rounded-full bg-gold px-1.5 font-headline text-micro font-semibold tabular-nums text-side dark:bg-gold-dark rail:absolute rail:top-[3px] rail:right-1.5 rail:ml-0 rail:h-4 rail:min-w-4 rail:px-1"
        >{{ navBadgeCount(it.id) }}</span>
      </button>
    </nav>

    <div class="flex-1"></div>

    <button
      v-if="update.available && update.platformSupported"
      type="button"
      class="group relative mx-3 flex items-center gap-3 rounded-[4px] px-3 py-2.5 border border-[color-mix(in_srgb,var(--color-gold-dark)_60%,var(--color-side))] bg-[color-mix(in_srgb,var(--color-gold-dark)_18%,var(--color-side))] text-left font-body text-sm font-medium text-side-fg transition-colors duration-150 hover:border-gold-dark hover:bg-[color-mix(in_srgb,var(--color-gold-dark)_26%,var(--color-side))] hover:text-white rail:mx-2.5 rail:justify-center rail:px-0"
      @click="update.changelogOpen = true"
      @keydown.esc="hiddenTip = 'update'"
      @blur="hiddenTip = null"
      @mouseenter="hiddenTip = null"
    >
      <span class="material-symbols-outlined hidden rail:inline text-[21px]! text-gold-dark" aria-hidden="true">upgrade</span>
      <span :class="['truncate', tipClass('update')]">Update available</span>
      <span class="ml-auto rounded-full bg-gold-dark px-2 py-1 font-headline text-micro font-semibold leading-none tabular-nums text-side transition-colors duration-150 group-hover:bg-[color-mix(in_srgb,var(--color-gold-dark)_70%,#fff)] group-focus-visible:bg-[color-mix(in_srgb,var(--color-gold-dark)_70%,#fff)] rail:hidden">v{{ update.latestVersion }}</span>
    </button>

    <!-- Status footer -->
    <div class="m-3 flex flex-col rounded-[8px] border border-side-border bg-side-raised p-3.5 rail:m-2 rail:items-center rail:px-0 rail:py-3">
      <component :is="Demo" v-if="Demo" />
      <template v-else>
        <!-- rail:self-stretch: the card centers its children, which would shrink this row (and its title's hover target) to the 7px dot. -->
        <div class="flex items-center gap-2 rail:justify-center rail:self-stretch" :title="connectionTitle">
          <span
            class="h-[7px] w-[7px] shrink-0 rounded-full"
            :class="connected ? 'bg-ok-dot shadow-[0_0_0_3px_rgba(95,184,122,0.18)]' : 'bg-err-dot'"
          ></span>
          <span class="font-headline text-ui font-semibold text-side-fg rail:sr-only">{{ connected ? 'Connected' : 'Disconnected' }}</span>
          <span v-if="connected && syncStatusText" class="ml-auto text-micro rail:sr-only" :class="syncWarn ? 'text-gold-dark' : 'text-side-muted'">{{ syncStatusText }}</span>
        </div>
        <div class="ml-[15px] mt-1 font-headline text-caption tabular-nums text-side-muted rail:hidden">{{ serverAddress }}</div>
        <div v-if="orgSyncStatusText" data-testid="org-sync-line" class="mt-1.5 flex items-center gap-[7px] text-caption rail:hidden" :class="[orgSyncWarn ? 'text-gold-dark' : 'text-side-muted', orgSyncDot ? '' : 'ml-[15px]']"><span v-if="orgSyncDot" data-testid="org-sync-dot" class="h-[7px] w-[7px] shrink-0 rounded-full" :class="orgSyncDot"></span>{{ orgSyncStatusText }}</div>
      </template>

      <div class="mt-3.5 grid grid-cols-2 gap-px overflow-hidden rounded-[4px] bg-side-border rail:hidden">
        <button
          type="button"
          class="flex flex-col gap-1 bg-side px-2.5 py-[9px] text-left transition-colors duration-150 hover:bg-side-hover"
          @click="ui.requestActiveView('memories')"
        >
          <span class="font-headline text-micro font-semibold uppercase leading-none tracking-[0.18em] text-side-muted">Memories</span>
          <span class="font-headline text-lg font-bold leading-none tracking-[-0.02em] tabular-nums text-white">{{ memoryCount }}</span>
        </button>
        <div class="flex flex-col gap-1 bg-side px-2.5 py-[9px]">
          <span class="font-headline text-micro font-semibold uppercase leading-none tracking-[0.18em] text-side-muted">Conflicts</span>
          <span
            class="font-headline text-lg font-bold leading-none tracking-[-0.02em] tabular-nums"
            :class="conflictCount > 0 ? 'text-gold-dark' : 'text-white'"
          >{{ conflictCount }}</span>
        </div>
      </div>

      <ThemeSwitcher />
    </div>
  </aside>
</template>
