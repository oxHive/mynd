import { defineStore } from 'pinia'
import { ref, computed, watch } from 'vue'
import * as api from '../api/memories.js'
import { readStored } from '../lib/localStore.js'
import { withMention } from '../lib/mention.js'

const DRAFTS_KEY = 'mynd.memories.drafts'
// Sentinel key for the in-progress "new memory" draft in the same
// id-keyed stash used for existing memories' unsaved edits — there's no
// real id to key it by until it's actually saved.
const NEW_DRAFT_KEY = '__new__'

function isNewDraftFilled(d) {
  return !!(d && (d.title?.trim() || d.content?.trim() || (d.tags && d.tags.length)))
}

const draftOf = (m) => ({ title: m.title, content: m.content, tags: [...(m.tags || [])] })

function differs(a, b) {
  return a.title !== b.title ||
    a.content !== b.content ||
    JSON.stringify(a.tags || []) !== JSON.stringify(b.tags || [])
}

function loadStashedDrafts() {
  try {
    const raw = readStored(DRAFTS_KEY)
    return raw ? JSON.parse(raw) : {}
  } catch {
    return {}
  }
}

export const useMemoriesStore = defineStore('memories', () => {
  const all = ref([])
  const selected = ref(null)
  const draft = ref(null)
  // Unsaved edits per memory id, stashed when switching away so re-selecting
  // the same memory restores them instead of silently discarding — switching
  // views (e.g. to Settings) never touches this store, so drafts survive
  // there for free; switching memories used to always wipe the draft, which
  // read as an inconsistency between the two navigation paths. Persisted to
  // localStorage (loaded here, written by persistDrafts) so a page reload
  // doesn't silently discard unsaved edits either.
  const stashedDrafts = ref(loadStashedDrafts())
  // Set when the selected memory is changed elsewhere (e.g. by an agent via
  // MCP) while a dirty draft is open here — holds the incoming server
  // version so it isn't silently lost. `selected` is frozen at the version
  // the draft was diffing against until the user resolves it, so `dirty`/
  // Save keep comparing against a baseline that still makes sense.
  const conflict = ref(null)
  const searchQuery = ref('')
  const layerFilter = ref('all')
  // '' (off), 'ns:*' (any value in namespace ns), 'ns:value', or a bare tag.
  // Set by TagFilter.vue. Applied client-side (not through the tag_query
  // grammar) so the namespace-wildcard case works without a server change.
  const tagFilter = ref('')
  const loading = ref(false)
  const saving = ref(false)
  // True while composing a brand-new memory in the detail panel — no id
  // yet, nothing sent to the backend until Save.
  const creatingNew = ref(false)

  const canSaveNew = computed(() =>
    !!(creatingNew.value && draft.value?.title?.trim() && draft.value?.content?.trim())
  )

  // Whether there's a stashed new-memory draft waiting — either the one
  // currently being composed (if it has anything in it) or one left behind
  // from switching away earlier.
  const hasNewDraft = computed(() =>
    (creatingNew.value && isNewDraftFilled(draft.value)) ||
    Object.prototype.hasOwnProperty.call(stashedDrafts.value, NEW_DRAFT_KEY)
  )

  // Mirrors src/tag_query.rs's `looks_like_tag_expr` — same three prefixes.
  // Kept as a single-line sniff, not a re-implementation of the grammar:
  // matching queries are evaluated server-side via api.searchMemories, so
  // there's exactly one place that understands `tag:a & tag:b` syntax.
  function looksLikeTagExpr(q) {
    const t = q.trim()
    return t.startsWith('tag:') || t.startsWith('!tag:') || t.startsWith('(')
  }

  // Set by the searchQuery watcher below when the query is a tag expression
  // — holds the server's evaluation of it. Null means "not a tag expression,
  // use the local substring filter instead."
  const tagExprResults = ref(null)

  watch(searchQuery, async (q) => {
    if (!looksLikeTagExpr(q)) {
      tagExprResults.value = null
      return
    }
    try {
      const res = await api.searchMemories(q)
      tagExprResults.value = res.results
    } catch {
      tagExprResults.value = []
    }
  })

  function matchesTagFilter(tags) {
    if (!tagFilter.value) return true
    const list = (tags || []).map(t => t.toLowerCase())
    if (tagFilter.value.endsWith(':*')) {
      const prefix = tagFilter.value.slice(0, -1) // "ns:"
      return list.some(t => t.startsWith(prefix))
    }
    return list.includes(tagFilter.value)
  }

  const filtered = computed(() => {
    if (tagExprResults.value !== null) {
      let list = tagExprResults.value
      if (layerFilter.value !== 'all') list = list.filter(m => m.layer === layerFilter.value)
      if (tagFilter.value) list = list.filter(m => matchesTagFilter(m.tags))
      return list
    }
    let list = all.value
    if (searchQuery.value.trim()) {
      const q = searchQuery.value.toLowerCase()
      list = list.filter(m =>
        m.title.toLowerCase().includes(q) ||
        (m.content || '').toLowerCase().includes(q) ||
        (m.tags || []).some(t => t.toLowerCase().includes(q))
      )
    }
    if (layerFilter.value !== 'all') {
      list = list.filter(m => m.layer === layerFilter.value)
    }
    if (tagFilter.value) {
      list = list.filter(m => matchesTagFilter(m.tags))
    }
    return list
  })

  const dirty = computed(() =>
    !!(selected.value && draft.value) && differs(draft.value, selected.value)
  )

  // Whether a memory has unsaved edits — either it's the currently selected
  // one and dirty, or it has a stash from being switched away from earlier.
  function isDraft(id) {
    if (selected.value?.id === id) return dirty.value
    return Object.prototype.hasOwnProperty.call(stashedDrafts.value, id)
  }

  function persistDrafts() {
    localStorage.setItem(DRAFTS_KEY, JSON.stringify(stashedDrafts.value))
  }

  // Keeps the currently-open draft in the persisted stash live, not just at
  // switch-away time, so a page reload while still editing (never having
  // switched to another memory) doesn't lose the edit either.
  watch([draft, selected, creatingNew], stashCurrentDraft, { deep: true })

  // Discards the current draft's unsaved edits, reverting to the last-saved
  // content, and clears any stash so switching away/back won't resurrect it.
  function resetDraft() {
    if (!selected.value) return
    draft.value = draftOf(selected.value)
    delete stashedDrafts.value[selected.value.id]
    persistDrafts()
  }

  // Writes to a memory's text run one at a time: each one builds on the text
  // the previous one saved, so two at once would drop one of the changes.
  let lastWrite = Promise.resolve()
  function inTurn(write) {
    const result = lastWrite.then(write)
    lastWrite = result.catch(() => {})
    return result
  }

  // A list fetched while a write was under way may hold the text from before
  // it, or a change this store doesn't know is its own yet: fetch it again.
  async function listAfterWrites() {
    for (;;) {
      const seen = lastWrite
      await seen
      const data = await api.listMemories(1000)
      if (seen === lastWrite) return data.memories ?? []
    }
  }

  async function fetchAll() {
    loading.value = true
    try {
      all.value = await listAfterWrites()
    } finally {
      loading.value = false
    }
  }

  // Re-fetches without the loading flag, and without disturbing the
  // currently open item's unsaved edits or the list's scroll position —
  // used to reflect memories changed elsewhere (e.g. via MCP) in the background.
  async function refreshSilently() {
    all.value = await listAfterWrites()
    if (!selected.value) return
    const match = all.value.find(m => m.id === selected.value.id)

    if (!match) {
      // Memory was deleted elsewhere.
      selected.value = null
      draft.value = null
      conflict.value = null
      return
    }

    if (!dirty.value) {
      selected.value = match
      draft.value = draftOf(match)
      conflict.value = null
      return
    }

    // Dirty: only flag a conflict if the server version actually changed
    // underneath us (not just an unrelated field/other memory refreshing).
    // Leave `selected`/`draft` untouched so the diff the user is looking at
    // stays coherent until they explicitly resolve it.
    if (differs(match, selected.value)) conflict.value = match
  }

  // User chose to discard their local draft and adopt the version that
  // changed elsewhere while they were editing.
  function resolveConflictLoadLatest() {
    if (!conflict.value) return
    selected.value = conflict.value
    draft.value = draftOf(conflict.value)
    delete stashedDrafts.value[selected.value.id]
    persistDrafts()
    conflict.value = null
  }

  // User chose to keep editing their own draft — the baseline moves forward
  // to the external version (so `dirty`/Save reflect it correctly), but the
  // draft's actual text is untouched. Saving after this will overwrite the
  // external change, which is now an informed, explicit choice.
  function resolveConflictKeepMine() {
    if (!conflict.value) return
    selected.value = conflict.value
    conflict.value = null
  }

  // Stashes whatever is currently open — an existing memory's dirty edit,
  // or an in-progress new-memory draft — before navigating away from it, so
  // switching to another memory / another New Memory / another page and
  // coming back restores it instead of silently discarding it.
  function stashCurrentDraft() {
    let id, unsaved
    if (creatingNew.value) {
      id = NEW_DRAFT_KEY
      unsaved = isNewDraftFilled(draft.value)
    } else if (selected.value) {
      id = selected.value.id
      // Undone to the old text during a save, it is still an edit of what was sent.
      unsaved = dirty.value || (saveUnderWay?.id === id && differs(draft.value, saveUnderWay.sent))
    } else return
    if (unsaved) stashedDrafts.value[id] = draft.value
    else delete stashedDrafts.value[id]
    persistDrafts()
  }

  function select(entry) {
    stashCurrentDraft()
    conflict.value = null
    creatingNew.value = false
    selected.value = entry
    if (!entry) {
      draft.value = null
      return
    }
    draft.value = stashedDrafts.value[entry.id] ?? draftOf(entry)
  }

  // Opens a draft in the detail panel for composing a new memory — nothing
  // is sent to the backend until Save. Restores a stashed new-memory draft
  // left behind from switching away earlier, if there is one; otherwise
  // starts empty. Stashes whatever was open before switching to this, same
  // as switching to another memory.
  function startNew() {
    stashCurrentDraft()
    conflict.value = null
    selected.value = null
    creatingNew.value = true
    draft.value = stashedDrafts.value[NEW_DRAFT_KEY]
      ?? { title: '', content: '', tags: [], layer: 'workspace' }
  }

  function cancelNew() {
    creatingNew.value = false
    draft.value = null
    delete stashedDrafts.value[NEW_DRAFT_KEY]
    persistDrafts()
  }

  // The unsaved edit of a memory, open or set aside.
  function editOf(id) {
    if (selected.value?.id === id) return dirty.value ? draft.value : null
    return stashedDrafts.value[id]
  }

  // Takes in the server's answer to a write, wherever the user is by now. An
  // edit equal to `base` holds nothing newer and is dropped; any other stays.
  function applyAnswer(updated, base) {
    const { id } = updated
    const idx = all.value.findIndex(m => m.id === id)
    if (idx !== -1) all.value[idx] = updated

    const open = selected.value?.id === id
    const edit = open ? draft.value : stashedDrafts.value[id]
    const newer = !!edit && differs(edit, base)
    if (!newer) delete stashedDrafts.value[id]
    if (open && newer && conflict.value) {
      conflict.value = updated
    } else if (open) {
      selected.value = updated
      if (!newer) draft.value = draftOf(updated)
      conflict.value = null
    }
    persistDrafts()
  }

  async function save() {
    if (creatingNew.value ? !canSaveNew.value : !dirty.value || conflict.value) return false
    saving.value = true
    try {
      return creatingNew.value ? await saveNew() : await saveEdit(selected.value.id)
    } finally {
      saving.value = false
    }
  }

  let saveUnderWay = null // { id, sent }
  function saveEdit(id) {
    return inTurn(async () => {
      // Read only now: the user may have switched or discarded while this waited.
      const edit = editOf(id)
      if (!edit || (selected.value?.id === id && conflict.value)) return false
      const sent = draftOf(edit)
      saveUnderWay = { id, sent }
      try {
        applyAnswer(await api.patchMemory(id, sent), sent)
      } finally {
        saveUnderWay = null
      }
      return true
    })
  }

  function saveNew() {
    const composing = draft.value
    const sent = draftOf(composing)
    const body = { ...sent, title: sent.title.trim(), layer: composing.layer }
    // One turn for all of it: no list can show the memory before its draft is handed over.
    return inTurn(async () => {
      const { id } = await api.createMemory(body)
      // It exists now, so a failed read must not leave a draft that creates it again.
      const created = await api.getMemory(id).catch(() => (
        { ...body, id, tags: [...new Set(body.tags.map(t => t.toLowerCase()))].sort() }
      ))
      if (!all.value.some(m => m.id === id)) all.value.unshift(created)

      // This draft, open or set aside, is now the edit of the created memory.
      const open = creatingNew.value && draft.value === composing
      if (open || stashedDrafts.value[NEW_DRAFT_KEY] === composing) {
        delete stashedDrafts.value[NEW_DRAFT_KEY]
        stashedDrafts.value[id] = composing
      }
      if (open) {
        creatingNew.value = false
        selected.value = created
      }
      applyAnswer(created, sent)
      return true
    })
  }

  // Adds an accepted suggestion's link to the memory's saved text and to its
  // unsaved edit, open or set aside. The link itself never raises a conflict.
  function addLink(id, edge) {
    return inTurn(async () => {
      // Not from `all`: that may be older than the server's text, or lack the memory.
      const fresh = await api.getMemory(id)
      const content = withMention(fresh.content, edge)
      const updated = content === fresh.content ? fresh : await api.patchMemory(id, { content })

      // Read only now: the user may have typed, switched or discarded meanwhile.
      const open = selected.value?.id === id
      const edit = editOf(id)
      if (edit) {
        edit.content = withMention(edit.content, edge)
        if (open) conflict.value = differs(fresh, selected.value) ? updated : null
      }
      applyAnswer(updated, open ? selected.value : fresh)
    })
  }

  async function remove(id) {
    await api.deleteMemory(id)
    all.value = all.value.filter(m => m.id !== id)
    if (selected.value?.id === id) select(null)
    delete stashedDrafts.value[id]
    persistDrafts()
  }

  async function clearAll() {
    await api.deleteAllMemories()
    all.value = all.value.filter(m => m.layer === 'org')
    stashedDrafts.value = {}
    persistDrafts()
    select(null)
  }

  return {
    all, selected, draft, conflict, searchQuery, layerFilter, loading, saving, filtered, dirty,
    tagExprResults, tagFilter,
    creatingNew, canSaveNew, hasNewDraft,
    isDraft, resetDraft, resolveConflictLoadLatest, resolveConflictKeepMine,
    fetchAll, refreshSilently, select, startNew, cancelNew, save, remove, clearAll,
    addLink,
  }
})
