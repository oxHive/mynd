import { beforeEach, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'

const { listMemories, getMemory, createMemory, patchMemory, patchEdge, deleteAllMemories, deleteMemory } = vi.hoisted(() => ({
  listMemories: vi.fn(), getMemory: vi.fn(), createMemory: vi.fn(), patchMemory: vi.fn(), patchEdge: vi.fn(),
  deleteAllMemories: vi.fn(), deleteMemory: vi.fn(),
}))
vi.mock('../api/memories.js', () => ({ listMemories, getMemory, createMemory, patchMemory, deleteAllMemories, deleteMemory }))
vi.mock('../api/edges.js', () => ({ patchEdge }))

import { useGraphStore } from './graph.js'
import { useMemoriesStore } from './memories.js'
import { useUiStore } from './ui.js'

let server, memories, graph

const memory = (id, content) => ({ id, title: id, content, tags: [], layer: 'workspace' })
const edge = (id, target) => ({
  id, source_id: 'm1', target_id: target, relationship: 'sibling', link_text: target, status: 'pending',
})
const list = () => ({ memories: Object.values(structuredClone(server)) })
const patch = (id, body) => structuredClone(Object.assign(server[id], JSON.parse(JSON.stringify(body))))

const create = (body) => { // m4, then m5
  const id = `m${Object.keys(server).length + 1}`
  const { tags, ...rest } = JSON.parse(JSON.stringify(body))
  server[id] = { ...memory(id, ''), ...rest, tags: [...new Set(tags.map(t => t.toLowerCase()))].sort() }
  return { id }
}
const byId = id => memories.all.find(m => m.id === id)

// The server handles the next call at once, but its answer waits for the returned function.
function holdResponse(mock, handle) {
  let release
  const gate = new Promise(resolve => { release = resolve })
  mock.mockImplementationOnce(async (...args) => {
    const answer = handle(...args)
    await gate
    return answer
  })
  return release
}

beforeEach(async () => {
  localStorage.clear()
  vi.resetAllMocks()
  setActivePinia(createPinia())
  server = { m1: memory('m1', 'saved'), m2: memory('m2', 'two'), m3: memory('m3', 'three') }
  listMemories.mockImplementation(async () => list())
  getMemory.mockImplementation(async id => {
    if (!server[id]) throw Object.assign(new Error('404'), { status: 404 })
    return structuredClone(server[id])
  })
  createMemory.mockImplementation(async body => create(body))
  patchMemory.mockImplementation(async (id, body) => patch(id, body))
  patchEdge.mockResolvedValue({})
  memories = useMemoriesStore()
  graph = useGraphStore()
  await memories.fetchAll()
  graph.edges = [{ ...edge('e1', 'm2'), link_text: 'two' }, edge('e2', 'm3')]
})

it('adds the link to an open unsaved edit, with no conflict', async () => {
  memories.select(memories.all[0])
  memories.draft.content = 'my edit'
  expect(await graph.resolveEdge('e1', 'active')).toBe(true)
  expect(memories.draft.content).toBe('my edit\n\nSee also: [two](sibling:m2)')
  expect(memories.selected.content).toBe('saved\n\nSee also: [two](sibling:m2)')
  expect(memories.conflict).toBeNull()
  expect(memories.dirty).toBe(true)
  await memories.save()
  expect(server.m1.content).toContain('my edit')
  expect(server.m1.content).toContain('(sibling:m2)')
})

it('an open memory without edits takes the new text and stays clean', async () => {
  memories.select(memories.all[0])
  await graph.resolveEdge('e1', 'active')
  expect(memories.draft.content).toBe('saved\n\nSee also: [two](sibling:m2)')
  expect(memories.dirty).toBe(false)
})

it('adds the link to an edit that was set aside', async () => {
  memories.select(memories.all[0])
  memories.draft.content = 'my edit'
  memories.select(memories.all[1])
  await graph.resolveEdge('e1', 'active')
  expect(JSON.parse(localStorage.getItem('mynd.memories.drafts')).m1.content).toContain('(sibling:m2)')
  memories.select(memories.all.find(m => m.id === 'm1'))
  expect(memories.draft.content).toBe('my edit\n\nSee also: [two](sibling:m2)')
})

it('a link already in the saved text is only added to the edit that lacks it', async () => {
  server.m1.content = 'saved\n\nSee also: [two](sibling:m2)'
  await memories.fetchAll()
  memories.select(memories.all[0])
  memories.draft.content = 'my edit'
  await graph.resolveEdge('e1', 'active')
  expect(patchMemory).not.toHaveBeenCalled()
  expect(memories.draft.content).toBe('my edit\n\nSee also: [two](sibling:m2)')
})

it('accept all keeps both links when they start from the same memory', async () => {
  await graph.acceptAllPending()
  expect(server.m1.content).toContain('(sibling:m2)')
  expect(server.m1.content).toContain('(sibling:m3)')
})

it('two suggestions accepted by hand at the same time keep both links', async () => {
  await Promise.all([graph.resolveEdge('e1', 'active'), graph.resolveEdge('e2', 'active')])
  expect(server.m1.content).toContain('(sibling:m2)')
  expect(server.m1.content).toContain('(sibling:m3)')
})

it('accept all goes on when one suggestion fails', async () => {
  patchEdge.mockRejectedValueOnce(new Error('offline'))
  await graph.acceptAllPending()
  expect(graph.pendingEdges.map(e => e.id)).toEqual(['e1'])
  expect(server.m1.content).toContain('(sibling:m3)')
})

it('accept all leaves out a suggestion rejected while it runs', async () => {
  const release = holdResponse(patchEdge, () => ({}))
  const accepting = graph.acceptAllPending()
  await graph.resolveEdge('e2', 'rejected')
  release()
  await accepting
  expect(graph.edges.map(e => e.status)).toEqual(['active', 'rejected'])
})

it('a refresh that lands while accepting shows no conflict', async () => {
  memories.select(memories.all[0])
  memories.draft.content = 'my edit'
  const release = holdResponse(patchMemory, patch)
  const accepting = graph.resolveEdge('e1', 'active')
  await vi.waitFor(() => expect(patchMemory).toHaveBeenCalled())
  const refreshing = memories.refreshSilently()
  await new Promise(resolve => setTimeout(resolve)) // time for a list to arrive before the answer
  release()
  await Promise.all([accepting, refreshing])
  expect(memories.conflict).toBeNull()
  expect(memories.draft.content).toContain('(sibling:m2)')
})

it('a refresh that started before the accept and answers after it shows no conflict', async () => {
  memories.select(memories.all[0])
  memories.draft.content = 'my edit'
  const release = holdResponse(listMemories, list)
  listMemories.mockClear()
  const refreshing = memories.refreshSilently()
  await vi.waitFor(() => expect(listMemories).toHaveBeenCalled())
  await graph.resolveEdge('e1', 'active')
  release()
  await refreshing
  expect(memories.conflict).toBeNull()
  expect(memories.draft.content).toContain('(sibling:m2)')
  expect(memories.all[0].content).toContain('(sibling:m2)')
})

it('a change made elsewhere still shows the banner, and accepting keeps it', async () => {
  memories.select(memories.all[0])
  memories.draft.content = 'my edit'
  server.m1.content = 'changed elsewhere'
  await memories.refreshSilently()
  await graph.resolveEdge('e1', 'active')
  expect(memories.conflict.content).toBe('changed elsewhere\n\nSee also: [two](sibling:m2)')
  expect(memories.draft.content).toContain('my edit')
  expect(memories.draft.content).toContain('(sibling:m2)')
})

it.each([
  ['types', () => { memories.draft.content = 'my edit' }, 'my edit\n\nSee also: [two](sibling:m2)'],
  ['switches memory', () => {
    memories.draft.content = 'my edit'
    memories.select(memories.all[1])
  }, 'my edit\n\nSee also: [two](sibling:m2)'],
  ['discards', () => {
    memories.draft.content = 'my edit'
    memories.resetDraft()
  }, 'saved\n\nSee also: [two](sibling:m2)'],
])('the draft is right when the user %s before the answer arrives', async (_, act, expected) => {
  memories.select(memories.all[0])
  const release = holdResponse(patchMemory, patch)
  const accepting = graph.resolveEdge('e1', 'active')
  await vi.waitFor(() => expect(patchMemory).toHaveBeenCalled())
  act()
  release()
  await accepting
  memories.select(memories.all.find(m => m.id === 'm1'))
  expect(memories.draft.content).toBe(expected)
  expect(memories.conflict).toBeNull()
})

it('saving while a suggestion is being accepted keeps the edit and the link', async () => {
  memories.select(memories.all[0])
  memories.draft.content = 'my edit'
  const release = holdResponse(patchMemory, patch)
  const accepting = graph.resolveEdge('e1', 'active')
  await vi.waitFor(() => expect(patchMemory).toHaveBeenCalled())
  const saving = memories.save()
  release()
  expect(await saving).toBe(true)
  await accepting
  expect(server.m1.content).toBe('my edit\n\nSee also: [two](sibling:m2)')
})

it('accepting while a save is on its way keeps the edit and the link', async () => {
  memories.select(memories.all[0])
  memories.draft.content = 'my edit'
  const release = holdResponse(patchMemory, patch)
  const saving = memories.save()
  const accepting = graph.resolveEdge('e1', 'active')
  release()
  await Promise.all([saving, accepting])
  expect(server.m1.content).toBe('my edit\n\nSee also: [two](sibling:m2)')
})

it.each([
  ['active', 'Could not accept the suggestion'],
  ['rejected', 'Could not reject the suggestion'],
])('a failed change to %s keeps the suggestion and says so', async (status, message) => {
  patchEdge.mockRejectedValueOnce(new Error('offline'))
  expect(await graph.resolveEdge('e1', status)).toBe(false)
  expect(graph.pendingEdges.map(e => e.id)).toContain('e1')
  expect(useUiStore().toast.message).toBe(message)
})

it('says so when the connection was accepted but its link could not be added', async () => {
  memories.select(memories.all[0])
  memories.draft.content = 'my edit'
  patchMemory.mockRejectedValueOnce(new Error('offline'))
  expect(await graph.resolveEdge('e1', 'active')).toBe(false)
  expect(graph.edges[0].status).toBe('active')
  expect(memories.draft.content).toBe('my edit')
  expect(useUiStore().toast.message).toBe('Connection accepted, but its link could not be added to the text')
  await memories.save() // a failed write does not block the next one
  expect(server.m1.content).toBe('my edit')
})

it.each([
  ['title', 'renamed elsewhere'],
  ['tags', ['added:elsewhere']],
])('a changed %s that arrives with the accept shows the banner', async (field, value) => {
  memories.select(byId('m1'))
  memories.draft.content = 'my edit'
  server.m1[field] = value
  await graph.resolveEdge('e1', 'active')
  expect(memories.conflict?.[field]).toEqual(value)
  expect(memories.selected.content).toBe('saved')
  expect(memories.draft.content).toBe('my edit\n\nSee also: [two](sibling:m2)')
})

async function startSaving(content) {
  memories.select(byId('m1'))
  memories.draft.content = content
  const release = holdResponse(patchMemory, patch)
  const saving = memories.save()
  await vi.waitFor(() => expect(patchMemory).toHaveBeenCalled())
  return async () => {
    release()
    expect(await saving).toBe(true)
  }
}

it('switching memory while a save runs leaves the other memory alone', async () => {
  const finish = await startSaving('my edit')
  memories.select(byId('m2'))
  memories.draft.content = 'other edit'
  await finish()
  expect(memories.all.map(m => [m.id, m.content])).toEqual([['m1', 'my edit'], ['m2', 'two'], ['m3', 'three']])
  expect(memories.selected.id).toBe('m2')
  expect(memories.selected.content).toBe('two')
  expect(memories.draft.content).toBe('other edit')
  expect(memories.isDraft('m1')).toBe(false)
})

it('text typed while a save runs and then set aside is kept', async () => {
  const finish = await startSaving('my edit')
  memories.draft.content = 'my edit, longer'
  memories.select(byId('m2'))
  await finish()
  expect(memories.selected.id).toBe('m2')
  memories.select(byId('m1'))
  expect(memories.selected.content).toBe('my edit')
  expect(memories.draft.content).toBe('my edit, longer')
})

it('text typed while a save runs stays as an unsaved edit', async () => {
  const finish = await startSaving('my edit')
  memories.draft.content = 'my edit, longer'
  await finish()
  expect(memories.selected.content).toBe('my edit')
  expect(memories.draft.content).toBe('my edit, longer')
  expect(memories.dirty).toBe(true)
})

async function startCreating() {
  memories.startNew()
  Object.assign(memories.draft, { title: 'new', content: 'first' })
  const release = holdResponse(createMemory, create)
  const saving = memories.save()
  await vi.waitFor(() => expect(createMemory).toHaveBeenCalled())
  return async () => {
    release()
    expect(await saving).toBe(true)
  }
}

it('a new memory opens as saved', async () => {
  await (await startCreating())()
  expect(memories.selected.id).toBe('m4')
  expect(memories.creatingNew).toBe(false)
  expect(memories.dirty).toBe(false)
  expect(memories.hasNewDraft).toBe(false)
})

it('text typed while a new memory is created stays as an unsaved edit of it', async () => {
  const finish = await startCreating()
  memories.draft.content = 'first, longer'
  await finish()
  expect(memories.creatingNew).toBe(false)
  expect(memories.selected.content).toBe('first')
  expect(memories.draft.content).toBe('first, longer')
  expect(memories.dirty).toBe(true)
  expect(memories.hasNewDraft).toBe(false)
})

it.each([
  ['unchanged is removed', 'first', false],
  ['changed becomes an edit of the created memory', 'first, longer', true],
])('opening another memory during a create stays there, and a new draft left %s', async (_, content, edited) => {
  const finish = await startCreating()
  memories.draft.content = content
  memories.select(byId('m2'))
  await finish()
  expect(memories.selected.id).toBe('m2')
  expect(byId('m4').content).toBe('first')
  expect(memories.hasNewDraft).toBe(false)
  expect(memories.isDraft('m4')).toBe(edited)
  memories.select(byId('m4'))
  expect(memories.draft.content).toBe(content)
  expect(memories.dirty).toBe(edited)
})

it('a refresh that started before a create does not close the new memory', async () => {
  const release = holdResponse(listMemories, list)
  listMemories.mockClear()
  const refreshing = memories.refreshSilently()
  await vi.waitFor(() => expect(listMemories).toHaveBeenCalled())
  await (await startCreating())()
  release()
  await refreshing
  expect(memories.selected?.id).toBe('m4')
})

it('a save that waits its turn still goes through after switching memory', async () => {
  memories.select(byId('m1'))
  memories.draft.content = 'my edit'
  const release = holdResponse(patchMemory, patch)
  const accepting = graph.resolveEdge('e1', 'active')
  await vi.waitFor(() => expect(patchMemory).toHaveBeenCalled())
  const saving = memories.save()
  memories.select(byId('m2'))
  release()
  expect(await saving).toBe(true)
  await accepting
  expect(server.m1.content).toBe('my edit\n\nSee also: [two](sibling:m2)')
  expect(memories.selected.id).toBe('m2')
  expect(memories.isDraft('m1')).toBe(false)
})

it('a save that waits its turn does nothing once the edit was discarded', async () => {
  memories.select(byId('m1'))
  memories.draft.content = 'my edit'
  const release = holdResponse(patchMemory, patch)
  const accepting = graph.resolveEdge('e1', 'active')
  await vi.waitFor(() => expect(patchMemory).toHaveBeenCalled())
  const saving = memories.save()
  memories.resetDraft()
  release()
  expect(await saving).toBe(false)
  await accepting
  expect(server.m1.content).toBe('saved\n\nSee also: [two](sibling:m2)')
})

it('leaving a new draft and coming back during its create still opens it as saved', async () => {
  const finish = await startCreating()
  memories.select(byId('m2'))
  memories.startNew()
  await finish()
  expect(memories.selected?.id).toBe('m4')
  expect(memories.dirty).toBe(false)
  expect(memories.hasNewDraft).toBe(false)
})

it('a memory that is not in the list still gets its link', async () => {
  memories.all = []
  expect(await graph.resolveEdge('e1', 'active')).toBe(true)
  expect(server.m1.content).toBe('saved\n\nSee also: [two](sibling:m2)')
  expect(memories.all).toEqual([])
})

it('says so when the memory could not be read', async () => {
  getMemory.mockRejectedValueOnce(new Error('offline'))
  expect(await graph.resolveEdge('e1', 'active')).toBe(false)
  expect(patchMemory).not.toHaveBeenCalled()
  expect(useUiStore().toast.message).toBe('Connection accepted, but its link could not be added to the text')
})

it('text changed elsewhere before any refresh is kept, and shows the banner over an edit', async () => {
  memories.select(byId('m1'))
  memories.draft.content = 'my edit'
  server.m1.content = 'changed elsewhere'
  await graph.resolveEdge('e1', 'active')
  expect(server.m1.content).toBe('changed elsewhere\n\nSee also: [two](sibling:m2)')
  expect(memories.conflict?.content).toBe(server.m1.content)
  expect(memories.selected.content).toBe('saved')
  expect(memories.draft.content).toBe('my edit\n\nSee also: [two](sibling:m2)')
})

it('text changed elsewhere before any refresh is taken when there is no edit', async () => {
  memories.select(byId('m1'))
  server.m1.content = 'changed elsewhere'
  await graph.resolveEdge('e1', 'active')
  expect(memories.draft.content).toBe('changed elsewhere\n\nSee also: [two](sibling:m2)')
  expect(memories.dirty).toBe(false)
  expect(memories.conflict).toBeNull()
})

it('a list newer than the open memory still shows the banner on accept', async () => {
  memories.select(byId('m1'))
  memories.draft.content = 'my edit'
  server.m1.content = 'changed elsewhere'
  await memories.fetchAll()
  await graph.resolveEdge('e1', 'active')
  expect(memories.conflict?.content).toBe('changed elsewhere\n\nSee also: [two](sibling:m2)')
})

it('undoing to the old text during a save and switching memory keeps the undo', async () => {
  const finish = await startSaving('my edit')
  memories.draft.content = 'saved'
  await nextTick() // the store looks at each change on its own
  memories.select(byId('m2'))
  await finish()
  memories.select(byId('m1'))
  expect(memories.selected.content).toBe('my edit')
  expect(memories.draft.content).toBe('saved')
  expect(memories.dirty).toBe(true)
})

it('switching memory during a save that then fails keeps the edit', async () => {
  memories.select(byId('m1'))
  memories.draft.content = 'my edit'
  let fail
  patchMemory.mockImplementationOnce(() => new Promise((_, reject) => { fail = reject }))
  const saving = memories.save()
  await vi.waitFor(() => expect(patchMemory).toHaveBeenCalled())
  memories.select(byId('m2'))
  fail(new Error('offline'))
  await expect(saving).rejects.toThrow('offline')
  memories.select(byId('m1'))
  expect(memories.draft.content).toBe('my edit')
})

it.each([
  ['stays open', () => {}],
  ['is set aside', () => memories.select(byId('m2'))],
  ['is left for another new memory', () => memories.startNew()],
])('text typed into a memory created in the background is kept when it %s', async (_, leave) => {
  const finish = await startCreating()
  memories.select(byId('m2'))
  listMemories.mockClear()
  const releaseList = holdResponse(listMemories, list)
  const finishing = finish()
  await vi.waitFor(() => expect(getMemory.mock.calls.length + listMemories.mock.calls.length).toBeGreaterThan(0))
  const refreshing = memories.refreshSilently()
  await vi.waitFor(() => expect(byId('m4')).toBeTruthy()) // as soon as the user can see it
  memories.select(byId('m4'))
  memories.draft.content = 'typed here'
  leave()
  releaseList()
  await Promise.all([finishing, refreshing])
  if (memories.creatingNew) expect(memories.draft.content).toBe('')
  memories.select(byId('m4'))
  expect(memories.draft.content).toBe('typed here')
  expect(memories.selected.content).toBe('first')
  expect(memories.all.filter(m => m.id === 'm4')).toHaveLength(1)
  expect(memories.conflict).toBeNull()
})

it('a create whose follow-up read fails cannot be saved twice', async () => {
  memories.startNew()
  Object.assign(memories.draft, { title: ' new ', content: 'first', tags: ['Topic:b', 'topic:a', 'topic:B'] })
  getMemory.mockRejectedValueOnce(new Error('offline'))
  listMemories.mockRejectedValueOnce(new Error('offline'))
  await memories.save().catch(() => {})
  await memories.save().catch(() => {})
  expect(Object.keys(server)).toEqual(['m1', 'm2', 'm3', 'm4'])
  expect(memories.hasNewDraft).toBe(false)
  expect(memories.selected).toMatchObject({
    id: 'm4', title: 'new', content: 'first', tags: ['topic:a', 'topic:b'], layer: 'workspace',
  })
  expect(memories.dirty).toBe(false)
})

const stored = () => JSON.parse(localStorage.getItem('mynd.memories.drafts') ?? '{}')
const link = '\n\nSee also: [two](sibling:m2)'

function editM1() {
  memories.select(byId('m1'))
  memories.draft.content = 'my edit'
}
async function changeOutside(content = 'changed elsewhere') {
  server.m1.content = content
  await memories.refreshSilently()
}
async function setAsideThenChanged() {
  editM1()
  memories.select(byId('m2'))
  await changeOutside()
  memories.select(byId('m1'))
}
function expectBanner(content = 'changed elsewhere') {
  expect(memories.conflict?.content).toBe(content)
  expect(memories.selected).toMatchObject({ id: 'm1', content: 'saved' })
  expect(memories.draft.content).toBe('my edit')
  expect(memories.dirty).toBe(true)
}

it.each([
  ['closing it', () => memories.select(null), () => memories.select(byId('m1'))],
  ['opening another', () => memories.select(byId('m2')), () => memories.select(byId('m1'))],
  ['going back', () => memories.goBack(), () => memories.select(byId('m1'))],
  ['going back to it', () => memories.select(byId('m3')), () => memories.goBack()],
  ['starting a new one', () => memories.startNew(), () => memories.select(byId('m1'))],
])('a conflict is still there after leaving by %s, and saving sends nothing', async (_, leave, comeBack) => {
  memories.select(byId('m2'))
  editM1()
  await changeOutside()
  expectBanner()
  leave()
  expect(memories.conflict).toBeNull()
  comeBack()
  expectBanner()
  expect(await memories.save()).toBe(false)
  expect(patchMemory).not.toHaveBeenCalled()
})

it('a memory changed elsewhere while its edit is set aside shows the banner when opened', async () => {
  await setAsideThenChanged()
  expectBanner()
})

it('so does one changed before a page reload', async () => {
  editM1()
  await nextTick()
  server.m1.content = 'changed elsewhere'
  setActivePinia(createPinia())
  memories = useMemoriesStore()
  await memories.fetchAll()
  memories.select(byId('m1'))
  expectBanner()
})

it('an edit stored without the text it was based on opens as before', async () => {
  localStorage.setItem('mynd.memories.drafts', JSON.stringify({ m1: { title: 'm1', content: 'my edit', tags: [] } }))
  setActivePinia(createPinia())
  memories = useMemoriesStore()
  await memories.fetchAll()
  memories.select(byId('m1'))
  expect(memories.draft.content).toBe('my edit')
  expect(memories.conflict).toBeNull()
})

it.each([
  ['set aside', () => memories.select(byId('m2'))],
  ['open', () => {}],
])('a change elsewhere that is undone there raises no banner, edit %s', async (_, leave) => {
  editM1()
  leave()
  await changeOutside()
  await changeOutside('saved')
  if (memories.selected.id !== 'm1') memories.select(byId('m1'))
  expect(memories.conflict).toBeNull()
  expect(memories.draft.content).toBe('my edit')
})

it('a link added to an edit set aside raises no banner', async () => {
  editM1()
  memories.select(byId('m2'))
  await graph.resolveEdge('e1', 'active')
  memories.select(byId('m1'))
  expect(memories.conflict).toBeNull()
  expect(memories.selected.content).toBe('saved' + link)
  expect(memories.draft.content).toBe('my edit' + link)
})

it('a real change found while adding that link does', async () => {
  editM1()
  memories.select(byId('m2'))
  server.m1.content = 'changed elsewhere'
  await graph.resolveEdge('e1', 'active')
  memories.select(byId('m1'))
  expect(memories.conflict?.content).toBe('changed elsewhere' + link)
  expect(memories.draft.content).toBe('my edit' + link)
  patchMemory.mockClear()
  expect(await memories.save()).toBe(false)
  expect(patchMemory).not.toHaveBeenCalled()
})

it('a save that waits its turn sends nothing once a change elsewhere is known, also after leaving', async () => {
  editM1()
  server.m1.content = 'changed elsewhere'
  const release = holdResponse(patchMemory, patch)
  const accepting = graph.resolveEdge('e1', 'active')
  await vi.waitFor(() => expect(patchMemory).toHaveBeenCalled())
  const saving = memories.save()
  memories.select(byId('m2'))
  release()
  expect(await saving).toBe(false)
  await accepting
  expect(server.m1.content).toBe('changed elsewhere' + link)
  memories.select(byId('m1'))
  expect(memories.conflict?.content).toBe('changed elsewhere' + link)
})

it.each([
  ['before the answer', true], ['after the answer', false],
])('text typed during a save raises no banner after leaving %s', async (_, early) => {
  const finish = await startSaving('my edit')
  memories.draft.content = 'my edit, longer'
  if (early) memories.select(byId('m2'))
  await finish()
  if (!early) memories.select(byId('m2'))
  await memories.refreshSilently()
  memories.select(byId('m1'))
  expect(memories.conflict).toBeNull()
  expect(memories.selected.content).toBe('my edit')
  expect(memories.draft.content).toBe('my edit, longer')
  expect(await memories.save()).toBe(true)
  expect(server.m1.content).toBe('my edit, longer')
})

it.each([
  ['before the answer', true], ['after the answer', false],
])('text typed while a new memory is created is based on that memory, left %s', async (_, early) => {
  const finish = await startCreating()
  memories.draft.content = 'first, longer'
  if (early) memories.select(byId('m2'))
  await finish()
  if (!early) memories.select(byId('m2'))
  memories.select(byId('m4'))
  expect(memories.conflict).toBeNull()
  expect(memories.dirty).toBe(true)
  memories.select(byId('m2'))
  server.m4.content = 'changed elsewhere'
  await memories.refreshSilently()
  memories.select(byId('m4'))
  expect(memories.conflict?.content).toBe('changed elsewhere')
  expect(memories.draft.content).toBe('first, longer')
})

it('the text an edit was based on is never sent', async () => {
  editM1()
  memories.select(byId('m2'))
  memories.select(byId('m1'))
  await memories.save()
  expect(patchMemory).toHaveBeenCalledWith('m1', { title: 'm1', content: 'my edit', tags: [] })
  await nextTick()
  expect(stored()).toEqual({})
})

it.each([
  ['loading the latest', () => memories.resolveConflictLoadLatest(), 'changed elsewhere'],
  ['keeping mine', () => memories.resolveConflictKeepMine(), 'my edit'],
  ['discarding', () => memories.resetDraft(), 'changed elsewhere'],
])('a restored conflict ends by %s, for good', async (_, resolve, text) => {
  await setAsideThenChanged()
  resolve()
  for (let i = 0; i < 2; i++) {
    expect(memories.conflict).toBeNull()
    expect(memories.selected.content).toBe('changed elsewhere')
    expect(memories.draft.content).toBe(text)
    await nextTick()
    expect(Object.keys(stored())).toEqual(text === 'my edit' ? ['m1'] : [])
    memories.select(byId('m2'))
    memories.select(byId('m1'))
  }
  expect(await memories.save()).toBe(text === 'my edit')
  expect(server.m1.content).toBe(text)
})

it('discarding during a live conflict shows the latest text, not the old one', async () => {
  editM1()
  await changeOutside()
  memories.resetDraft()
  expect(memories.selected.content).toBe('changed elsewhere')
  expect(memories.draft.content).toBe('changed elsewhere')
  expect(memories.conflict).toBeNull()
})

it.each([
  ['an edit', () => editM1()],
  ['a new memory', () => { memories.startNew(); memories.draft.content = 'my text' }],
])('deleting all memories leaves nothing of %s in storage', async (_, type) => {
  type()
  await nextTick()
  expect(Object.keys(stored())).toHaveLength(1)
  await memories.clearAll()
  await nextTick()
  expect(stored()).toEqual({})
})

it.each(['open', 'set aside'])('deleting all memories keeps an edit of an org memory, %s', async how => {
  server.m1.layer = 'org'
  await memories.fetchAll()
  editM1()
  await nextTick()
  const edited = memories.draft.content
  if (how === 'set aside') memories.select(byId('m2'))
  await memories.clearAll()
  memories.select(byId('m1'))
  expect(memories.draft.content).toBe(edited)
  expect(Object.keys(stored())).toEqual(['m1'])
})

it('opens, switches and closes memories when the browser stores nothing', () => {
  const full = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => { throw new Error('full') })
  try {
    memories.select(byId('m1'))
    memories.select(byId('m2'))
    expect(memories.selected.id).toBe('m2')
    memories.select(null)
    expect(memories.selected).toBeNull()
  } finally {
    full.mockRestore()
  }
})

it('the New button loses its draft mark when the memory is created after closing', async () => {
  memories.startNew()
  Object.assign(memories.draft, { title: 'new', content: 'text' })
  await nextTick()
  expect(memories.hasNewDraft).toBe(true)
  const release = holdResponse(createMemory, create)
  const saved = memories.save()
  memories.select(null)
  expect(memories.hasNewDraft).toBe(true)
  release()
  await saved
  expect(memories.hasNewDraft).toBe(false)
})

const deleteOutside = async (id = 'm1') => {
  delete server[id]
  await memories.refreshSilently()
}

it('a memory deleted elsewhere keeps its open edit, and saving creates it again', async () => {
  server.m1.layer = 'personal'
  await memories.fetchAll()
  editM1()
  await nextTick()
  await deleteOutside()
  expect(memories.selected).toMatchObject({ id: 'm1', deleted: true, content: 'saved' })
  expect(memories.draft.content).toBe('my edit')
  expect(memories.conflict).toBeNull()
  createMemory.mockImplementationOnce(async body => { server.m9 = { ...memory('m9', ''), ...structuredClone(body) }; return { id: 'm9' } })
  expect(await memories.save()).toBe(true)
  expect(server.m9).toMatchObject({ title: 'm1', content: 'my edit', layer: 'personal' })
  expect(memories.selected.id).toBe('m9')
  expect(memories.dirty).toBe(false)
  expect(memories.all.map(m => m.id).sort()).toEqual(['m2', 'm3', 'm9'])
  expect(stored()).toEqual({})
  expect(patchMemory).not.toHaveBeenCalled()
})

it('a set-aside edit of a deleted memory can be opened, also after a reload', async () => {
  server.m1.layer = 'personal'
  await memories.fetchAll()
  editM1()
  await nextTick()
  memories.select(byId('m2'))
  delete server.m1
  setActivePinia(createPinia())
  memories = useMemoriesStore()
  await memories.fetchAll()
  expect(byId('m1')).toMatchObject({ deleted: true, title: 'm1', layer: 'personal' })
  memories.select(byId('m1'))
  expect(memories.draft.content).toBe('my edit')
  expect(memories.dirty).toBe(true)
})

it.each([
  ['resetting', () => memories.resetDraft()],
  ['deleting', () => memories.remove('m1')],
])('%s the edit of a deleted memory lets it go', async (_, act) => {
  editM1()
  await nextTick()
  await deleteOutside()
  await act()
  await nextTick()
  expect(memories.selected).toBeNull()
  expect(byId('m1')).toBeUndefined()
  expect(stored()).toEqual({})
  expect(deleteMemory).not.toHaveBeenCalled()
  await memories.refreshSilently()
  expect(byId('m1')).toBeUndefined()
})

it('a deleted memory without an edit goes away', async () => {
  memories.select(byId('m1'))
  await deleteOutside()
  expect(memories.selected).toBeNull()
  expect(byId('m1')).toBeUndefined()
})

it('a memory that comes back is no longer marked as deleted', async () => {
  editM1()
  await nextTick()
  const m1 = structuredClone(server.m1)
  await deleteOutside()
  server.m1 = m1
  await memories.refreshSilently()
  expect(memories.selected.deleted).toBeUndefined()
  expect(memories.draft.content).toBe('my edit')
})

it('an edit of a memory the list left out is not taken for deleted', async () => {
  editM1()
  await nextTick()
  listMemories.mockImplementation(async () => ({ memories: list().memories.filter(m => m.id !== 'm1') }))
  await memories.refreshSilently()
  expect(memories.selected.id).toBe('m1')
  expect(memories.selected.deleted).toBeUndefined()
  getMemory.mockRejectedValue(new Error('offline'))
  await memories.refreshSilently()
  expect(memories.selected.id).toBe('m1')
  expect(memories.selected.deleted).toBeUndefined()
})

it('deleting a memory with an unsaved edit never brings it back', async () => {
  editM1()
  await nextTick()
  const release = holdResponse(deleteMemory, id => { delete server[id] })
  const removed = memories.remove('m1')
  await nextTick()
  const refreshed = memories.refreshSilently() // the server's event arrives before the answer
  await nextTick()
  expect(memories.selected.deleted).toBeUndefined()
  release()
  await Promise.all([removed, refreshed])
  expect(memories.selected).toBeNull()
  expect(byId('m1')).toBeUndefined()
})

it.each([
  ['Load latest', () => memories.resolveConflictLoadLatest()],
  ['Reset', () => memories.resetDraft()],
])('%s keeps a memory that came back with another text', async (_, act) => {
  editM1()
  await nextTick()
  await deleteOutside()
  server.m1 = memory('m1', 'restored')
  await memories.refreshSilently()
  expect(memories.conflict.content).toBe('restored')
  expect(memories.selected).toMatchObject({ content: 'saved', deleted: undefined })
  act()
  expect(memories.selected.content).toBe('restored')
  expect(byId('m1').content).toBe('restored')
})

it('a burst of changes fetches the list one at a time, then once more', async () => {
  listMemories.mockClear()
  const release = holdResponse(listMemories, () => list())
  const first = memories.refreshSilently()
  await vi.waitFor(() => expect(listMemories).toHaveBeenCalledTimes(1))
  server.m1.content = 'changed'
  const burst = Array.from({ length: 5 }, () => memories.refreshSilently())
  release()
  await Promise.all([first, ...burst])
  expect(listMemories).toHaveBeenCalledTimes(2)
  expect(byId('m1').content).toBe('changed')
})

it('a refresh that fails does not drop the one asked for meanwhile', async () => {
  listMemories.mockImplementationOnce(async () => { throw new Error('offline') })
  const first = memories.refreshSilently()
  server.m1.content = 'changed'
  await Promise.all([first, memories.refreshSilently()])
  expect(byId('m1').content).toBe('changed')
})
