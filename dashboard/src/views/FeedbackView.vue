<script setup>
import { nextTick } from 'vue'
import { useFeedbackStore } from '../stores/feedback.js'
import ConflictCard from '../components/feedback/ConflictCard.vue'
import FeedbackCard from '../components/feedback/FeedbackCard.vue'
import EmptyState from '../components/shared/EmptyState.vue'

const fb = useFeedbackStore()
const TABS = ['conflicts', 'feedback']

// Tablist pattern: Left/Right move to the previous/next tab, wrapping.
async function onTabKey(e) {
  // Modified arrows (Alt+Left is browser Back) aren't ours.
  if ((e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') || e.altKey || e.ctrlKey || e.metaKey) return
  e.preventDefault()
  const next = TABS[(TABS.indexOf(fb.activeTab) + (e.key === 'ArrowRight' ? 1 : TABS.length - 1)) % TABS.length]
  fb.activeTab = next
  await nextTick()
  document.getElementById('fbtab-' + next)?.focus()
}
</script>

<template>
  <div class="flex flex-col flex-1 overflow-hidden">

    <!-- Tabs -->
    <div class="flex px-5 pt-4" role="tablist" aria-label="Feedback sections" @keydown="onTabKey"
      style="border-bottom:0.5px solid var(--hm-border-subtle); background:var(--hm-bg-surface)">
      <button
        v-for="tab in TABS" :key="tab"
        type="button" role="tab" :id="'fbtab-' + tab"
        :aria-selected="fb.activeTab === tab" aria-controls="fbpanel"
        :tabindex="fb.activeTab === tab ? 0 : -1"
        @click="fb.activeTab = tab"
        class="px-3 pb-2.5 font-mono capitalize"
        :style="fb.activeTab===tab
          ? 'font-size:var(--fs-caption); color:var(--hm-text-primary); border-bottom:2px solid var(--hm-personal); cursor:pointer'
          : 'font-size:var(--fs-caption); color:var(--hm-text-tertiary); border-bottom:2px solid transparent; cursor:pointer'">
        {{ tab }}
        <span v-if="tab==='conflicts' && fb.conflicts.length" class="ml-1.5 font-mono"
          style="font-size:var(--fs-micro); background:var(--hm-warning-bg); color:var(--hm-warning); padding:1px 5px; border-radius:3px">
          {{ fb.conflicts.length }}
        </span>
      </button>
    </div>

    <!-- Content -->
    <div id="fbpanel" role="tabpanel" :aria-labelledby="'fbtab-' + fb.activeTab" class="flex-1 overflow-y-auto px-6 py-5">
      <template v-if="fb.activeTab === 'conflicts'">
        <EmptyState v-if="!fb.conflicts.length" message="No conflicts."
          hint="Conflicts appear when a sync overwrites a local edit." />
        <ConflictCard v-for="c in fb.conflicts" :key="c.id" :conflict="c" />
      </template>
      <template v-else>
        <EmptyState v-if="!fb.feedbackItems.length" message="No open feedback."
          hint="Flag a memory with /memory-flag <id> to queue it here." />
        <FeedbackCard v-for="item in fb.feedbackItems" :key="item.id" :item="item" />
      </template>
    </div>
  </div>
</template>
