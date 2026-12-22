<script setup>
import { ref, computed, watch, nextTick, onMounted, onBeforeUnmount } from 'vue'
import Modal from '../shared/Modal.vue'
import MarkdownContent from '../shared/MarkdownContent.vue'
import { useUpdateStore } from '../../stores/update.js'
import { getStatus } from '../../api/memories.js'

const update = useUpdateStore()
const emit = defineEmits(['close'])

const titleRef = ref(null)
const elapsed = ref(0)
const timedOut = ref(false)
const UPDATE_TIMEOUT_SECONDS = 180

let elapsedTimer = null
let pollTimer = null
let versionBeforeUpdate = null

const isUpdating = computed(() => update.status === 'updating')
const copied = ref(false)

async function copyCommand() {
  try {
    await navigator.clipboard.writeText(update.manualCommand)
    copied.value = true
    setTimeout(() => { copied.value = false }, 1500)
  } catch {
    // clipboard unavailable (insecure context) — the command is selectable
  }
}

const title = computed(() => isUpdating.value
  ? `Updating to v${update.latestVersion}…`
  : `Update available: v${update.latestVersion}`)

// Another window can start the update too, so follow the status, not this dialog's button.
watch(isUpdating, async (updating) => {
  if (updating) trackUpdate()
  else stopTracking()
  // The button that had focus is gone once the content switches.
  await nextTick()
  titleRef.value?.focus()
})

function trackUpdate() {
  timedOut.value = false
  elapsed.value = 0
  versionBeforeUpdate = update.currentVersion
  startElapsedTimer()
  startVersionPoll()
}
function stopTracking() {
  stopElapsedTimer()
  stopVersionPoll()
}

function startElapsedTimer() {
  stopElapsedTimer()
  elapsedTimer = setInterval(() => {
    if (!update.updateStartedAt) return
    elapsed.value = Math.max(0, Math.floor(Date.now() / 1000 - update.updateStartedAt))
    if (elapsed.value > UPDATE_TIMEOUT_SECONDS) timedOut.value = true
  }, 1000)
}
function stopElapsedTimer() {
  if (elapsedTimer) clearInterval(elapsedTimer)
  elapsedTimer = null
}

function startVersionPoll() {
  stopVersionPoll()
  pollTimer = setInterval(async () => {
    try {
      const data = await getStatus()
      const version = (data.info ?? data)?.version
      if (version && versionBeforeUpdate && version !== versionBeforeUpdate) {
        window.location.reload()
      }
    } catch {
      // server is between the old process exiting and the new one rebinding
      // the port — expected mid-restart, just keep polling
    }
  }, 2000)
}
function stopVersionPoll() {
  if (pollTimer) clearInterval(pollTimer)
  pollTimer = null
}

function onReloadClick() {
  window.location.reload()
}

onMounted(() => { if (isUpdating.value) trackUpdate() })
onBeforeUnmount(stopTracking)
</script>

<template>
  <Modal :label="title" :width="isUpdating ? 440 : 820" :tall="!isUpdating" :persistent="isUpdating" @close="emit('close')">
    <h3 ref="titleRef" tabindex="-1" autofocus class="mb-1 shrink-0 font-headline text-title font-bold tracking-[-0.025em] text-fg-strong outline-none">{{ title }}</h3>

    <template v-if="!isUpdating">
      <p class="mb-4 shrink-0 text-caption text-fg-muted">Current version: v{{ update.currentVersion }}</p>

      <div v-if="update.status === 'failed'" role="alert"
        class="mb-4 flex shrink-0 items-start gap-[7px] rounded-lg bg-danger-soft px-2.5 py-2 text-caption text-danger">
        <span class="material-symbols-outlined text-[16px]!" aria-hidden="true">error</span>
        <span class="min-w-0 [overflow-wrap:anywhere]">{{ update.error }}</span>
      </div>

      <div tabindex="0" role="region" aria-label="Release notes" class="release-notes mb-5 min-h-0 flex-1 overflow-y-auto pr-1">
        <MarkdownContent :text="update.releaseNotesMd" />
      </div>

      <div v-if="update.manualCommand" class="mb-5 shrink-0">
        <p class="mb-2 text-caption text-fg-muted">This install can't be upgraded from the dashboard. Run:</p>
        <div class="flex items-center gap-2 rounded-lg border border-line bg-chip p-2">
          <code class="flex-1 select-all font-mono text-caption text-fg-strong [overflow-wrap:anywhere]">{{ update.manualCommand }}</code>
          <button type="button" class="hm-btn hm-btn-default hm-btn-sm" @click="copyCommand">{{ copied ? 'Copied' : 'Copy' }}</button>
        </div>
      </div>

      <div class="flex shrink-0 justify-end gap-2.5">
        <button v-if="update.manualCommand" type="button" class="hm-btn hm-btn-primary" @click="emit('close')">Close</button>
        <template v-else>
          <button type="button" class="hm-btn hm-btn-default" @click="emit('close')">Later</button>
          <button type="button" class="hm-btn hm-btn-primary" @click="update.startUpdate()">
            {{ update.status === 'failed' ? 'Retry update' : 'Update' }}
          </button>
        </template>
      </div>
    </template>

    <div v-else-if="!timedOut" class="flex flex-col items-center gap-3 py-6">
      <div class="hm-spinner" aria-hidden="true"></div>
      <p class="text-body text-fg">Elapsed: {{ elapsed }}s</p>
      <p class="text-center text-caption text-fg-muted">
        The server is restarting itself. This page will reload automatically.
      </p>
    </div>

    <div v-else class="py-4">
      <p class="mb-4 text-body text-fg-muted">
        Update is taking longer than expected (over {{ UPDATE_TIMEOUT_SECONDS }}s).
        Check the server logs, or reload to check its current state.
      </p>
      <div class="flex justify-end">
        <button type="button" class="hm-btn hm-btn-primary" @click="onReloadClick">Reload page</button>
      </div>
    </div>
  </Modal>
</template>

<style scoped>
/* Larger than MarkdownContent's own sizes, which suit the narrow memory panes. */
.release-notes :deep(.hm-markdown) { font-size: var(--fs-body); }
.release-notes :deep(.hm-markdown code) { font-size: var(--fs-caption); }
.hm-spinner {
  width: 28px;
  height: 28px;
  border-radius: 50%;
  border: 3px solid var(--hm-border-default);
  border-top-color: var(--hm-accent);
  animation: hm-spin 0.8s linear infinite;
}
@keyframes hm-spin {
  to { transform: rotate(360deg); }
}
</style>
