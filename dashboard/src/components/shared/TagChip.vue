<script setup>
import { computed, ref, nextTick } from 'vue'
import { useTagSettingsStore } from '../../stores/tagSettings.js'
import { cleanTag } from '../../lib/filter.js'

const props = defineProps({
  tag: String,
  removable: Boolean,
  editable: Boolean,
  // 'sm' (default, --fs-micro) for dense lists/filters; 'md' (--fs-caption) for standalone
  // previews like the namespace example chip in Settings > Tags.
  size: { type: String, default: 'sm' },
})
const emit = defineEmits(['remove', 'edit'])

const tagSettings = useTagSettingsStore()
const color = computed(() => tagSettings.colorFor(props.tag))

const editing = ref(false)
const editValue = ref('')
const editInput = ref(null)
const label = ref(null)

async function startEdit() {
  if (!props.editable) return
  editValue.value = props.tag
  editing.value = true
  await nextTick()
  editInput.value?.focus()
  editInput.value?.select()
}

function commitEdit() {
  if (!editing.value) return
  editing.value = false
  const next = cleanTag(editValue.value)
  if (!next || next === props.tag) return
  emit('edit', props.tag, next)
}

function cancelEdit() {
  editing.value = false
}

// Ending an edit from the keyboard removes the focused input, so put focus back on
// the tag; a rename re-keys this chip and TagInput refocuses the new one instead.
async function refocus() {
  await nextTick()
  label.value?.focus()
}
</script>

<template>
  <span v-if="editing" class="inline-flex items-center rounded-sm px-1.5 py-0.5"
    style="background:var(--field); border:1px solid var(--accent)">
    <input ref="editInput" v-model="editValue" :aria-label="`Edit tag ${tag}`"
      class="hm-input text-micro font-mono" style="width:110px; height:16px; padding:0 2px; border:none; background:transparent; box-shadow:none"
      @keydown.enter.prevent="commitEdit(); refocus()"
      @keydown.esc="cancelEdit(); refocus()"
      @blur="commitEdit" />
  </span>
  <span v-else class="inline-flex items-center gap-1 rounded-sm px-1.5 py-0.5 font-mono"
    :style="`font-size:${size === 'md' ? 'var(--fs-caption)' : 'var(--fs-micro)'}; ${color
      ? `background:${color}22; color:${color}; border:0.5px solid ${color}55`
      : 'background:var(--hm-bg-elevated); color:var(--hm-text-tertiary); border:0.5px solid var(--hm-border-subtle)'}`">
    <button v-if="editable" ref="label" type="button" :aria-label="`Edit tag ${tag}`" @click="startEdit">{{ tag }}</button>
    <template v-else>{{ tag }}</template>
    <button v-if="removable" type="button" @click.stop="$emit('remove')" :aria-label="`Remove tag ${tag}`"
      class="inline-flex items-center tag-remove-btn"
      :style="color ? `color:${color}` : 'color:var(--hm-text-tertiary)'">
      <span class="material-symbols-outlined" :class="size === 'md' ? 'text-[14px]!' : 'text-[12px]!'" aria-hidden="true">close</span>
    </button>
  </span>
</template>

<style scoped>
/* !important: beats the inline tag color. */
.tag-remove-btn:hover,
.tag-remove-btn:focus-visible {
  color: var(--danger) !important;
}
</style>
