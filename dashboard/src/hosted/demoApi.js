// The API of src/api/, answered from memory for the hosted demo. Nothing here sends a request.
// Field names and rules follow the Rust handlers; a change there needs the same change here.
import { version } from '../../package.json'
import { cleanTag } from '../lib/filter.js'
import { sampleData, tokensOf } from './sampleData.js'

let db
const openEvents = new Set()

const now = () => Math.floor(Date.now() / 1000)
const newId = prefix => prefix + crypto.randomUUID().replaceAll('-', '')
const copy = value => (value === undefined ? undefined : JSON.parse(JSON.stringify(value))) // as over the network

function fail(status, detail) {
  throw Object.assign(new Error(`${status} ${detail}`), { status, detail })
}
const needsMynd = () => fail(403, 'Not available in the demo. Install Mynd to use this.')

function find(list, id, what) {
  return list.find(x => x.id === id) ?? fail(404, `no ${what} ${id}`)
}

function changed(type = 'changed') {
  // Later, as from a server: the page has the answer to its own request first.
  setTimeout(() => openEvents.forEach(e => e.onmessage?.({ data: JSON.stringify({ type }) })))
}

const newestFirst = (list, field) => [...list].sort((a, b) => b[field] - a[field])
const byStatus = (list, query) => newestFirst(list.filter(x => !query.get('status') || x.status === query.get('status')), 'created_at')

// ── memories ──
// A plain [text](mem_…) is a sibling, and the first link of a kind to a memory counts.
const links = m => [...m.content.matchAll(/\[([^\]]+)\]\((?:(parent|child|sibling):)?(mem_[0-9a-f]{32})\)/g)]
  .map(([, text, kind = 'sibling', target_id]) => ({ text, kind, target_id }))
  .filter((l, i, all) => l.target_id !== m.id && all.findIndex(o => o.kind === l.kind && o.target_id === l.target_id) === i)

// Links in the text are connections: see sync_relationship_edges in src/store.rs.
// Unlike there, a pending suggestion survives a save, or the sample ones would be gone at the start.
function syncEdges(m) {
  const wanted = links(m).filter(l => db.memories.some(x => x.id === l.target_id))
  const same = (e, l) => e.source_id === m.id && e.target_id === l.target_id && e.relationship === l.kind
  db.edges = db.edges.filter(e => e.source_id !== m.id || !e.link_text || e.status === 'pending' || wanted.some(l => same(e, l)))
  for (const l of wanted) {
    const existing = db.edges.find(e => same(e, l))
    if (!existing) {
      db.edges.push({
        id: newId('edge_'), source_id: m.id, target_id: l.target_id, relationship: l.kind, status: 'active',
        created_at: m.updated_at, link_text: l.text, reason: null,
      })
    } else if (existing.link_text !== l.text) Object.assign(existing, { link_text: l.text, status: 'active' })
  }
}

const projectOf = tags => tags.find(t => t.startsWith('project:'))?.slice(8)
const cleanTags = tags => [...new Set(tags.map(cleanTag))].sort()

// Each project is in one space: see place_in_space in src/store.rs. No space: tag is the default space.
const spaceOf = m => m.tags.find(t => t.startsWith('space:'))?.slice(6) ?? 'default'
const inSpace = (tags, space) => cleanTags([...tags.filter(t => !t.startsWith('space:')), ...(space && space !== 'default' ? ['space:' + space] : [])])

function placed(m, tags) {
  if (m.layer !== 'space') return inSpace(tags)
  const project = projectOf(tags)
  const home = project && db.memories.find(x => x.id !== m.id && x.layer === 'space' && projectOf(x.tags) === project)
  return inSpace(tags, spaceOf(home || { tags: tags.some(t => t.startsWith('space:')) ? tags : m.tags }))
}

function spaceName(raw) {
  const name = raw.toLowerCase().split(/\s+/).filter(Boolean).join('-')
  if (!name) fail(422, 'a space needs a name')
  if (name === 'all') fail(422, '"all" is reserved and can\'t name a space')
  if (new TextEncoder().encode(name).length > 122) fail(422, 'a space name is too long: max 122 chars')
  return name
}

const spaceMemories = keep => db.memories.filter(m => m.layer === 'space' && keep(m))

function retag(memories, space) {
  for (const m of memories) Object.assign(m, { tags: inSpace(m.tags, space), updated_at: Math.max(now(), m.updated_at + 1) })
  changed()
  return memories.length
}

function write(m, fields) {
  const next = { ...m, ...fields, tags: placed(m, cleanTags(fields.tags ?? m.tags)) }
  const ownText = next.content.split('\n').filter(l => !/^- \[[^\]]+\]\(child:mem_[0-9a-f]{32}\)\s*$/.test(l)).join('\n')
  const tokens = tokensOf(next.title, ownText)
  if (tokens > db.maxContentTokens) fail(422, `content is ${tokens} tokens, exceeds max_content_tokens (${db.maxContentTokens}). Split it into smaller memories.`)
  if (next.tags.includes('role:root')) {
    const root = db.memories.find(x => x.id !== m.id && x.tags.includes('role:root') && projectOf(x.tags) === projectOf(next.tags))
    if (root) fail(422, `project ${projectOf(next.tags)} already has a root (${root.id}: ${root.title}); a store holds at most one root per project. Remove role:root from one of them first.`)
  }
  Object.assign(m, next, { updated_at: now(), token_count: tokensOf(next.title, next.content) })
  if (!db.memories.includes(m)) db.memories.push(m)
  syncEdges(m)
  changed()
  return m
}

function remove(gone) {
  const kept = list => list.filter(x => !gone(x.memory_id))
  db.memories = db.memories.filter(m => !gone(m.id))
  db.edges = db.edges.filter(e => !gone(e.source_id) && !gone(e.target_id))
  db.feedback = kept(db.feedback)
  db.conflicts = kept(db.conflicts)
  changed()
}

const memory = id => find(db.memories, id, 'memory')
const pendingConflicts = () => db.conflicts.filter(c => c.status === 'pending').length

// See memory_tree in src/store.rs: what the root reaches, breadth first, then the project's other memories.
function tree(project, layer) {
  const pointers = m => links(m).filter(l => l.kind === 'child')
  const exists = l => db.memories.some(m => m.id === l.target_id)
  const pointer = ({ target_id, text }) => ({ target_id, text })
  const own = db.memories.filter(m => m.tags.includes('project:' + project))
  const root = own.find(m => m.tags.includes('role:root'))
  const reached = root ? [root] : []
  for (const m of reached) { // grows while it runs
    for (const l of pointers(m)) {
      const target = db.memories.find(x => x.id === l.target_id)
      if (target && !reached.includes(target)) reached.push(target)
    }
  }
  const rest = own.filter(m => !reached.includes(m)).sort((a, b) => a.title.localeCompare(b.title))
  const nodes = [...reached, ...rest].map(m => ({
    id: m.id, title: m.title, tags: m.tags, tokens: m.token_count, updated_at: m.updated_at,
    role: m.tags.find(t => t === 'role:root' || t === 'role:index')?.slice(5) ?? null,
    homes: db.memories.filter(x => pointers(x).some(l => l.target_id === m.id)).map(x => x.id).sort(),
    pointers: pointers(m).map(pointer), reachable: reached.includes(m),
    broken_pointers: pointers(m).filter(l => !exists(l)).map(l => l.target_id),
    parent_links: links(m).filter(l => l.kind === 'parent').map(l => l.target_id),
    cross_refs: links(m).filter(l => l.kind === 'sibling' && exists(l)).map(pointer),
    broken_cross_refs: links(m).filter(l => l.kind === 'sibling' && !exists(l)).map(l => l.target_id),
  }))
  return { project, layer, root_id: root?.id ?? null, nodes }
}

// ── routes ── [method, path, handler({ id, body, query })]
const ROUTES = [
  ['GET', /^memories$/, () => ({ count: db.memories.length, memories: newestFirst(db.memories, 'updated_at') })],
  ['POST', /^memories$/, ({ body }) => {
    const m = { id: newId('mem_'), created_at: now(), layer: body.layer ?? 'space', memory_type: body.memory_type ?? 'project', tags: [] }
    const tags = body.tags ?? []
    return { id: write(m, { title: body.title, content: body.content, tags: body.space ? inSpace(tags, spaceName(body.space)) : tags }).id }
  }],
  ['POST', /^memories\/count-tokens$/, ({ body }) => ({ tokens: tokensOf(body.title ?? '', body.content ?? ''), max_content_tokens: db.maxContentTokens })],
  ['DELETE', /^memories\/all$/, () => {
    const deleted = db.memories.length
    remove(() => true)
    Object.assign(db, { proposals: [], sessionLogs: [] }) // they hold copies of memories
    changed('audit_proposals')
    return { deleted }
  }],
  ['GET', /^memories\/([^/]+)$/, ({ id }) => memory(id)],
  ['PATCH', /^memories\/([^/]+)$/, ({ id, body }) => write(memory(id), body)],
  ['DELETE', /^memories\/([^/]+)$/, ({ id }) => { memory(id); remove(x => x === id); return { deleted: true, id } }],
  ['POST', /^memories\/([^/]+)\/tags\/add$/, ({ id, body }) => write(memory(id), { tags: [...memory(id).tags, ...body.tags] })],
  ['POST', /^memories\/([^/]+)\/tags\/remove$/, ({ id, body }) => write(memory(id), { tags: memory(id).tags.filter(t => !cleanTags(body.tags).includes(t)) })],
  ['GET', /^projects\/([^/]+)\/tree$/, ({ id, query }) => tree(id.trim().toLowerCase(), query.get('layer') ?? 'space')],

  ['GET', /^spaces$/, () => {
    const names = [...new Set(spaceMemories(() => true).map(spaceOf))].sort()
    return { spaces: names.map(name => {
      const own = spaceMemories(m => spaceOf(m) === name)
      return { name, projects: [...new Set(own.map(m => projectOf(m.tags)).filter(Boolean))].sort(), memory_count: own.length, connected: false }
    }) }
  }],
  ['POST', /^spaces\/move$/, ({ body }) => {
    const space = spaceName(body.space)
    const project = body.project.trim().toLowerCase()
    if (!project) fail(422, 'project must not be empty')
    return { moved: retag(spaceMemories(m => projectOf(m.tags) === project && spaceOf(m) !== space), space) }
  }],
  ['POST', /^spaces\/rename$/, ({ body }) => {
    const [from, to] = [spaceName(body.from), spaceName(body.to)]
    if (spaceMemories(m => spaceOf(m) === to).length) fail(409, 'a space with that name already exists')
    return { renamed: retag(spaceMemories(m => spaceOf(m) === from), to) }
  }],

  ['GET', /^edges$/, () => ({ count: db.edges.length, edges: newestFirst(db.edges, 'created_at') })],
  ['PATCH', /^edges\/([^/]+)$/, ({ id, body }) => { find(db.edges, id, 'edge').status = body.status; changed(); return { id, status: body.status } }],

  ['GET', /^feedback$/, ({ query }) => { const items = byStatus(db.feedback, query); return { count: items.length, items } }],
  ['POST', /^feedback$/, ({ body }) => {
    const f = { id: newId('fb_'), memory_id: memory(body.memory_id).id, signal: body.signal, note: body.note ?? null, status: 'pending', created_at: now() }
    db.feedback.push(f)
    changed()
    return { id: f.id }
  }],
  ['PATCH', /^feedback\/([^/]+)$/, ({ id, body }) => { find(db.feedback, id, 'feedback').status = body.status; return { id, status: body.status } }],
  ['GET', /^conflicts$/, ({ query }) => { const conflicts = byStatus(db.conflicts, query); return { count: conflicts.length, conflicts } }],
  ['POST', /^conflicts\/([^/]+)\/resolve$/, ({ id, body }) => {
    const c = find(db.conflicts, id, 'conflict')
    if (body.resolution === 'keep_local') write(memory(c.memory_id), { content: c.local_content })
    c.status = body.resolution
    changed()
    return { resolved: true, id, resolution: body.resolution }
  }],

  ['GET', /^audit-proposals$/, () => ({ proposals: db.proposals.filter(p => p.status === 'pending') })],
  ['POST', /^audit-proposals\/([^/]+)\/apply$/, ({ id }) => {
    const p = find(db.proposals, id, 'proposal')
    if (p.status !== 'pending') fail(409, `proposal ${id} is ${p.status}`)
    if (p.ops.some(o => db.memories.find(m => m.id === o.id)?.content !== p.base[o.id])) {
      fail(409, 'This memory changed since the audit; re-run the audit')
    }
    // The sample suggestion only updates; Mynd's can also create memories.
    for (const { id: target, content, tags } of p.ops) write(memory(target), { content: content ?? memory(target).content, tags })
    p.status = 'applied'
    changed('audit_proposals')
    return { applied: true, id, touched: p.ops.map(o => o.id) }
  }],
  ['POST', /^audit-proposals\/([^/]+)\/reject$/, ({ id }) => { find(db.proposals, id, 'proposal').status = 'rejected'; changed('audit_proposals'); return { rejected: true, id } }],
  ['GET', /^audit-sessions\/current$/, () => ({ active: false, phase: 'idle', project: null, layer: 'space', queued_proposal_ids: [], revising_proposal_id: null })],
  ['DELETE', /^audit-sessions\/current$/, () => ({ ended: true })],

  ['GET', /^session-logs$/, ({ query }) => { const logs = db.sessionLogs.slice(0, +(query.get('limit') ?? 50)); return { count: logs.length, logs } }],
  ['GET', /^status$/, () => ({
    version, memory_count: db.memories.length, db_path: '',
    sync: { enabled: false, last_synced_at: null, conflict_count: pendingConflicts() },
    org: { configured: false }, agent: { kind: 'None', command: '' },
  })],
  ['GET', /^update$/, () => ({
    available: false, status: 'idle', current_version: version, latest_version: version, release_notes_md: null,
    release_url: null, checked_at: null, error: null, update_started_at: null, platform_supported: true,
    apply_enabled: false, install_method: { kind: 'script' }, upgrade_command: null,
  })],
  ['GET', /^settings\/tags$/, () => ({ namespaces: db.namespaces, predefined: Object.keys(sampleData(0).namespaces), guard_predefined_namespaces: true })],
  ['POST', /^settings\/tags$/, ({ body }) => { db.namespaces = body; return { saved: true } }],
  ['GET', /^settings\/content-limits$/, () => ({ max_content_tokens: db.maxContentTokens })],
  ['POST', /^settings\/content-limits$/, ({ body }) => {
    if (!(body.max_content_tokens > 0)) fail(422, 'max_content_tokens must be a positive integer')
    db.maxContentTokens = body.max_content_tokens
    return { saved: true }
  }],
  ['GET', /^settings\/sync$/, () => ({ enabled: false, remote_url: '', interval_seconds: 300, sync_on_store: true, sync_on_startup: true, org_sync: null })],
  ['GET', /^settings\/config$/, () => ({ editable: true, path: '~/.config/mynd/config.toml', restart_required: false, values: {}, api_keys: { sync: 'none', org_sync: 'none' } })],
  ['GET', /^hive\/status$/, () => ({ enabled: false, identity: null, pending_conflict_count: 0, roster: [], sync_port: null })],
  ['GET', /^hive\/trusted-networks$/, () => ({ trusted: [], current_network: null })],

  // What only a real Mynd can do.
  ['POST', /^audit-sessions(\/current\/revise)?$/, needsMynd],
  ['POST', /^(update\/apply|restart|settings\/config|import)$/, needsMynd],
  ['GET', /^export$/, needsMynd],
  ['POST', /^hive\//, needsMynd],
  ['DELETE', /^hive\//, needsMynd],
]

export function resetDemoData() {
  db = copy(sampleData(now()))
  db.memories.forEach(syncEdges)
}
resetDemoData()

export async function demoRequest(method, path, body) {
  const url = new URL(path, 'http://demo.invalid')
  const name = url.pathname.replace('/api/v1/', '')
  for (const [m, pattern, handler] of ROUTES) {
    const match = m === method && name.match(pattern)
    if (match) return copy(handler({ id: match[1] && decodeURIComponent(match[1]), body: copy(body), query: url.searchParams }))
  }
  return fail(404, `no demo answer for ${method} ${path}`)
}

export function openDemoEvents() {
  const events = { onmessage: null, close: () => openEvents.delete(events) }
  openEvents.add(events)
  return events
}
