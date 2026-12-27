import { projectOf } from './filter.js'

const DAY = 86_400
const LAYERS = ['personal', 'workspace', 'org']
const AGES = ['Last 7 days', 'Last 30 days', 'Older']

function placeOf(m, by, now) {
  if (by === 'project') return projectOf(m.tags) ?? ''
  // As on the cards: anything else is workspace.
  if (by === 'layer') return LAYERS.includes(m.layer) ? m.layer : 'workspace'
  if (by === 'updated') {
    const age = now - (m.updated_at || m.created_at)
    return AGES[age <= 7 * DAY ? 0 : age <= 30 * DAY ? 1 : 2]
  }
  return ''
}

// '' is "No project": it goes last, and no real project can have that key.
const ORDER = {
  project: (a, b) => (a === '') - (b === '') || a.localeCompare(b),
  layer: (a, b) => LAYERS.indexOf(a) - LAYERS.indexOf(b),
  updated: (a, b) => AGES.indexOf(a) - AGES.indexOf(b),
}

const LABEL = {
  project: key => key || 'No project',
  layer: key => key[0].toUpperCase() + key.slice(1),
}

export function groupMemories(list, by, nowSeconds) {
  const groups = new Map()
  for (const m of list) {
    const key = placeOf(m, by, nowSeconds)
    if (!groups.has(key)) groups.set(key, [])
    groups.get(key).push(m)
  }
  return [...groups.keys()].sort(ORDER[by])
    .map(key => ({ key, label: (LABEL[by] ?? String)(key), items: groups.get(key) }))
}
