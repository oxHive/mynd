import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({ getProjectTree: vi.fn() }))
vi.mock('../../api/memories.js', () => api)

import ProjectTrees from './ProjectTrees.vue'
import { useMemoriesStore } from '../../stores/memories.js'
import { useUiStore } from '../../stores/ui.js'

const mem = (id, title, project, extra = {}) =>
  ({ id, title, content: '', tags: project ? [`project:${project}`] : [], layer: 'workspace', updated_at: 1, ...extra })
const node = (id, title, points = [], extra = {}) =>
  ({ id, title, role: null, homes: [], reachable: true, pointers: points.map(target_id => ({ target_id, text: '' })), ...extra })

// wardn: root > Access keys > Leaked keys, root > Storage > What to do (also in Leaked keys). notes: no root.
const MEMORIES = () => [
  mem('r', 'wardn root', 'wardn'), mem('k', 'Access keys', 'wardn'), mem('l', 'Leaked keys', 'wardn'),
  mem('d', 'What to do', 'wardn', { layer: 'personal' }), mem('s', 'Storage', 'wardn'), mem('u', 'Loose end', 'wardn'),
  mem('n1', 'First note', 'notes'), mem('n2', 'Second note', 'notes'),
  mem('p', 'Likes tea', null),
]
const TREES = () => ({
  'wardn workspace': { root_id: 'r', nodes: [
    node('r', 'wardn root', ['k', 's']), node('k', 'Access keys', ['l']), node('s', 'Storage', ['d']),
    node('l', 'Leaked keys', ['d']), node('d', 'What to do', [], { homes: ['l', 's'] }),
    node('u', 'Loose end', [], { reachable: false }),
  ] },
  'notes workspace': { root_id: null, nodes: [node('n1', 'First note', [], { reachable: false }), node('n2', 'Second note', [], { reachable: false })] },
  'wardn org': { root_id: null, nodes: [node('o', 'Team rule', [], { reachable: false })] },
})

let w, memories, ui, answers
const scrolled = vi.fn()
beforeEach(() => {
  setActivePinia(createPinia())
  memories = useMemoriesStore()
  ui = useUiStore()
  ui.memoriesView = 'tree'
  memories.all = MEMORIES()
  answers = TREES()
  api.getProjectTree.mockReset().mockImplementation(async (p, layer) => answers[`${p} ${layer}`])
  scrolled.mockReset()
  Element.prototype.scrollIntoView = function (o) { scrolled(this.dataset.memoryId, o) }
})
afterEach(() => { w?.unmount(); w = null; delete Element.prototype.scrollIntoView })

async function start() {
  w = mount(ProjectTrees, { attachTo: document.body })
  await flushPromises()
}
const headings = () => w.findAll('h2').map(h => h.findAll('button span:not([aria-hidden])').map(s => s.text()))
const section = name => w.findAll('section').find(s => s.find('h2').text().includes(name))
const ids = (at = w) => at.findAll('[data-memory-id]').map(b => b.attributes('data-memory-id'))
const arrow = name => w.find(`button[aria-label="${name}"]`)
const row = id => w.find(`[data-memory-id="${id}"]`)
const refresh = async () => { memories.all = memories.all.map(m => ({ ...m, updated_at: (m.updated_at ?? 0) + 1 })); await flushPromises() }
// d filed under l only, three indexes deep.
const deep = () => { answers['wardn workspace'].nodes.find(n => n.id === 's').pointers = [] }

it('shows every project, and wardn (org) when org sync is configured and it has org memories', async () => {
  memories.all.push(mem('o', 'Team rule', 'wardn', { layer: 'org' }))
  ui.orgInfo = { configured: true }
  await start()
  expect(headings()).toEqual([['notes', '2'], ['wardn', '6'], ['wardn (org)', '1']])
  expect(ids(section('wardn (org)'))).toEqual(['o'])
  expect(api.getProjectTree.mock.calls).toEqual([['notes', 'workspace'], ['wardn', 'workspace'], ['wardn', 'org']])

  const names = () => headings().map(h => h[0])
  memories.layerFilter = 'org'
  await flushPromises()
  expect(names()).toEqual(['wardn (org)'])
  memories.layerFilter = 'workspace'
  await flushPromises()
  expect(names()).toEqual(['notes', 'wardn'])
  // Personal memories are filed in the workspace tree.
  memories.layerFilter = 'personal'
  await flushPromises()
  expect(headings()).toEqual([['wardn', '1']])
  memories.layerFilter = 'all'
  ui.orgInfo = null
  await flushPromises()
  expect(names()).toEqual(['notes', 'wardn'])
})

it('folds with the arrow and opens with the title', async () => {
  await start()
  expect(ids(section('wardn'))).toEqual(['r', 'k', 'l', 's', 'd', 'u'])
  await arrow('Fold Access keys').trigger('click')
  expect(arrow('Unfold Access keys').attributes('aria-expanded')).toBe('false')
  expect(row('l').exists()).toBe(false)
  expect(row('k').text()).toContain('1') // the count stays
  expect(memories.selected).toBeNull()

  await row('k').trigger('click')
  expect(memories.selected.id).toBe('k')
  await flushPromises()
  expect(row('k').attributes('aria-current')).toBe('true')
  expect(row('l').exists()).toBe(false)

  await arrow('Unfold Access keys').trigger('click')
  expect(arrow('Fold Access keys').attributes('aria-expanded')).toBe('true')
  expect(row('l').exists()).toBe(true)
})

it('folds a project, and keeps folds through a refresh and a change of view', async () => {
  await start()
  const toggle = () => section('notes').find('h2 button')
  await toggle().trigger('click')
  await arrow('Fold Storage').trigger('click')
  await refresh()
  const folded = () => {
    expect(toggle().attributes('aria-expanded')).toBe('false')
    expect(ids(section('notes'))).toEqual([])
    expect(arrow('Unfold Storage').exists()).toBe(true)
  }
  folded()
  w.unmount()
  await start()
  folded()
})

it('a fold in one tree leaves the same index in another tree alone', async () => {
  answers['notes workspace'] = { root_id: 'n1', nodes: [node('n1', 'First note', ['k']), node('k', 'Access keys', ['l']), node('l', 'Leaked keys')] }
  await start()
  await section('wardn').find('[aria-label="Fold Access keys"]').trigger('click')
  expect(section('notes').find('[aria-label="Fold Access keys"]').exists()).toBe(true)
})

it('keeps an index visible when only something under it matches', async () => {
  deep()
  await start()
  memories.searchQuery = 'what to do'
  await flushPromises()
  expect(ids()).toEqual(['r', 'k', 'l', 'd'])
  expect(headings()).toEqual([['wardn', '1']])
  await row('k').trigger('click')
  expect(memories.selected.id).toBe('k')

  // Matches under a folded index: folded still, with the count.
  await arrow('Fold Access keys').trigger('click')
  memories.searchQuery = 'to do'
  await flushPromises()
  expect(ids()).toEqual(['r', 'k'])
  expect(row('k').text()).toMatch(/Access keys\s*1/)

  // An index that matches by itself, with nothing under it left.
  memories.searchQuery = 'access'
  await flushPromises()
  expect(ids()).toEqual(['r', 'k'])
  expect(w.findAll('[aria-label$="fold Access keys"], [aria-label="Fold Access keys"]')).toHaveLength(0)
})

it('hides a project with no match, and shows only the chosen project', async () => {
  await start()
  memories.searchQuery = 'note'
  await flushPromises()
  expect(headings()).toEqual([['notes', '2']])
  memories.searchQuery = ''
  memories.projectFilter = 'wardn'
  await flushPromises()
  expect(headings()).toEqual([['wardn', '6']])
  expect(w.text()).not.toContain('in a project')
  memories.searchQuery = 'nothing has this'
  await flushPromises()
  expect(w.text()).toContain('No project memories match your search or filters.')
})

it('lists a project without a root, with the /memory-audit note', async () => {
  await start()
  expect(section('notes').text()).toContain('No index yet. Run /memory-audit in this project to build one.')
  expect(section('notes').text()).not.toContain('Not filed')
  expect(ids(section('notes'))).toEqual(['n1', 'n2'])
})

it('puts unreached memories under "Not filed under any index"', async () => {
  await start()
  const toggle = section('wardn').find('h3 button')
  expect(toggle.text()).toMatch(/Not filed under any index\s*1/)
  await toggle.trigger('click')
  expect(toggle.attributes('aria-expanded')).toBe('false')
  expect(row('u').exists()).toBe(false)
  memories.searchQuery = 'storage'
  await flushPromises()
  expect(w.text()).not.toContain('Not filed')
})

it('keeps the "filed under 2 indexes" marker on the row', async () => {
  await start()
  expect(row('d').text()).toContain('filed under 2 indexes')
  expect(row('l').text()).not.toContain('filed under')
})

it('counts memories in no project, with a link that shows them in the list', async () => {
  await start()
  expect(w.text()).toContain("1 memory isn't in a project.")
  memories.all.push(mem('p2', 'Likes coffee', null))
  await flushPromises()
  expect(w.text()).toContain("2 memories aren't in a project.")
  await w.findAll('button').find(b => b.text() === 'Show in the list').trigger('click')
  expect(ui.memoriesView).toBe('list')
  expect(ui.listGroupBy).toBe('project')
  expect(ui.listTarget).toBe('')
})

it('unfolds down to the target and focuses it', async () => {
  deep()
  await start()
  await arrow('Fold Leaked keys').trigger('click')
  await arrow('Fold Access keys').trigger('click')
  await section('wardn').find('h2 button').trigger('click')
  ui.treeTarget = 'd'
  await flushPromises()
  expect(document.activeElement).toBe(row('d').element)
  expect(scrolled.mock.calls).toEqual([['d', { block: 'nearest' }]])
  expect(ui.treeTarget).toBeNull()

  await section('wardn').find('h3 button').trigger('click')
  ui.treeTarget = 'u'
  await flushPromises()
  expect(document.activeElement).toBe(row('u').element)
})

it('a target waits for its own project, not for the others', async () => {
  let answer
  api.getProjectTree.mockImplementation(p => (p === 'wardn' ? new Promise(done => { answer = done }) : new Promise(() => {})))
  ui.treeTarget = 'd'
  await start()
  expect(ui.treeTarget).toBe('d')
  answer(answers['wardn workspace'])
  await flushPromises()
  expect(document.activeElement).toBe(row('d').element)
  expect(ui.treeTarget).toBeNull()
})

it('drops a target that no tree shows', async () => {
  await start()
  for (const id of ['p', 'unknown']) {
    ui.treeTarget = id
    await flushPromises()
    expect(ui.treeTarget, id).toBeNull()
  }
  memories.searchQuery = 'storage'
  ui.treeTarget = 'l'
  await flushPromises()
  expect(ui.treeTarget).toBeNull()

  memories.searchQuery = ''
  api.getProjectTree.mockRejectedValue(new Error('no'))
  answers = {}
  w.unmount()
  setActivePinia(createPinia())
  memories = useMemoriesStore()
  ui = useUiStore()
  memories.all = MEMORIES()
  ui.treeTarget = 'l'
  await start()
  expect(ui.treeTarget).toBeNull()
})

it('shows the open memory without taking focus, and a refresh leaves folds and scrolling alone', async () => {
  deep()
  memories.select(memories.all.find(m => m.id === 'd'))
  ui.treeFolded.add('workspace k wardn')
  await start()
  expect(row('d').exists()).toBe(true)
  expect(document.activeElement).toBe(document.body)
  expect(scrolled).toHaveBeenCalledTimes(1)
  await arrow('Fold Access keys').trigger('click')
  await refresh()
  expect(row('d').exists()).toBe(false)
  expect(scrolled).toHaveBeenCalledTimes(1)
})

it('a memory in the trees of two projects stays where it was opened', async () => {
  answers['notes workspace'] = { root_id: 'n1', nodes: [node('n1', 'First note', ['s']), node('s', 'Storage')] }
  await start()
  const inNotes = () => section('notes').find('[data-memory-id="s"]')
  await inNotes().trigger('click')
  await flushPromises()
  expect(await w.vm.unfoldTo('s')).toBe(inNotes().element)
  ui.treeTarget = 's'
  await flushPromises()
  expect(document.activeElement).toBe(section('wardn').find('[data-memory-id="s"]').element)
  // Opened from elsewhere: its own project.
  memories.select(memories.all.find(m => m.id === 'k'))
  expect(await w.vm.unfoldTo('l')).toBe(section('wardn').find('[data-memory-id="l"]').element)
})

it('a refresh keeps focus on the row, also when it moves to another index', async () => {
  deep()
  await start()
  row('d').element.focus()
  const el = row('d').element
  await refresh()
  expect(document.activeElement).toBe(el)

  answers = TREES()
  answers['wardn workspace'].nodes.find(n => n.id === 'l').pointers = []
  await refresh()
  expect(row('d').element).not.toBe(el)
  expect(document.activeElement).toBe(row('d').element)
  expect(scrolled).not.toHaveBeenCalled()

  // Deleted elsewhere: its project.
  memories.all = memories.all.filter(m => m.id !== 'd')
  await flushPromises()
  expect(document.activeElement).toBe(section('wardn').find('h2 button').element)
})

it('shows one project\'s error with Retry, and the other projects', async () => {
  api.getProjectTree.mockImplementation(async (p, layer) => {
    if (p === 'wardn') throw new Error('database is locked')
    return answers[`${p} ${layer}`]
  })
  await start()
  expect(section('wardn').text()).toContain('database is locked')
  expect(ids()).toEqual(['n1', 'n2'])
  // Projects coming and going while typing ask nothing again.
  const asked = api.getProjectTree.mock.calls.length
  for (const q of ['note', 'storage', '']) {
    memories.searchQuery = q
    await flushPromises()
  }
  expect(api.getProjectTree).toHaveBeenCalledTimes(asked)

  let answer
  api.getProjectTree.mockImplementation(() => new Promise(done => { answer = done }))
  const retry = section('wardn').findAll('button').find(b => b.text() === 'Retry')
  retry.element.focus()
  await retry.trigger('click')
  expect(section('wardn').find('[role="status"]').text()).toBe('Loading…')
  expect(document.activeElement).toBe(retry.element)
  answer(answers['wardn workspace'])
  await flushPromises()
  expect(section('wardn').text()).not.toContain('database is locked')
  expect(ids(section('wardn'))).toContain('r')
  expect(document.activeElement).toBe(section('wardn').find('h2 button').element)
})

it('loads only the visible projects, and none while another page shows', async () => {
  memories.projectFilter = 'notes'
  ui.activeView = 'analytics'
  await start()
  await refresh()
  expect(api.getProjectTree).not.toHaveBeenCalled()
  ui.activeView = 'memories'
  await flushPromises()
  expect(api.getProjectTree.mock.calls).toEqual([['notes', 'workspace']])
  memories.projectFilter = null
  await flushPromises()
  expect(api.getProjectTree.mock.calls.slice(1)).toEqual([['wardn', 'workspace']])
})
