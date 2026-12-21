// Org identity for the sidebar (MYND-014), from /status `org` (#227 adds name,
// account and wardn). Without those fields there is no identity to show.

export function orgInitials(name) {
  const words = name.trim().split(/\s+/).filter(Boolean)
  // Array.from keeps characters outside the BMP whole.
  const chars = words.length > 1
    ? words.slice(0, 2).map(w => Array.from(w)[0])
    : Array.from(words[0] ?? '').slice(0, 2)
  return chars.join('').toUpperCase()
}

// A setup with a static api_key has no `wardn` object; only an explicit
// `connected: false` means Wardn is down (MYND-015 handles that state).
export function orgActive(orgInfo) {
  return !!orgInfo?.configured && !!orgInfo.enabled && orgInfo.wardn?.connected !== false
}

export function orgIdentity(orgInfo) {
  const { name, account, wardn } = orgInfo ?? {}
  if (typeof name !== 'string' || !name.trim() || typeof account !== 'string' || !account) return null
  if (wardn?.connected !== true) return null
  return { name, initials: orgInitials(name), account }
}
