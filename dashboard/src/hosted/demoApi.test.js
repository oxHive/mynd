import { beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('../api/client.js', async () => ({ request: (await import('./demoApi.js')).demoRequest }))

import * as memories from '../api/memories.js'
import * as edges from '../api/edges.js'
import * as audit from '../api/audit.js'
import { getSessionLogs } from '../api/sessionLogs.js'
import { listFeedback, listConflicts, resolveConflict } from '../api/feedback.js'
import { demoRequest, openDemoEvents, resetDemoData } from './demoApi.js'
import { sampleData } from './sampleData.js'
import { buildOutline } from '../lib/tree.js'

const NOW = 1_800_000_000
const wait = () => new Promise(r => setTimeout(r, 5))

beforeEach(async () => {
  await wait() // events of the previous test
  resetDemoData()
  vi.stubGlobal('fetch', () => { throw new Error('the demo must not send requests') })
})

describe('sample answers', () => {
  const data = sampleData(NOW)
  const id = data.memories.find(m => !m.tags.includes('role:root')).id
  // One entry per function in src/api. A new API function needs one here, and an answer in demoApi.js.
  const ARGS = {
    startSession: ['teapot'], getSession: [], reviseSession: [data.proposals[0].id, 'shorter'], endSession: [],
    listProposals: [], applyProposal: [data.proposals[0].id], rejectProposal: [data.proposals[0].id],
    listEdges: [], patchEdge: [data.edges.find(e => e.status === 'pending').id, { status: 'rejected' }],
    listConflicts: [], resolveConflict: [data.conflicts[0].id, 'keep_remote'],
    listFeedback: [], patchFeedback: [data.feedback[0].id, { status: 'dismissed' }],
    createFeedback: [{ memory_id: id, signal: 'outdated' }],
    getHiveStatus: [], setHiveEnabled: [true], issuePairingCode: [], revokeDevice: ['d'],
    getTrustedNetworks: [], addTrustedNetwork: ['ssid:x', 'x'], removeTrustedNetwork: ['ssid:x'],
    listMemories: [1000], getMemory: [id], createMemory: [{ title: 'a', content: 'b', tags: [], layer: 'space' }],
    patchMemory: [id, { title: 'a' }], addMemoryTags: [id, ['topic:a']], removeMemoryTags: [id, ['topic:a']],
    deleteMemory: [id], deleteAllMemories: [], exportMemories: [],
    importMemories: [{}], getStatus: [], countTokens: [{ title: 'a', content: 'b' }], getProjectTree: ['teapot'],
    getSessionLogs: [50], getSyncSettings: [], getConfigFile: [], saveConfigFile: [{}], restartServer: [],
    getTagSettings: [], saveTagSettings: [data.namespaces], getContentLimitSettings: [],
    saveContentLimitSettings: [{ max_content_tokens: 900 }], getUpdateState: [], applyUpdate: [],
  }
  const NEEDS_MYND = ['startSession', 'reviseSession', 'setHiveEnabled', 'issuePairingCode', 'revokeDevice',
    'addTrustedNetwork', 'removeTrustedNetwork', 'exportMemories', 'importMemories', 'saveConfigFile',
    'restartServer', 'applyUpdate']
  const functions = Object.entries(import.meta.glob(['../api/*.js', '!../api/client.js', '!../api/*.test.js'], { eager: true }))
    .flatMap(([, mod]) => Object.entries(mod))

  it('covers every API function', () => {
    expect(functions.map(([name]) => name).sort()).toEqual(Object.keys(ARGS).sort())
  })

  it.each(functions)('%s', async (name, fn) => {
    const call = fn(...ARGS[name])
    if (NEEDS_MYND.includes(name)) {
      await expect(call).rejects.toMatchObject({
        status: 403, detail: 'Not available in the demo. Install Mynd to use this.',
      })
    } else expect(await call).toBeTypeOf('object')
  })

  it('answers an unknown path with 404', async () => {
    const { demoRequest } = await import('./demoApi.js')
    await expect(demoRequest('GET', '/api/v1/nope')).rejects.toMatchObject({ status: 404 })
  })
})

describe('sample data', () => {
  const data = sampleData(NOW)
  const ids = new Set(data.memories.map(m => m.id))

  it('has unique, well-formed ids', () => {
    expect(ids.size).toBe(data.memories.length)
    for (const id of ids) expect(id).toMatch(/^mem_[0-9a-f]{32}$/)
  })

  it('only refers to memories that exist', () => {
    const refs = [
      ...data.edges.flatMap(e => [e.source_id, e.target_id]),
      ...data.feedback.map(f => f.memory_id), ...data.conflicts.map(c => c.memory_id),
      ...data.proposals.flatMap(p => p.ops.map(o => o.id)),
      ...data.memories.flatMap(m => m.content.match(/mem_[0-9a-f]+/g) ?? []),
      ...data.sessionLogs.flatMap(l => l.loaded.map(e => e.id)),
    ]
    expect(refs.filter(r => !ids.has(r))).toEqual([])
    expect(data.memories.filter(m => m.content.includes('@'))).toEqual([]) // a link name that wasn't filled in
  })

  it('has a complete index tree per project', async () => {
    const projects = new Set(data.memories.flatMap(m => m.tags).filter(t => t.startsWith('project:')).map(t => t.slice(8)))
    expect(projects.size).toBe(3)
    for (const p of projects) {
      const outline = buildOutline(await memories.getProjectTree(p))
      expect(outline.root, p).toBeTruthy()
      expect(outline.unfiled.map(n => n.title), p).toEqual([])
    }
  })

  it('fills every view, without org memories or dates in the future', () => {
    expect(data.memories.length).toBeGreaterThanOrEqual(38)
    expect(data.memories.filter(m => m.layer === 'org')).toEqual([])
    expect(data.edges.filter(e => e.status === 'pending')).toHaveLength(3)
    expect(data.feedback).toHaveLength(2)
    expect(data.conflicts).toHaveLength(1)
    expect(data.proposals).toHaveLength(1)
    expect(data.sessionLogs).toHaveLength(30)
    const dates = [...data.memories, ...data.edges, ...data.sessionLogs].flatMap(x => [x.created_at, x.updated_at ?? 0])
    expect(Math.max(...dates)).toBeLessThanOrEqual(NOW)
  })
})

describe('edits', () => {
  const titles = async () => (await memories.listMemories(1000)).memories.map(m => m.title)
  const count = async () => (await memories.getStatus()).memory_count
  const treeTitles = async () => (await memories.getProjectTree('teapot')).nodes.map(n => n.title)

  it('last until the demo is reset', async () => {
    const before = await count()
    const { id } = await memories.createMemory({ title: 'Mine', content: 'x', tags: ['Project:teapot'], layer: 'space' })
    expect(await count()).toBe(before + 1)
    expect(await treeTitles()).toContain('Mine')
    const patched = await memories.patchMemory(id, { title: 'Mine 2' })
    expect(patched).toMatchObject({ title: 'Mine 2', content: 'x', tags: ['project:teapot'] })
    expect((await memories.addMemoryTags(id, ['topic:new'])).tags).toEqual(['project:teapot', 'topic:new'])
    expect((await memories.removeMemoryTags(id, ['topic:new'])).tags).toEqual(['project:teapot'])
    await memories.deleteMemory(id)
    expect(await titles()).not.toContain('Mine 2')
    await memories.deleteAllMemories()
    resetDemoData()
    expect(await count()).toBe(before)
  })

  it('a single memory reads the same as in the list', async () => {
    const [first] = (await memories.listMemories(1000)).memories
    expect(await memories.getMemory(first.id)).toEqual(first)
    await expect(memories.getMemory('mem_none')).rejects.toMatchObject({ status: 404 })
  })

  it('never reach the data through an answer or a request body', async () => {
    const tags = ['topic:a']
    const { id } = await memories.createMemory({ title: 'Mine', content: 'x', tags, layer: 'personal' })
    tags.push('topic:b')
    const get = async () => (await memories.listMemories()).memories.find(m => m.id === id)
    ;(await get()).title = 'changed'
    expect(await get()).toMatchObject({ title: 'Mine', tags: ['topic:a'] })
  })

  it('make and remove connections from links in the text', async () => {
    const target = (await memories.listMemories()).memories[0].id
    const { id } = await memories.createMemory({ title: 'Mine', content: `[why](child:${target})`, tags: [], layer: 'space' })
    const mine = async () => (await edges.listEdges()).edges.filter(e => e.source_id === id)
    expect(await mine()).toMatchObject([{ target_id: target, relationship: 'child', status: 'active', link_text: 'why' }])
    await edges.patchEdge((await mine())[0].id, { status: 'rejected' })
    await memories.patchMemory(id, { content: `[why](child:${target}) and more` })
    expect(await mine()).toMatchObject([{ status: 'rejected' }]) // an unchanged link keeps its status
    await memories.patchMemory(id, { content: `[because](child:${target})` })
    expect(await mine()).toMatchObject([{ status: 'active', link_text: 'because' }])
    await memories.patchMemory(id, { content: 'no link' })
    expect(await mine()).toEqual([])
  })

  it('keep connections that were not made from a link', async () => {
    const plain = (await edges.listEdges()).edges.find(e => !e.link_text)
    await memories.patchMemory(plain.source_id, { title: 'Renamed' })
    expect((await edges.listEdges()).edges.map(e => e.id)).toContain(plain.id)
  })

  it('take connections, feedback and conflicts with a deleted memory', async () => {
    const id = (await listFeedback()).items[0].memory_id
    await memories.deleteMemory(id)
    expect((await listFeedback()).items.map(f => f.memory_id)).not.toContain(id)
    expect((await edges.listEdges()).edges.filter(e => [e.source_id, e.target_id].includes(id))).toEqual([])
  })

  it('refuse a second root and oversized content, as Mynd does', async () => {
    const root = { title: 'Second', content: 'x', tags: ['project:teapot', 'role:root'], layer: 'space' }
    await expect(memories.createMemory(root)).rejects.toMatchObject({ status: 422, detail: expect.stringContaining('already has a root') })
    const big = { title: 'Big', content: 'word '.repeat(5000), tags: [], layer: 'space' }
    await expect(memories.createMemory(big)).rejects.toMatchObject({ status: 422, detail: expect.stringContaining('max_content_tokens') })
  })

  it('can clear everything, then start again', async () => {
    await memories.deleteAllMemories()
    expect(await count()).toBe(0)
    expect((await edges.listEdges()).edges).toEqual([])
    expect((await listFeedback()).items).toEqual([])
    await memories.createMemory({ title: 'First', content: 'x', tags: [], layer: 'space' })
    expect(await count()).toBe(1)
  })

  it('connect a plain mention as a sibling, once per target', async () => {
    const target = (await memories.listMemories()).memories[0].id
    const content = `[first](${target}) and [again](sibling:${target})`
    const { id } = await memories.createMemory({ title: 'Mine', content, tags: ['project:teapot'], layer: 'space' })
    expect((await edges.listEdges()).edges.filter(e => e.source_id === id))
      .toMatchObject([{ target_id: target, relationship: 'sibling', status: 'active', link_text: 'first' }])
    expect((await memories.getProjectTree('teapot')).nodes.find(n => n.id === id).cross_refs).toEqual([{ target_id: target, text: 'first' }])
  })

  it('clear suggestions and session logs with everything else', async () => {
    const events = openDemoEvents()
    const seen = []
    events.onmessage = e => seen.push(JSON.parse(e.data).type)
    await memories.deleteAllMemories()
    await wait()
    events.close()
    expect((await audit.listProposals()).proposals).toEqual([])
    expect((await getSessionLogs(50)).logs).toEqual([])
    expect(seen.sort()).toEqual(['audit_proposals', 'changed'])
  })

  it('make an audit suggestion for the old text stale', async () => {
    const [p] = (await audit.listProposals()).proposals
    await memories.patchMemory(p.ops[0].id, { content: 'my own text' })
    await expect(audit.applyProposal(p.id)).rejects.toMatchObject({ status: 409, detail: expect.stringContaining('re-run the audit') })
    expect((await memories.listMemories()).memories.find(m => m.id === p.ops[0].id).content).toBe('my own text')
  })

  it('apply an audit suggestion', async () => {
    const [p] = (await audit.listProposals()).proposals
    await audit.applyProposal(p.id)
    expect((await audit.listProposals()).proposals).toEqual([])
    const changed = (await memories.listMemories()).memories.find(m => m.id === p.ops[0].id)
    expect(changed.content).toBe(p.ops[0].content)
  })

  it('resolve a conflict with either version', async () => {
    const [c] = (await listConflicts()).conflicts
    await resolveConflict(c.id, 'keep_local')
    expect((await memories.listMemories()).memories.find(m => m.id === c.memory_id).content).toBe(c.local_content)
    expect((await memories.getStatus()).sync.conflict_count).toBe(0)
  })

  it('tell open pages, until they close', async () => {
    const events = openDemoEvents()
    const seen = []
    events.onmessage = e => seen.push(JSON.parse(e.data).type)
    const { id } = (await memories.listMemories()).memories[0]
    await memories.patchMemory(id, { title: 'a' })
    await wait()
    expect(seen).toEqual(['changed'])
    const [p] = (await audit.listProposals()).proposals
    await audit.rejectProposal(p.id)
    await wait()
    expect(seen).toEqual(['changed', 'audit_proposals'])
    events.close()
    await memories.patchMemory(id, { title: 'b' })
    await wait()
    expect(seen).toHaveLength(2)
  })
})

it('files a memory with a spaced project tag in that project', async () => {
  const { id } = await memories.createMemory({ title: 'a', content: 'b', tags: ['project: demo'], layer: 'space' })
  const { nodes } = await memories.getProjectTree('demo')
  expect(nodes.map(n => n.id)).toEqual([id])
})

describe('spaces', () => {
  const list = async () => (await demoRequest('GET', '/api/v1/spaces')).spaces
  const add = async body => demoRequest('GET', `/api/v1/memories/${(await demoRequest('POST', '/api/v1/memories', { title: 't', content: 'c', ...body })).id}`)

  it('moves a project, keeps it in one space, and renames the space', async () => {
    const [all] = await list()
    expect(all).toMatchObject({ name: 'default', connected: false })
    expect(all.projects).toContain('teapot')

    const { moved } = await demoRequest('POST', '/api/v1/spaces/move', { project: 'teapot', space: 'My Shop' })
    expect(moved).toBeGreaterThan(1)
    expect(await list()).toContainEqual({ name: 'my-shop', projects: ['teapot'], memory_count: moved, connected: false })
    expect((await add({ tags: ['project:teapot', 'space:other'] })).tags).toEqual(['project:teapot', 'space:my-shop'])

    await expect(demoRequest('POST', '/api/v1/spaces/rename', { from: 'my-shop', to: 'default' })).rejects.toMatchObject({ status: 409 })
    await expect(demoRequest('POST', '/api/v1/spaces/move', { project: 'teapot', space: 'All' })).rejects.toMatchObject({ status: 422 })
    await expect(demoRequest('POST', '/api/v1/spaces/move', { project: 'teapot', space: 'x'.repeat(123) })).rejects.toMatchObject({ status: 422 })
    expect(await demoRequest('POST', '/api/v1/spaces/rename', { from: 'my-shop', to: 'shop' })).toEqual({ renamed: moved + 1 })
    expect((await list()).map(s => s.name)).toEqual(['default', 'shop'])
  })

  it('files a memory without a project in the space it was made in, and personal ones in none', async () => {
    expect((await add({ space: 'work' })).tags).toEqual(['space:work'])
    expect((await add({ space: 'work', layer: 'personal' })).tags).toEqual([])
  })
})
