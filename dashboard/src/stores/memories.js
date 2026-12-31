import { defineStore } from 'pinia'
import { ref, computed, watch } from 'vue'
import * as api from '../api/memories.js'
import { cleanTag, inProject, matchesTags, projectOf } from '../lib/filter.js'
import { readStored } from '../lib/localStore.js'
import { withMention } from '../lib/mention.js'
import { looksLikeTagExpr, parseTagExpr } from '../lib/tagExpr.js'
import { useAuditStore } from './audit.js'

const DRAFTS_KEY = 'mynd.memories.drafts'
// Sentinel key for the in-progress "new memory" draft in the same
// id-keyed stash used for existing memories' unsaved edits — there's no
// real id to key it by until it's actually saved.
const NEW_DRAFT_KEY = '__new__'

function isNewDraftFilled(d) {
  return !!(d && (d.title?.trim() || d.content?.trim() || d.tags?.some(t => !d.prefilledTags?.includes(t))))
}

export const LIST_LIMIT = 1000 // the list leaves out the oldest beyond this

const draftOf = (m) => ({ title: m.title, content: m.content, tags: [...(m.tags || [])] })
const baseOf = (m) => ({ ...draftOf(m), layer: m.layer })

function differs(a, b) {
  return a.title !== b.title ||
    a.content !== b.content ||
    JSON.stringify(a.tags || []) !== JSON.stringify(b.tags || [])
}

function loadStashedDrafts() {
  try {
    const raw = readStored(DRAFTS_KEY)
    // Drafts from before spaces name the layer "workspace".
    return raw ? JSON.parse(raw, (key, value) => (key === 'layer' && value === 'workspace' ? 'space' : value)) : {}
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
  // doesn't silently discard unsaved edits either. Each edit keeps the saved
  // text it started from as `base`, to tell a change made elsewhere since.
  const stashedDrafts = ref(loadStashedDrafts())
  // Set when the selected memory is changed elsewhere (e.g. by an agent via
  // MCP) while a dirty draft is open here — holds the incoming server
  // version so it isn't silently lost. `selected` is frozen at the version
  // the draft was diffing against until the user resolves it, so `dirty`/
  // Save keep comparing against a baseline that still makes sense.
  const conflict = ref(null)
  // Ids of the memories opened on the way to the selected one, oldest first.
  const trail = ref([])
  const previous = computed(() => {
    if (!selected.value) return null
    const id = trail.value.findLast(t => t !== selected.value.id && all.value.some(m => m.id === t))
    return all.value.find(m => m.id === id) ?? null
  })
  const searchQuery = ref('')
  const layerFilter = ref('all')
  const projectFilter = ref(null) // null is all projects, '' is "No project"
  const tagFilters = ref([]) // lowercase: 'ns:*' (any value in namespace ns), 'ns:value' or a bare tag
  const tagMatch = ref('any') // 'any' | 'all'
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
    NEW_DRAFT_KEY in stashedDrafts.value
  )

  const search = computed(() => {
    const q = searchQuery.value.trim()
    if (!looksLikeTagExpr(q)) {
      const text = q.toLowerCase()
      return { matches: m => [m.title, m.content, ...(m.tags || [])].some(t => t?.toLowerCase().includes(text)) }
    }
    try {
      const matches = parseTagExpr(q)
      return { matches: m => matches((m.tags || []).map(t => t.toLowerCase())) }
    } catch (e) {
      return { error: `${e.unfinished ? 'Unfinished' : 'Invalid'} tag expression` }
    }
  })
  const matchesSearch = computed(() => search.value.matches)
  const searchError = computed(() => search.value.error ?? '')

  // Layer and tags only: what the graph's keyboard cursor may land on.
  function passesFilters(m) {
    return (layerFilter.value === 'all' || m.layer === layerFilter.value) &&
      matchesTags(m.tags, tagFilters.value, tagMatch.value)
  }

  const inAnyProject = computed(() =>
    matchesSearch.value ? all.value.filter(m => passesFilters(m) && matchesSearch.value(m)) : []
  )
  const filtered = computed(() => inAnyProject.value.filter(m => inProject(m.tags, projectFilter.value)))
  const matchIds = computed(() => new Set(filtered.value.map(m => m.id)))
  // What the graph draws at full strength: it hides the other projects itself, except what the open memory connects to.
  const matchIdsAnywhere = computed(() => new Set(inAnyProject.value.map(m => m.id)))
  const looking = computed(() => !!searchQuery.value.trim() || tagFilters.value.length > 0)
  const filtering = computed(() => looking.value || layerFilter.value !== 'all' || projectFilter.value !== null)
  // Matches the project filter hides, once the user looks for something.
  const elsewhere = computed(() => (looking.value ? inAnyProject.value.length - filtered.value.length : 0))
  // The limit is per store: the org layer is one, the other layers share the other.
  const listCut = computed(() => {
    const org = all.value.filter(m => m.layer === 'org').length
    return Math.max(org, all.value.length - org) >= LIST_LIMIT
  })
  const projects = computed(() => [...new Set(all.value.map(m => projectOf(m.tags)).filter(Boolean))].sort())

  function clearFilters() {
    searchQuery.value = ''
    layerFilter.value = 'all'
    projectFilter.value = null
    tagFilters.value = []
    tagMatch.value = 'any'
  }

  const dirty = computed(() =>
    !!(selected.value && draft.value) && differs(draft.value, selected.value)
  )

  // Whether a memory has unsaved edits — either it's the currently selected
  // one and dirty, or it has a stash from being switched away from earlier.
  function isDraft(id) {
    if (selected.value?.id === id) return dirty.value
    return id in stashedDrafts.value
  }

  function persistDrafts() {
    try { localStorage.setItem(DRAFTS_KEY, JSON.stringify(stashedDrafts.value)) } catch { /* blocked or full: kept until a reload */ }
  }

  // Keeps the currently-open draft in the persisted stash live, not just at
  // switch-away time, so a page reload while still editing (never having
  // switched to another memory) doesn't lose the edit either.
  watch([draft, selected, creatingNew], stashCurrentDraft, { deep: true })

  // Discards the current draft's unsaved edits, reverting to the last-saved
  // content, and clears any stash so switching away/back won't resurrect it.
  function resetDraft() {
    if (!selected.value) return
    if (selected.value.deleted) return forget(selected.value.id)
    if (conflict.value) selected.value = conflict.value // the last-saved content by now
    conflict.value = null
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
      const { memories = [] } = await api.listMemories(LIST_LIMIT)
      memories.push(...await editedButMissing(memories))
      if (seen === lastWrite) return memories
    }
  }

  // The memories with an unsaved edit that a list lacks, so the edit can still be opened.
  // One that was deleted elsewhere is made up from what the edit started from, and marked `deleted`.
  async function editedButMissing(list) {
    const listed = new Set(list.map(m => m.id))
    const ids = Object.keys(stashedDrafts.value).filter(id => id !== NEW_DRAFT_KEY && !listed.has(id))
    const found = await Promise.all(ids.map(id => api.getMemory(id).catch(e => {
      const edit = stashedDrafts.value[id]
      if (e.status !== 404 || !edit) return all.value.find(m => m.id === id) // can't tell: as it was
      return { layer: 'space', ...(edit.base ?? { title: edit.title, content: '', tags: edit.tags }), id, deleted: true }
    })))
    return found.filter(Boolean)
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
  // One at a time: asked again meanwhile, it runs once more. Each one waits out the
  // writes under way, so one per event would fetch the list for every write again.
  let refreshing = null, refreshAgain = false
  function refreshSilently() {
    refreshAgain = true
    refreshing ??= (async () => {
      try {
        while (refreshAgain) {
          refreshAgain = false
          await refresh().catch(e => { if (!refreshAgain) throw e })
        }
      } finally {
        refreshing = null
      }
    })()
    return refreshing
  }

  async function refresh() {
    all.value = await listAfterWrites()
    if (!selected.value) return
    const match = all.value.find(m => m.id === selected.value.id)

    if (!match) {
      // Deleted elsewhere, with no unsaved edit here.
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
    // Then leave the text of `selected`/`draft` untouched so the diff the user is
    // looking at stays coherent until they explicitly resolve it.
    conflict.value = differs(match, selected.value) ? match : null
    // It may be deleted now, or back, also with another text.
    selected.value = conflict.value ? { ...selected.value, deleted: match.deleted } : match
  }

  // User chose to discard their local draft and adopt the version that
  // changed elsewhere while they were editing.
  function resolveConflictLoadLatest() {
    if (conflict.value) resetDraft()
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
      // Only when it moved: the watcher that calls this also watches the draft.
      if (unsaved && (!draft.value.base || differs(draft.value.base, selected.value))) {
        draft.value.base = baseOf(selected.value)
      }
    } else return
    if (unsaved) stashedDrafts.value[id] = draft.value
    else delete stashedDrafts.value[id]
    persistDrafts()
  }

  // The audit panel hides the details. What the user opens must show, also when it was open already.
  const showDetails = () => useAuditStore().closePanel()

  function select(entry) {
    if (entry) showDetails()
    const left = selected.value?.id
    // Opened again: its two versions are still waiting for a choice.
    if (conflict.value && entry?.id === left) return
    if (!entry || !left) trail.value = []
    else if (entry.id !== left) trail.value = [...trail.value, left]
    open(entry)
  }

  function goBack() {
    const entry = previous.value
    if (!entry) return
    showDetails()
    trail.value = trail.value.slice(0, trail.value.lastIndexOf(entry.id))
    open(entry)
  }

  // Opens a memory by id, clearing the filters if they hide it.
  function reveal(id) {
    const entry = all.value.find(m => m.id === id)
    if (!entry) return false
    if (!matchIds.value.has(id)) clearFilters()
    select(entry)
    return true
  }

  const changedSince = (edit, entry) => !!edit?.base && differs(edit.base, entry)

  function open(entry) {
    stashCurrentDraft()
    conflict.value = null
    creatingNew.value = false
    selected.value = entry
    if (!entry) {
      draft.value = null
      return
    }
    const edit = stashedDrafts.value[entry.id]
    if (changedSince(edit, entry)) {
      selected.value = { ...entry, ...draftOf(edit.base) }
      conflict.value = entry
    }
    draft.value = edit ?? draftOf(entry)
  }

  // Opens a draft in the detail panel for composing a new memory — nothing
  // is sent to the backend until Save. Restores a stashed new-memory draft
  // left behind from switching away earlier, if there is one; otherwise
  // starts empty, tagged with the project being shown. Stashes whatever was
  // open before switching to this, same as switching to another memory.
  function startNew() {
    showDetails()
    stashCurrentDraft()
    conflict.value = null
    selected.value = null
    trail.value = []
    creatingNew.value = true
    const prefilledTags = projectFilter.value ? [`project:${projectFilter.value}`] : []
    draft.value = stashedDrafts.value[NEW_DRAFT_KEY]
      ?? { title: '', content: '', tags: [...prefilledTags], prefilledTags, layer: 'space' }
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
  // edit equal to `seen` holds nothing newer and is dropped; any other stays.
  function applyAnswer(updated, seen) {
    const { id } = updated
    const idx = all.value.findIndex(m => m.id === id)
    if (idx !== -1) all.value[idx] = updated

    const open = selected.value?.id === id
    const edit = open ? draft.value : stashedDrafts.value[id]
    const newer = !!edit && differs(edit, seen)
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

  // The answer to this store's own save: what was typed since is based on it.
  function applySaved(updated, sent) {
    const edit = stashedDrafts.value[updated.id]
    if (edit) edit.base = baseOf(updated)
    applyAnswer(updated, sent)
  }

  async function save() {
    if (creatingNew.value ? !canSaveNew.value : !dirty.value || conflict.value) return false
    saving.value = true
    try {
      return creatingNew.value || selected.value.deleted ? await saveNew() : await saveEdit(selected.value.id)
    } finally {
      saving.value = false
    }
  }

  let saveUnderWay = null // { id, sent }
  function saveEdit(id) {
    return inTurn(async () => {
      // Read only now: the user may have switched or discarded while this waited.
      const edit = editOf(id)
      const changed = selected.value?.id === id
        ? conflict.value
        : all.value.some(m => m.id === id && changedSince(edit, m))
      if (!edit || changed) return false
      const sent = draftOf(edit)
      saveUnderWay = { id, sent }
      try {
        applySaved(await api.patchMemory(id, sent), sent)
      } finally {
        saveUnderWay = null
      }
      return true
    })
  }

  // Also for a memory that was deleted elsewhere: its edit becomes a new one.
  function saveNew() {
    const gone = creatingNew.value ? null : selected.value
    const key = gone?.id ?? NEW_DRAFT_KEY
    const composing = draft.value
    const sent = draftOf(composing)
    const body = { ...sent, title: sent.title.trim(), layer: gone?.layer ?? composing.layer }
    // One turn for all of it: no list can show the memory before its draft is handed over.
    return inTurn(async () => {
      const { id } = await api.createMemory(body)
      // It exists now, so a failed read must not leave a draft that creates it again.
      const created = await api.getMemory(id).catch(() => (
        { ...body, id, tags: [...new Set(body.tags.map(cleanTag))].sort() }
      ))
      if (gone) all.value = all.value.filter(m => m.id !== key)
      if (!all.value.some(m => m.id === id)) all.value.unshift(created)

      // This draft, open or set aside, is now the edit of the created memory.
      const open = draft.value === composing
      if (open || stashedDrafts.value[key] === composing) {
        delete stashedDrafts.value[key]
        stashedDrafts.value[id] = composing
      }
      if (open) {
        creatingNew.value = false
        selected.value = created
      }
      applySaved(created, sent)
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
        else if (edit.base) edit.base.content = withMention(edit.base.content, edge)
      }
      applyAnswer(updated, open ? selected.value : fresh)
    })
  }

  // In turn, so that no refresh takes its unsaved edit for one of a memory deleted elsewhere.
  function remove(id) {
    return inTurn(async () => {
      if (!all.value.find(m => m.id === id)?.deleted) await api.deleteMemory(id)
      forget(id)
    })
  }

  function forget(id) {
    all.value = all.value.filter(m => m.id !== id)
    if (selected.value?.id === id) select(null)
    delete stashedDrafts.value[id]
    persistDrafts()
  }

  async function clearAll() {
    await api.deleteAllMemories()
    all.value = all.value.filter(m => m.layer === 'org')
    select(null) // first: it sets the open draft aside
    stashedDrafts.value = Object.fromEntries(all.value.filter(m => stashedDrafts.value[m.id]).map(m => [m.id, stashedDrafts.value[m.id]]))
    persistDrafts()
  }

  return {
    all, selected, draft, conflict, loading, saving, dirty,
    searchQuery, layerFilter, projectFilter, tagFilters, tagMatch,
    filtered, matchIds, matchIdsAnywhere, filtering, searchError, elsewhere, listCut, projects, passesFilters, clearFilters,
    trail, previous, goBack, reveal,
    creatingNew, canSaveNew, hasNewDraft,
    isDraft, resetDraft, resolveConflictLoadLatest, resolveConflictKeepMine,
    fetchAll, refreshSilently, select, startNew, cancelNew, save, remove, clearAll,
    addLink,
  }
})
