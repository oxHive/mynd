import { defineStore } from 'pinia'
import { computed, markRaw, reactive, shallowRef, toRaw } from 'vue'
import { getProjectTree } from '../api/memories.js'
import { buildOutline, countMatches, treeKey } from '../lib/tree.js'
import { LIST_LIMIT, useMemoriesStore } from './memories.js'
import { matchesTags } from '../lib/filter.js'

const idsIn = text => text.match(/mem_[0-9a-f]{32}/g) ?? []
const same = (a, b) => a.updated_at === b.updated_at && a.title === b.title && a.content === b.content &&
  JSON.stringify(a.tags) === JSON.stringify(b.tags)

export const useTreesStore = defineStore('trees', () => {
  const memories = useMemoriesStore()
  const trees = reactive(new Map())
  const openedIn = shallowRef(null) // { id, tree }: the row last clicked and the key of its tree
  // tree key -> { list: memories.all when it was last checked, seen: what was in it, ids: all the tree names, running, again }
  const requests = new Map()

  // Every tree asks the same of a refresh, so the last answer is kept.
  let last = {}
  function snapshot() {
    if (last.list !== memories.all) last = { list: memories.all, seen: toRaw(memories.all).map(toRaw) }
    return last.seen
  }
  // The memories added, removed or edited between two snapshots, as they were and as they are.
  function changes(before, after) {
    if (last.before !== before) {
      const [was, is] = [before, after].map(list => new Map(list.map(m => [m.id, m])))
      const changed = (list, other) => list.filter(m => !other.has(m.id) || !same(m, other.get(m.id)))
      Object.assign(last, { before, changed: [...changed(before, is), ...changed(after, was)] })
    }
    return last.changed
  }
  // Whether a tree can look different now: a change to a memory it names, one in its project, or one that names what it holds.
  function outdated({ seen, ids }, project) {
    const now = snapshot()
    if (!ids || Math.max(seen.length, now.length) >= LIST_LIMIT) return true
    const tag = `project:${project.toLowerCase()}`
    return changes(seen, now).some(m => ids.has(m.id) || matchesTags(m.tags, [tag], 'any') || idsIn(m.content ?? '').some(id => ids.has(id)))
  }

  // { outline, error, loading, counts }, where counts has the memories the filters leave under each row.
  const get = (project, layer) => trees.get(treeKey(project, layer))

  // Loads a tree, unless no change to the memories since then can show in it; `retry` asks again after an error.
  // One request at a time per tree: a change meanwhile is picked up by one more request after it.
  function load(project, layer, retry = false) {
    const key = treeKey(project, layer)
    if (!trees.has(key)) {
      trees.set(key, {
        outline: null, error: '', loading: false,
        counts: computed(() => {
          const { outline } = trees.get(key)
          return outline && countMatches(outline, memories.matchIds)
        }),
      })
      requests.set(key, {})
    }
    const request = requests.get(key)
    const current = request.list === memories.all
    if (request.running) {
      if (!current) request.again = true
      return request.running
    }
    if (current && !(retry && trees.get(key).error)) return Promise.resolve()
    if (!current && request.list && !outdated(request, project)) {
      Object.assign(request, { list: memories.all, seen: snapshot() })
      return Promise.resolve()
    }
    request.running = run(trees.get(key), request, project, layer)
    return request.running
  }

  async function run(tree, request, project, layer) {
    tree.loading = true
    do {
      request.again = false
      Object.assign(request, { list: memories.all, seen: snapshot(), ids: null })
      try {
        const answer = await getProjectTree(project, layer)
        request.ids = new Set(idsIn(JSON.stringify(answer)))
        tree.outline = markRaw(buildOutline(answer))
        tree.error = ''
      } catch (e) {
        tree.error = e.detail || e.message
      }
    } while (request.again)
    tree.loading = false
    request.running = null
  }

  return { openedIn, get, load }
})
