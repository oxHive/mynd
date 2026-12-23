// The headers dist-hosted/_headers gives an address, by Cloudflare's rules: every matching block applies, and "! Name" removes one.
import fs from 'node:fs'
import path from 'node:path'

const lines = () => fs.readFileSync(path.join(import.meta.dirname, '../dist-hosted/_headers'), 'utf8').split('\n').filter(l => l.trim() && !l.startsWith('#'))

// shortcut: only patterns that end in *, and no header set twice, extend this when _headers uses more
export function headersFor(address) {
  const headers = {}
  let applies = false
  for (const line of lines()) {
    if (!line.startsWith(' ')) {
      if (!line.endsWith('*')) throw new Error(`_headers: ${line} is not supported here`)
      applies = address.startsWith(line.slice(0, -1))
      continue
    }
    if (!applies) continue
    const [name, value] = line.trim().split(/:\s*(.*)/)
    if (name.startsWith('!')) delete headers[name.slice(1).trim()]
    else if (name in headers) throw new Error(`_headers sets ${name} twice for ${address}`)
    else headers[name] = value
  }
  if (!Object.keys(headers).length) throw new Error(`_headers has no headers for ${address}`)
  return headers
}
