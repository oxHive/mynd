<script setup>
import { ref, computed, nextTick, useId } from 'vue'
import { useTagSettingsStore } from '../../stores/tagSettings.js'
import TagChip from './TagChip.vue'
import ConfirmModal from './ConfirmModal.vue'

const props = defineProps({ modelValue: { type: Array, default: () => [] } })
const emit = defineEmits(['update:modelValue'])

const tagSettings = useTagSettingsStore()
const inputValue = ref('')
const showSuggestions = ref(false)
const pendingReplace = ref(null)
const rejectionError = ref('')
const active = ref(-1) // highlighted suggestion; -1 means Enter adds the typed text
const listId = useId()
const root = ref(null)
const addInput = ref(null)

// project:* is the single-value namespace that identifies what the memory
// belongs to — surface it first regardless of storage order, same as MemoryCard.
const displayTags = computed(() => {
  const tags = props.modelValue
  const projectTag = tags.find(t => t.toLowerCase().startsWith('project:'))
  if (!projectTag) return tags
  return [projectTag, ...tags.filter(t => t !== projectTag)]
})

const suggestions = computed(() => {
  const raw = inputValue.value.trim()
  if (!raw) return []
  const colonIdx = raw.indexOf(':')
  if (colonIdx === -1) {
    return Object.keys(tagSettings.namespaces)
      .filter(ns => ns.startsWith(raw.toLowerCase()))
      .map(ns => `${ns}:`)
  }
  const ns = raw.slice(0, colonIdx).toLowerCase()
  const partial = raw.slice(colonIdx + 1).toLowerCase()
  const entry = tagSettings.namespaces[ns]
  if (!entry) return []
  return entry.values
    .filter(v => v.startsWith(partial))
    .map(v => `${ns}:${v}`)
})

const listOpen = computed(() => showSuggestions.value && suggestions.value.length > 0)

// Combobox keys: focus stays in the input while ↑/↓ move the highlight.
function onKey(e) {
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    const n = suggestions.value.length
    if (!n) return
    e.preventDefault()
    const i = listOpen.value ? active.value : -1
    showSuggestions.value = true
    active.value = e.key === 'ArrowDown' ? (i + 1) % n : (i <= 0 ? n - 1 : i - 1)
  } else if (e.key === 'Enter') {
    e.preventDefault()
    commit(listOpen.value && active.value >= 0 ? suggestions.value[active.value] : inputValue.value)
  } else if (e.key === 'Escape') {
    showSuggestions.value = false
    active.value = -1
  }
}

// Enforces "fixed" namespaces client-side too — the backend rejects the
// same case on save, but catching it here gives immediate feedback instead
// of a failed save later.
function rejectionReason(tag) {
  const idx = tag.indexOf(':')
  if (idx === -1) return null
  const ns = tag.slice(0, idx)
  const value = tag.slice(idx + 1)
  const entry = tagSettings.namespaces[ns]
  if (!entry || entry.values_mode !== 'fixed' || !entry.values.length) return null
  if (entry.values.some(v => v.toLowerCase() === value.toLowerCase())) return null
  return `${ns} only allows: ${entry.values.join(', ')}`
}

function commit(rawTag) {
  const tag = rawTag.trim().toLowerCase()
  if (!tag) return
  const reason = rejectionReason(tag)
  if (reason) {
    rejectionError.value = reason
    return
  }
  rejectionError.value = ''
  maybeConfirmAndApply(null, tag)
  inputValue.value = ''
  showSuggestions.value = false
  active.value = -1
}

function handleEdit(oldTag, rawNewTag) {
  const newTag = rawNewTag.trim().toLowerCase()
  if (!newTag || newTag === oldTag) return
  const reason = rejectionReason(newTag)
  if (reason) {
    rejectionError.value = reason
    return
  }
  rejectionError.value = ''
  maybeConfirmAndApply(oldTag, newTag)
}

// oldTag: the tag being replaced (edit) or null (new tag being added).
// Project tags are single-value, so swapping one — via add or edit — always
// needs confirmation; editing a project tag also needs confirmation even
// when the new value isn't itself a project tag, since it changes what
// project the memory belongs to.
function maybeConfirmAndApply(oldTag, newTag) {
  const oldWasProjectTag = oldTag?.toLowerCase().startsWith('project:')
  const conflictingProjectTag = newTag.startsWith('project:')
    ? props.modelValue.find(t => t !== oldTag && t.toLowerCase().startsWith('project:'))
    : null
  if (oldWasProjectTag || conflictingProjectTag) {
    pendingReplace.value = { oldTag: conflictingProjectTag ?? oldTag, newTag, removeTag: oldTag }
    return
  }
  applyTagChange(oldTag, newTag)
}

function applyTagChange(removeTag, newTag) {
  let next = removeTag ? props.modelValue.filter(t => t !== removeTag) : [...props.modelValue]
  if (newTag.startsWith('project:')) {
    next = next.filter(t => !t.toLowerCase().startsWith('project:'))
  }
  if (!next.includes(newTag)) next = [...next, newTag]
  emit('update:modelValue', next)
  keepFocus(newTag)
}

// A rename re-keys its chip and a remove drops it, taking keyboard focus along:
// land on the renamed tag, else on the add field. Focus that moved elsewhere stays.
async function keepFocus(tag) {
  await nextTick()
  if (document.activeElement !== document.body) return
  const chip = tag && [...root.value.querySelectorAll('button')].find(b => b.getAttribute('aria-label') === `Edit tag ${tag}`)
  ;(chip || addInput.value)?.focus()
}

function confirmReplace() {
  applyTagChange(pendingReplace.value.removeTag, pendingReplace.value.newTag)
  pendingReplace.value = null
}

function cancelReplace() {
  pendingReplace.value = null
}

function selectSuggestion(s) {
  commit(s)
}

function removeTag(tag) {
  emit('update:modelValue', props.modelValue.filter(t => t !== tag))
  keepFocus()
}

function handleBlur() {
  setTimeout(() => { showSuggestions.value = false; active.value = -1 }, 150)
}
</script>

<template>
  <div ref="root" class="relative">
    <div class="flex flex-wrap gap-1.5 p-2.5 rounded-md" style="border:0.5px solid var(--hm-border-subtle); min-height:40px">
      <TagChip v-for="tag in displayTags" :key="tag" :tag="tag" removable editable @remove="removeTag(tag)" @edit="handleEdit" />
      <input ref="addInput" class="hm-input" style="width:120px; height:22px; font-size:var(--fs-micro); padding:0 6px"
        v-model="inputValue"
        placeholder="add tag…"
        aria-label="Add tag"
        role="combobox" aria-autocomplete="list"
        :aria-expanded="listOpen" :aria-controls="listOpen ? listId : undefined"
        :aria-activedescendant="listOpen && active >= 0 ? `${listId}-${active}` : undefined"
        @focus="showSuggestions = true"
        @input="rejectionError = ''; showSuggestions = true; active = -1"
        @keydown="onKey"
        @blur="handleBlur" />
    </div>
    <p v-if="rejectionError" class="mt-1" style="font-size:var(--fs-micro); color:var(--hm-danger)">{{ rejectionError }}</p>
    <div v-if="listOpen" :id="listId" role="listbox" aria-label="Tag suggestions"
      class="absolute left-0 mt-1 rounded-md py-1"
      style="background:var(--hm-bg-overlay); border:0.5px solid var(--hm-border-default); z-index:10; min-width:140px">
      <div v-for="(s, i) in suggestions" :key="s" :id="`${listId}-${i}`" role="option" :aria-selected="i === active"
        class="tag-option px-3 py-1.5 font-mono" :class="{ 'tag-option--active': i === active }"
        style="font-size:var(--fs-micro)"
        @mousedown.prevent="selectSuggestion(s)">{{ s }}</div>
    </div>
    <ConfirmModal v-if="pendingReplace"
      title="Replace project tag?"
      :body="`This memory is already tagged ${pendingReplace.oldTag}. Replace it with ${pendingReplace.newTag}?`"
      confirm-label="Replace"
      @confirm="confirmReplace"
      @cancel="cancelReplace" />
  </div>
</template>

<style scoped>
.tag-option {
  color: var(--hm-text-secondary);
  cursor: pointer;
}
.tag-option--active,
.tag-option:hover {
  background: var(--hm-bg-elevated);
  color: var(--hm-text-primary);
}
</style>
