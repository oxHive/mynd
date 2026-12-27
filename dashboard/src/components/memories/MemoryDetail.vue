<script setup>
import { ref, computed, nextTick, onMounted, onBeforeUnmount, watch } from 'vue'
import { useMemoriesStore } from '../../stores/memories.js'
import { useUiStore } from '../../stores/ui.js'
import { useAuditStore } from '../../stores/audit.js'
import { useTreesStore } from '../../stores/trees.js'
import ConnectionList from './ConnectionList.vue'
import LayerBadge from '../shared/LayerBadge.vue'
import TagInput from '../shared/TagInput.vue'
import DeleteConfirmModal from './DeleteConfirmModal.vue'
import MarkdownContent from '../shared/MarkdownContent.vue'
import ConfirmModal from '../shared/ConfirmModal.vue'
import CopyButton from '../shared/CopyButton.vue'
import CopyIdButton from '../shared/CopyIdButton.vue'
import EmbedHideButton from '../../hosted/EmbedHideButton.vue'
import { fmtDate, slugify } from '../../lib/format.js'
import { createFeedback } from '../../api/feedback.js'
import { countTokens } from '../../api/memories.js'
import { caretCoords } from '../../lib/caret.js'
import { projectOf } from '../../lib/filter.js'
import { pathTo } from '../../lib/tree.js'
import { dialogOpen, useMenuEscape } from '../../lib/overlays.js'

const props = defineProps({ covering: Boolean }) // on top of the graph, list or tree
const emit = defineEmits(['close', 'hide'])
const audit = useAuditStore()
const memories = useMemoriesStore()
const ui = useUiStore()
const trees = useTreesStore()

const showDeleteModal = ref(false)
const showResetModal = ref(false)
const flagOpen = ref(false)
const contentView = ref('markdown') // 'markdown' | 'raw'

// New memories start in Raw view — there's no saved markdown to preview yet.
watch(() => memories.creatingNew, (isNew) => {
  if (isNew) contentView.value = 'raw'
})
// Not in the watcher: New also brings back a new memory that is open behind the audit panel.
memories.$onAction(({ name, after }) => {
  if (name === 'startNew') after(() => nextTick(() => titleEl.value?.focus()))
})

// The part that scrolls: focused, it takes Space and the arrow keys.
const bodyEl = ref(null)
const focus = () => bodyEl.value?.focus()
const focusSuggestion = () => bodyEl.value?.querySelector('[data-accept]')?.focus()
const embed = __HOSTED__ && ui.embed // only there the details can be hidden (MYND-028)
const HideButton = __HOSTED__ ? EmbedHideButton : null // see AppSidebar.vue
const hideBtn = ref(null)
const focusHide = () => hideBtn.value?.$el.focus()
defineExpose({ focus, focusSuggestion, focusHide })
watch(() => memories.selected?.id, () => { if (bodyEl.value) bodyEl.value.scrollTop = 0 })

const closeBtn = ref(null)

// Where the memory is filed: its project, then the indexes down to it once the tree is there.
const project = computed(() => projectOf(memories.selected?.tags))
const treeLayer = computed(() => (memories.selected?.layer === 'org' ? 'org' : 'workspace'))
watch([project, treeLayer, () => memories.all, () => ui.activeView], () => {
  if (project.value && ui.activeView === 'memories') trees.load(project.value, treeLayer.value)
}, { immediate: true })
const path = computed(() => {
  if (!project.value) return []
  const outline = trees.get(project.value, treeLayer.value)?.outline
  return [project.value, ...(outline ? pathTo(outline, memories.selected.id).map(i => i.title) : [])]
})
function showInTree() {
  const { id } = memories.selected
  memories.reveal(id)
  ui.memoriesView = 'tree'
  ui.treeTarget = id
  if (props.covering) emit('close')
}

// The title wraps, but holds no line breaks.
function onTitleInput(e) {
  const { value, selectionStart } = e.target
  if (value.includes('\n')) {
    const oneLine = text => text.replace(/^\s*\n\s*|\s*\n\s*$/g, '').replace(/\s*\n\s*/g, ' ')
    e.target.value = oneLine(value)
    const caret = oneLine(value.slice(0, selectionStart)).length
    e.target.setSelectionRange(caret, caret)
  }
  memories.draft.title = e.target.value
}

// Downloading only makes sense for a memory that's actually saved on the
// server with no unsaved edits in flight — a new/unsaved draft has nothing
// durable to export yet.
const canDownload = computed(() => !!memories.selected && !memories.creatingNew && !memories.dirty)

function downloadMarkdown() {
  if (!canDownload.value) return
  const mem = memories.selected
  const blob = new Blob([mem.content], { type: 'text/markdown;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = `${slugify(mem.title) || mem.id}.md`
  document.body.appendChild(a)
  a.click()
  a.remove()
  URL.revokeObjectURL(url)
}

// Live token count while editing — debounced so we're not hitting the API
// on every keystroke, but still feels live. Best-effort: a failed count
// request just leaves the last-known count stale, it's not on the save path.
const tokenCount = ref(0)
const maxContentTokens = ref(null)
const tokenOverLimit = computed(() => maxContentTokens.value != null && tokenCount.value > maxContentTokens.value)
let tokenDebounceTimer = null

async function refreshTokenCount() {
  if (!memories.draft) return
  try {
    const res = await countTokens({ title: memories.draft.title || '', content: memories.draft.content || '' })
    tokenCount.value = res.tokens
    maxContentTokens.value = res.max_content_tokens
  } catch {
    // best-effort — leave the last known count displayed
  }
}

watch(
  () => [memories.draft?.title, memories.draft?.content],
  () => {
    clearTimeout(tokenDebounceTimer)
    tokenDebounceTimer = setTimeout(refreshTokenCount, 300)
  },
  { immediate: true },
)

onBeforeUnmount(() => clearTimeout(tokenDebounceTimer))

const titleEl = ref(null)
const contentEl = ref(null)
const mention = ref(null) // { start, query, top, left } | null
const mentionIndex = ref(0)
const mentionStage = ref('search') // 'search' | 'kind'
const kindIndex = ref(0)
const pendingTarget = ref(null)
const KIND_OPTIONS = ['sibling', 'parent', 'child']

const mentionResults = computed(() => {
  if (!mention.value) return []
  const q = mention.value.query.toLowerCase()
  return memories.all
    .filter(m => m.id !== memories.selected?.id && !m.deleted && m.title.toLowerCase().includes(q))
    .slice(0, 8)
})

function detectMention(ta) {
  const before = ta.value.slice(0, ta.selectionStart)
  const at = before.lastIndexOf('@')
  if (at === -1) { mention.value = null; return }
  const prev = at === 0 ? ' ' : before[at - 1]
  const query = before.slice(at + 1)
  if (!/\s/.test(prev) || /\s/.test(query) || query.length > 40) {
    mention.value = null
    return
  }
  const { top, left } = caretCoords(ta, at)
  mention.value = { start: at, query, top: top + 22, left }
  mentionIndex.value = 0
  mentionStage.value = 'search'
}

function onContentInput(e) {
  memories.draft.content = e.target.value
  detectMention(e.target)
}

function onContentKeydown(e) {
  if (!mention.value) return
  if (mentionStage.value === 'kind') {
    if (e.key === 'ArrowDown' || e.key === 'ArrowRight') {
      e.preventDefault()
      kindIndex.value = (kindIndex.value + 1) % KIND_OPTIONS.length
    } else if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') {
      e.preventDefault()
      kindIndex.value = (kindIndex.value - 1 + KIND_OPTIONS.length) % KIND_OPTIONS.length
    } else if (e.key === 'Enter') {
      e.preventDefault()
      insertMention(pendingTarget.value, KIND_OPTIONS[kindIndex.value])
    } else if (e.key === 'Escape') {
      mention.value = null
    }
    return
  }
  if (!mentionResults.value.length) return
  const n = mentionResults.value.length
  if (e.key === 'ArrowDown') { e.preventDefault(); mentionIndex.value = (mentionIndex.value + 1) % n }
  else if (e.key === 'ArrowUp') { e.preventDefault(); mentionIndex.value = (mentionIndex.value - 1 + n) % n }
  else if (e.key === 'Enter') { e.preventDefault(); chooseTarget(mentionResults.value[mentionIndex.value]) }
  else if (e.key === 'Escape') { mention.value = null }
}

function chooseTarget(m) {
  pendingTarget.value = m
  mentionStage.value = 'kind'
  kindIndex.value = 0
}

function insertMention(m, kind) {
  const ta = contentEl.value
  const text = memories.draft.content
  const caret = ta.selectionStart
  // Strip brackets/parens from the link text: the backend's regex is a plain
  // regex (no backslash-escape awareness), so an unescaped `]`/`)` in the title
  // would prematurely terminate the `[phrase](kind:mem_id)` markdown link.
  const safeTitle = m.title.replace(/[[\]()]/g, '')
  const insert = kind === 'sibling' ? `[${safeTitle}](${m.id})` : `[${safeTitle}](${kind}:${m.id})`
  const pos = mention.value.start + insert.length
  memories.draft.content = text.slice(0, mention.value.start) + insert + text.slice(caret)
  mention.value = null
  mentionStage.value = 'search'
  nextTick(() => { ta.focus(); ta.setSelectionRange(pos, pos) })
}

function goToMemory(id) {
  const target = memories.all.find(m => m.id === id)
  if (target) memories.select(target)
}

const flagBtn = ref(null)
// The menu unmounts on close; give focus back to its trigger so it isn't dropped.
function closeFlag() {
  flagOpen.value = false
  flagBtn.value?.focus()
}
useMenuEscape(flagOpen, closeFlag)
watch([() => memories.selected?.id, () => audit.panelOpen], () => { flagOpen.value = false })

async function flag(signal) {
  closeFlag()
  await createFeedback({ memory_id: memories.selected.id, signal })
  ui.showToast(`Flagged as ${signal}`)
}

// The pressed button may be gone or disabled now, which drops the focus (the browser may still have to).
async function keepFocus(from) {
  await nextTick()
  const at = document.activeElement
  if (at !== document.body && !at.disabled) return
  if (from?.isConnected && !from.disabled) from.focus()
  else focus()
}

async function handleSave() {
  const wasNew = memories.creatingNew || !!memories.selected?.deleted
  const from = document.activeElement
  try {
    const saved = await memories.save()
    if (saved) ui.showToast(wasNew ? 'Memory created' : 'Changes saved')
  } catch {
    ui.showToast(wasNew ? 'Could not create the memory' : 'Could not save the changes')
  }
  keepFocus(from)
}

function handleCancelNew() {
  memories.cancelNew()
}

async function handleDelete() {
  const id = memories.selected.id
  showDeleteModal.value = false
  await memories.remove(id)
  ui.showToast('Memory deleted')
}

function handleReset() {
  showResetModal.value = false
  memories.resetDraft()
  ui.showToast('Changes reset')
  keepFocus()
}

function handleKeydown(e) {
  if ((e.ctrlKey || e.metaKey) && e.key === 's') {
    e.preventDefault()
    // Not while an edit is out of sight, or a dialog asks about it.
    if (memories.saving || dialogOpen() || ui.activeView !== 'memories' || audit.panelOpen) return
    if (memories.creatingNew ? memories.canSaveNew : memories.selected && memories.dirty) handleSave()
  }
}

onMounted(() => window.addEventListener('keydown', handleKeydown))
onBeforeUnmount(() => window.removeEventListener('keydown', handleKeydown))
</script>

<template>
  <div role="region" :aria-label="memories.creatingNew ? 'New memory' : 'Memory details'" tabindex="-1"
    class="details outline-none" :class="{ 'details--half': ui.detailsWide }">
    <template v-if="memories.selected || memories.creatingNew">
      <!-- Bar -->
      <div data-testid="details-bar" class="flex h-[52px] shrink-0 items-center gap-1 border-b border-line px-[18px]">
        <button type="button" class="details__width hm-iconbtn -ml-2 mr-1"
          :title="ui.detailsWide ? 'Make details narrower' : 'Back to half and half'"
          :aria-label="ui.detailsWide ? 'Make details narrower' : 'Back to half and half'"
          @click="ui.detailsWide = !ui.detailsWide">
          <span class="material-symbols-outlined" aria-hidden="true">vertical_split</span>
        </button>
        <button v-if="memories.previous" type="button" class="hm-iconbtn mr-1" :title="`Back to ${memories.previous.title}`"
          :aria-label="`Back to ${memories.previous.title}`" @click="memories.goBack()">
          <span class="material-symbols-outlined" aria-hidden="true">arrow_back</span>
        </button>
        <span class="truncate text-caption text-fg-faint">{{ memories.creatingNew ? 'New memory, not saved yet' : memories.selected.id }}</span>
        <CopyIdButton v-if="memories.selected" :id="memories.selected.id" />
        <div class="ml-auto flex shrink-0 gap-1">
          <template v-if="memories.selected">
            <button type="button" class="hm-iconbtn" aria-label="Download as Markdown"
              :disabled="!canDownload"
              :title="memories.dirty ? 'Save changes before downloading' : 'Download as Markdown'"
              @click="downloadMarkdown">
              <span class="material-symbols-outlined" aria-hidden="true">download</span>
            </button>
            <div class="relative">
              <button ref="flagBtn" type="button" class="hm-iconbtn" title="Flag for review" aria-label="Flag for review"
                :aria-expanded="flagOpen" :disabled="memories.selected.deleted"
                @click="flagOpen = !flagOpen">
                <span class="material-symbols-outlined" aria-hidden="true">flag</span>
              </button>
              <div v-if="flagOpen" class="fixed inset-0" style="z-index:9" @click="flagOpen = false"></div>
              <div v-if="flagOpen" class="absolute right-0 mt-1 rounded-md py-1"
                style="background:var(--hm-bg-overlay); border:0.5px solid var(--hm-border-default); z-index:10; min-width:110px">
                <button v-for="r in ['incorrect','outdated','duplicate','other']" :key="r"
                  class="flag-option block w-full text-left px-3 py-1.5"
                  @click="flag(r)">{{ r }}</button>
              </div>
            </div>
            <button type="button" class="hm-iconbtn hm-iconbtn-danger" title="Delete memory" aria-label="Delete memory" @click="showDeleteModal = true">
              <span class="material-symbols-outlined" aria-hidden="true">delete</span>
            </button>
          </template>
          <component :is="HideButton" v-if="embed && memories.selected" ref="hideBtn" @click="$emit('hide')" />
          <button ref="closeBtn" type="button" class="hm-iconbtn"
            :title="memories.creatingNew ? 'Close and keep the draft' : 'Close details'"
            :aria-label="memories.creatingNew ? 'Close and keep the draft' : 'Close details'"
            @click="$emit('close')">
            <span class="material-symbols-outlined" aria-hidden="true">close</span>
          </button>
        </div>
      </div>

      <!-- Conflict: updated elsewhere while this draft was open -->
      <div v-if="memories.conflict" class="conflict-banner">
        <p class="conflict-banner__title">This memory was updated elsewhere while you were editing.</p>
        <p class="conflict-banner__body">
          Someone (or an agent) saved a different version of "{{ memories.conflict.title }}" while your changes here were unsaved. Choose which version to keep.
        </p>
        <div class="flex items-center gap-2 mt-2">
          <button class="hm-btn hm-btn-primary hm-btn-sm" @click="memories.resolveConflictLoadLatest(); keepFocus()">
            Load latest version
          </button>
          <button class="hm-btn hm-btn-default hm-btn-sm" @click="memories.resolveConflictKeepMine(); keepFocus()">
            Keep my draft
          </button>
        </div>
      </div>

      <div v-else-if="memories.selected?.deleted" class="conflict-banner">
        <p class="conflict-banner__title">This memory was deleted elsewhere while you were editing.</p>
        <p class="conflict-banner__body">Your edit is kept. Save it as a new memory, or reset to let it go.</p>
      </div>

      <!-- Body -->
      <div ref="bodyEl" data-testid="details-body" tabindex="-1" class="flex-1 overflow-y-auto px-6 py-5 outline-none">
        <button v-if="path.length" type="button" class="mb-2.5 flex flex-wrap items-center gap-x-0.5 text-left text-caption text-fg-muted hover:text-accent"
          title="Show in the tree" :aria-label="`Show in the tree: ${path.join(', ')}`" @click="showInTree">
          <template v-for="(place, i) in path" :key="i">
            <span v-if="i" class="material-symbols-outlined text-[14px]!" aria-hidden="true">chevron_right</span>
            <span class="wrap-anywhere">{{ place }}</span>
          </template>
        </button>

        <!-- Title -->
        <label class="sr-only" for="mem-title">Title</label>
        <div class="mem-title" :data-text="memories.draft?.title || 'Untitled memory'">
          <textarea
            id="mem-title"
            ref="titleEl"
            rows="1"
            placeholder="Untitled memory"
            :value="memories.draft?.title"
            @input="onTitleInput"
            @keydown.enter.prevent
          ></textarea>
        </div>
        <div v-if="memories.selected" class="mt-4 flex items-center gap-2 text-caption text-fg-muted">
          <LayerBadge :layer="memories.selected.layer" />
          {{ memories.selected.deleted ? 'deleted' : `updated ${fmtDate(memories.selected.updated_at)}` }}
        </div>

        <!-- Content -->
        <div class="mt-6 mb-1.5 flex items-center justify-between">
          <label class="hm-label" style="margin-bottom:0" for="mem-content">CONTENT</label>
          <div class="flex items-center gap-3">
            <span v-if="maxContentTokens != null" class="font-mono"
              :title="tokenOverLimit ? 'Exceeds max_content_tokens — split into an index memory plus fragments before saving' : 'Title + content token count'"
              :style="`font-size:var(--fs-micro); color:${tokenOverLimit ? 'var(--hm-danger)' : 'var(--hm-text-tertiary)'}`">
              {{ tokenCount }}/{{ maxContentTokens }}
            </span>
            <div class="content-toggle" role="group" aria-label="Content view">
              <button type="button" :aria-pressed="contentView === 'markdown'"
                class="content-toggle__btn" :class="{ 'content-toggle__btn--active': contentView === 'markdown' }"
                @click="contentView = 'markdown'">Markdown</button>
              <button type="button" :aria-pressed="contentView === 'raw'"
                class="content-toggle__btn" :class="{ 'content-toggle__btn--active': contentView === 'raw' }"
                @click="contentView = 'raw'">Raw</button>
            </div>
          </div>
        </div>
        <div v-if="contentView === 'raw'" class="relative mb-6">
          <textarea
            id="mem-content"
            ref="contentEl"
            class="hm-input resize-none w-full"
            style="height:40vh; min-height:160px; padding:10px 12px; font-family:var(--hm-font-code); font-size:var(--fs-caption); line-height:1.6; background:var(--hm-mono-bg)"
            :value="memories.draft?.content"
            @input="onContentInput"
            @keydown="onContentKeydown"
            @blur="mention = null; mentionStage = 'search'"
          ></textarea>
          <div v-if="mention && mentionStage === 'search' && mentionResults.length" class="mention-menu"
            :style="{ top: mention.top + 'px', left: mention.left + 'px' }">
            <button v-for="(m, i) in mentionResults" :key="m.id" type="button"
              class="mention-menu__item" :class="{ 'mention-menu__item--active': i === mentionIndex }"
              @mousedown.prevent="chooseTarget(m)">
              {{ m.title }}
            </button>
          </div>
          <div v-if="mention && mentionStage === 'kind'" class="mention-menu"
            :style="{ top: mention.top + 'px', left: mention.left + 'px' }">
            <button v-for="(opt, i) in KIND_OPTIONS" :key="opt" type="button"
              class="mention-menu__item" :class="{ 'mention-menu__item--active': i === kindIndex }"
              @mousedown.prevent="insertMention(pendingTarget, opt)">
              {{ opt }}
            </button>
          </div>
        </div>
        <div v-else id="mem-content" class="mb-6">
          <MarkdownContent :text="memories.draft?.content" @navigate="goToMemory" />
        </div>

        <ConnectionList v-if="memories.selected" :id="memories.selected.id" @done="closeBtn.focus()" />

        <!-- Tags -->
        <label class="hm-label" id="mem-tags-label">TAGS</label>
        <div class="mb-6" aria-labelledby="mem-tags-label">
          <TagInput
            :model-value="memories.draft?.tags ?? []"
            @update:model-value="memories.draft.tags = $event" />
        </div>

        <!-- Layer: only chosen once, at creation -->
        <template v-if="memories.creatingNew">
          <label class="hm-label">LAYER</label>
          <div class="flex gap-1.5 mb-6">
            <button class="hm-btn hm-btn-sm"
              :style="memories.draft.layer==='workspace' ? 'background:var(--hm-workspace-bg); border-color:var(--hm-workspace); color:var(--hm-workspace)' : 'border-color:var(--hm-border-subtle); color:var(--hm-text-secondary)'"
              @click="memories.draft.layer='workspace'">workspace</button>
            <button class="hm-btn hm-btn-sm"
              :style="memories.draft.layer==='personal' ? 'background:var(--hm-personal-bg); border-color:var(--hm-personal); color:var(--hm-personal)' : 'border-color:var(--hm-border-subtle); color:var(--hm-text-secondary)'"
              @click="memories.draft.layer='personal'">personal</button>
            <button class="hm-btn hm-btn-sm"
              :disabled="!ui.orgInfo?.configured"
              :title="ui.orgInfo?.configured ? '' : 'Org layer not configured — set [org_sync] in the global config'"
              :style="memories.draft.layer==='org' ? 'background:var(--hm-org-bg); border-color:var(--hm-org); color:var(--hm-org)' : 'border-color:var(--hm-border-subtle); color:var(--hm-text-secondary)'"
              @click="memories.draft.layer='org'">org</button>
          </div>
        </template>
      </div>

      <!-- Footer -->
      <div class="flex shrink-0 items-center border-t border-line bg-panel px-6 py-3">
        <CopyButton v-if="memories.selected" :command="`/memory-edit ${memories.selected.id}`" label="/memory-edit" />
        <div class="ml-auto flex items-center gap-2">
          <button v-if="memories.creatingNew" class="hm-btn hm-btn-default hm-btn-sm"
            :disabled="memories.saving"
            @click="handleCancelNew">
            Cancel
          </button>
          <button v-else-if="memories.dirty" class="hm-btn hm-btn-default hm-btn-sm"
            :disabled="memories.saving"
            @click="showResetModal = true">
            Reset
          </button>
          <button class="hm-btn hm-btn-primary hm-btn-sm"
            :disabled="(memories.creatingNew ? !memories.canSaveNew : !memories.dirty) || memories.saving || !!memories.conflict"
            :title="memories.conflict ? 'Resolve the conflict above before saving' : 'Ctrl+S'"
            @click="handleSave">
            {{ memories.saving ? (memories.creatingNew ? 'Creating…' : 'Saving…') : (memories.creatingNew ? 'Create' : 'Save') }}
          </button>
        </div>
      </div>
    </template>

    <DeleteConfirmModal
      v-if="showDeleteModal"
      :mem="memories.selected"
      @confirm="handleDelete"
      @cancel="showDeleteModal = false"
    />

    <ConfirmModal
      v-if="showResetModal"
      title="Reset changes?"
      :body="memories.selected?.deleted
        ? 'This memory was deleted elsewhere, so your edit is all that is left of it. This cannot be undone.'
        : 'Unsaved edits to this memory will be discarded and reverted to the last saved version. This cannot be undone.'"
      confirmLabel="Reset"
      :dangerous="true"
      @confirm="handleReset"
      @cancel="showResetModal = false"
    />
  </div>
</template>

<style scoped>
.details {
  display: flex;
  flex-direction: column;
  flex: none;
  min-width: 0;
  /* Never as wide as half: a larger base font size zooms the px and vw, not the %. */
  width: min(clamp(380px, 36vw, 520px), 45%);
  background: var(--bg);
  border-left: 1px solid var(--line-strong);
}

.details--half {
  width: 50%;
}

/* Covers the graph, list or tree until closed (MemoriesView.vue has the same query). */
@media (max-width: 960px) {
  .details {
    position: absolute;
    inset: 0;
    z-index: 30;
    width: auto;
    border-left: 0;
  }

  .details__width {
    display: none;
  }
}

/* The hidden copy of the text gives the field its height. */
.mem-title {
  display: grid;
  margin: -4px -8px;
}

.mem-title::after {
  content: attr(data-text) ' ';
  visibility: hidden;
}

.mem-title::after,
.mem-title textarea {
  grid-area: 1 / 1;
  min-width: 0;
  overflow: hidden;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
  resize: none;
  font-family: var(--hm-font-sans);
  font-size: var(--fs-heading);
  font-weight: 700;
  letter-spacing: -0.02em;
  line-height: 1.3;
  color: var(--hm-text-primary);
  background: transparent;
  border: 0.5px solid transparent;
  border-radius: 6px;
  padding: 4px 8px;
  outline: none;
  transition: border-color 0.1s, background 0.1s;
}

.mem-title textarea::placeholder {
  color: var(--hm-text-tertiary);
  font-weight: 700;
}

.mem-title textarea:hover {
  border-color: var(--hm-border-subtle);
}

.mem-title textarea:focus {
  border-color: var(--hm-accent);
  background: var(--hm-bg-elevated);
}

.flag-option {
  font-size: var(--fs-caption);
  color: var(--hm-text-secondary);
  background: none;
  border: none;
  cursor: pointer;
}

.flag-option:hover,
.flag-option:focus-visible {
  background: var(--hm-bg-elevated);
  color: var(--hm-text-primary);
}

/* Inset: the flag menu is tight. */
.flag-option:focus-visible {
  outline-offset: -2px;
}

.content-toggle {
  display: flex;
  gap: 2px;
  padding: 2px;
  border-radius: 6px;
  background: var(--hm-bg-elevated);
}

.content-toggle__btn {
  font-size: var(--fs-micro);
  font-weight: 500;
  padding: 3px 8px;
  border-radius: 4px;
  border: none;
  background: transparent;
  color: var(--hm-text-tertiary);
  cursor: pointer;
  transition: background 0.1s, color 0.1s;
}

.content-toggle__btn:hover {
  color: var(--hm-text-primary);
}

.content-toggle__btn:focus-visible {
  outline: 2px solid var(--hm-accent);
  outline-offset: -2px;
}

.content-toggle__btn--active {
  background: var(--hm-bg-overlay);
  color: var(--hm-text-primary);
}

.mention-menu {
  position: absolute;
  z-index: 20;
  min-width: 180px;
  max-width: 320px;
  padding: 4px 0;
  border-radius: 6px;
  background: var(--hm-bg-overlay);
  border: 0.5px solid var(--hm-border-default);
  box-shadow: 0 4px 16px rgba(0, 0, 0, 0.25);
}
.mention-menu__item {
  display: block;
  width: 100%;
  text-align: left;
  padding: 5px 10px;
  font-size: var(--fs-caption);
  color: var(--hm-text-secondary);
  background: none;
  border: none;
  cursor: pointer;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.mention-menu__item--active,
.mention-menu__item:hover {
  background: var(--hm-bg-elevated);
  color: var(--hm-text-primary);
}

.conflict-banner {
  margin: 12px 20px 0;
  padding: 12px 14px;
  border-radius: 8px;
  background: var(--hm-warning-bg);
  border: 0.5px solid var(--hm-warning-border);
}

.conflict-banner__title {
  font-size: var(--fs-caption);
  font-weight: 600;
  color: var(--hm-warning);
  margin-bottom: 4px;
}

.conflict-banner__body {
  font-size: var(--fs-micro);
  color: var(--hm-text-secondary);
}
</style>
