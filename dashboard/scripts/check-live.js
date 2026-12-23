// Fails unless a site serves the build in dist-hosted/, unchanged and with the headers in its _headers.
// Usage: node scripts/check-live.js <url> [seconds to keep trying, as a new version takes a moment to appear]
import fs from 'node:fs'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

const [url, seconds = '0'] = process.argv.slice(2)
const built = file => fs.readFileSync(path.join(import.meta.dirname, '../dist-hosted', file), 'utf8')
const page = built('index.html')
const script = page.match(/\/assets\/[^"]+\.js/)[0]
const headers = built('_headers').split('\n').filter(l => l.startsWith('  ')).map(l => l.trim().split(/:\s*(.*)/))
if (!headers.length) throw new Error('dist-hosted/_headers has no headers')

async function problems() {
  const found = []
  for (const file of ['/', script]) {
    const address = new URL(file, url).href
    try {
      const res = await fetch(address, { cache: 'no-store', signal: AbortSignal.timeout(10_000) })
      if (res.status !== 200) found.push(`${address} answered ${res.status}`)
      for (const [name, value] of headers) {
        const got = res.headers.get(name)
        if (got !== value) found.push(`${address} has ${name}: ${got ?? '(missing)'}\n  expected: ${value}`)
      }
      if (file === '/' && await res.text() !== page) found.push(`${address} is not this build: another version, or something was added to the page`)
    } catch (e) {
      found.push(`${address} can't be read: ${e.cause?.message ?? e.message}`)
    }
  }
  return found
}

const end = Date.now() + Number(seconds) * 1000
let found = await problems()
while (found.length && Date.now() < end) {
  await sleep(3000)
  found = await problems()
}
found.forEach(p => console.error(p))
process.exitCode = found.length ? 1 : 0
