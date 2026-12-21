// Org identity for the sidebar (MYND-014), from /status `org` (#227 adds name,
// account and wardn). Without those fields there is no identity to show.

// Firefox before 125 has no Intl.Segmenter; code points are the fallback there.
const segmenter = typeof Intl.Segmenter === 'function' ? new Intl.Segmenter() : null
const graphemes = w => (segmenter ? Array.from(segmenter.segment(w), s => s.segment) : Array.from(w))

export function orgInitials(name) {
  // Visible characters (accents and emoji stay whole), letters and digits only,
  // so "Procter & Gamble" is PG, not P&.
  const words = name.trim().split(/\s+/)
    .map(w => graphemes(w).filter(g => /^[\p{L}\p{N}]/u.test(g)))
    .filter(w => w.length)
  const chars = words.length > 1 ? words.slice(0, 2).map(w => w[0]) : (words[0] ?? []).slice(0, 2)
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
  return { name: name.trim(), initials: orgInitials(name), account }
}
