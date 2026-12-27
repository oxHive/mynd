// The stored form of a tag, as normalize_tag in src/store.rs.
export function cleanTag(tag) {
  const [, ns, value] = tag.match(/^([^:]*):(.*)$/s) ?? []
  return (ns === undefined ? tag.trim() : `${ns.trim()}:${value.trim()}`).toLowerCase()
}

export function projectOf(tags) {
  const tag = (tags || []).find(t => t.toLowerCase().startsWith('project:'))
  return tag?.slice('project:'.length) || null
}

// A picked `ns:*` matches any tag in that namespace.
export function matchesTags(tags, picked, mode) {
  const list = (tags || []).map(t => t.toLowerCase())
  const has = p => p.endsWith(':*') ? list.some(t => t.startsWith(p.slice(0, -1))) : list.includes(p)
  if (!picked.length) return true
  return mode === 'all' ? picked.every(has) : picked.some(has)
}

// null is all projects, '' is "No project".
export function inProject(tags, project) {
  return project === null || (projectOf(tags) ?? '') === project
}
