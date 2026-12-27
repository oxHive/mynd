<script setup>
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { useAuditStore } from '../../stores/audit.js'
import { LIST_LIMIT, useMemoriesStore } from '../../stores/memories.js'
import { useUiStore } from '../../stores/ui.js'
import { dialogOpen } from '../../lib/overlays.js'
import EmbedDemoLink from '../../hosted/EmbedDemoLink.vue'
import FilterMenu from './FilterMenu.vue'

const audit = useAuditStore()
const memories = useMemoriesStore()
const ui = useUiStore()

const embed = __HOSTED__ && ui.embed // the landing page's embed (MYND-028)
const DemoLink = __HOSTED__ ? EmbedDemoLink : null // see AppSidebar.vue

const VIEWS = [
  { id: 'graph', label: 'Graph', icon: 'graph_3' },
  { id: 'list', label: 'List', icon: 'view_agenda' },
  { id: 'tree', label: 'Tree', icon: 'account_tree' },
]
const viewSwitch = ref(null)
const searchEl = ref(null)

function focusView() {
  viewSwitch.value.querySelector('[aria-pressed="true"]').focus()
}
defineExpose({ focusView })

// On the press, not the release: that can be of a press that moved the focus here.
function openBestMatch(e) {
  if (e.isComposing || e.repeat) return
  const q = memories.searchQuery.trim().toLowerCase()
  if (!q) return
  const match = memories.filtered.find(m => m.title.toLowerCase().includes(q)) ?? memories.filtered[0]
  if (match) memories.select(match)
}

function showOtherProjects() {
  memories.projectFilter = null
  searchEl.value.focus() // the link goes away
}

function handleSlash(e) {
  if (e.key !== '/' || e.ctrlKey || e.metaKey || e.altKey) return
  if (ui.activeView !== 'memories' || dialogOpen()) return
  if (['INPUT', 'TEXTAREA'].includes(document.activeElement?.tagName)) return
  e.preventDefault()
  searchEl.value.focus()
}
onMounted(() => window.addEventListener('keydown', handleSlash))
onBeforeUnmount(() => window.removeEventListener('keydown', handleSlash))
</script>

<template>
  <!-- @container: FilterMenu.vue asks for its width. Raised, so the menu shows over what is below. -->
  <div class="@container relative z-40 flex shrink-0 flex-wrap items-center gap-x-3 gap-y-[9px] border-b border-line bg-panel px-4 py-[11px]">
    <div ref="viewSwitch" class="flex gap-0.5 rounded-lg border border-line p-0.5" role="group" aria-label="Show memories as">
      <button
        v-for="v in VIEWS" :key="v.id" type="button"
        class="inline-flex items-center gap-1.5 rounded px-[11px] py-1.5 text-ui font-semibold leading-none"
        :class="ui.memoriesView === v.id ? 'bg-accent-tint text-accent forced-colors:bg-[color:Highlight] forced-colors:text-[color:HighlightText]' : 'text-fg-muted hover:bg-chip hover:text-fg'"
        :aria-pressed="ui.memoriesView === v.id" @click="ui.memoriesView = v.id"
      ><span class="material-symbols-outlined text-[17px]!" aria-hidden="true">{{ v.icon }}</span>{{ v.label }}</button>
    </div>

    <div class="relative min-w-0 max-w-[260px] flex-[1_1_150px]" :class="embed && 'max-[640px]:order-1 max-[640px]:max-w-none max-[640px]:basis-full'">
      <span class="material-symbols-outlined pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-[15px]! text-fg-faint" aria-hidden="true">search</span>
      <input ref="searchEl" v-model="memories.searchQuery" class="hm-input pl-7" placeholder="Search memories…  ( / )" aria-label="Search memories"
        @keydown.enter="openBestMatch" />
    </div>

    <FilterMenu />

    <span class="whitespace-nowrap text-caption" role="status" :class="memories.searchError ? 'text-danger' : ['text-fg-muted', embed && 'max-[640px]:hidden']">
      <template v-if="memories.searchError">{{ memories.searchError }}</template>
      <template v-else-if="memories.filtering">{{ memories.filtered.length }} of {{ memories.all.length }}<span v-if="memories.listCut" class="whitespace-normal"> · only the newest {{ LIST_LIMIT.toLocaleString('en') }} searched</span></template>
      <template v-else>{{ memories.all.length }} {{ memories.all.length === 1 ? 'memory' : 'memories' }}</template>
    </span>
    <button v-if="memories.elsewhere" type="button" class="whitespace-nowrap text-caption font-semibold text-accent underline" @click="showOtherProjects">
      {{ memories.elsewhere }} more in other projects
    </button>

    <component :is="DemoLink" v-if="embed" />
    <div v-else class="ml-auto flex items-center gap-2">
      <button type="button" class="hm-btn hm-btn-sm hm-btn-default" @click="audit.openPanel()">
        <span class="material-symbols-outlined text-[15px]!" aria-hidden="true">auto_awesome</span>
        {{ audit.phase === 'auditing' ? 'auditing…' : 'audit' }}
      </button>
      <button type="button" class="hm-btn hm-btn-sm hm-btn-primary" title="New memory" @click="memories.startNew()">
        <span class="material-symbols-outlined text-[16px]!" aria-hidden="true">add</span>
        New
        <span v-if="memories.hasNewDraft && !memories.creatingNew" class="rounded-sm bg-gold-soft px-1 py-0.5 text-micro text-gold">DRAFT</span>
      </button>
    </div>
  </div>
</template>
