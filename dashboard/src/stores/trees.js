import { defineStore } from 'pinia'
import { computed, markRaw, reactive, shallowRef } from 'vue'
import { getProjectTree } from '../api/memories.js'
import { buildOutline, countMatches, treeKey } from '../lib/tree.js'
import { useMemoriesStore } from './memories.js'

export const useTreesStore = defineStore('trees', () => {
  const memories = useMemoriesStore()
  const trees = reactive(new Map())
  const openedIn = shallowRef(null) // { id, tree }: the row last clicked and the key of its tree
  const requests = new Map() // tree key -> { list: memories.all when it was last asked for, running, again }

  // { outline, error, loading, counts }, where counts has the memories the filters leave under each row.
  const get = (project, layer) => trees.get(treeKey(project, layer))

  // Loads a tree, unless that was done since the memories last changed; `retry` asks again after an error.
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
    request.running = run(trees.get(key), request, project, layer)
    return request.running
  }

  async function run(tree, request, project, layer) {
    tree.loading = true
    do {
      request.again = false
      request.list = memories.all
      try {
        tree.outline = markRaw(buildOutline(await getProjectTree(project, layer)))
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
