// Fails unless a site serves the build in dist-hosted/, unchanged and with the headers in its _headers.
// Usage: node scripts/check-live.js <url> [seconds to keep trying, as a new version takes a moment to appear]
import fs from 'node:fs'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

const [url, seconds = '0'] = process.argv.slice(2)
const dir = path.join(import.meta.dirname, '../dist-hosted')
const files = fs.readdirSync(dir, { recursive: true }).filter(f => f !== '_headers' && fs.statSync(path.join(dir, f)).isFile())
const headers = fs.readFileSync(path.join(dir, '_headers'), 'utf8').split('\n').filter(l => l.startsWith('  ')).map(l => l.trim().split(/:\s*(.*)/))
if (!headers.length) throw new Error('dist-hosted/_headers has no headers')

async function check(file) {
  const found = []
  const address = new URL(file === 'index.html' ? '/' : `/${file}`, url).href
  try {
    const res = await fetch(address, { cache: 'no-store', signal: AbortSignal.timeout(10_000) })
    if (res.status !== 200) found.push(`${address} answered ${res.status}`)
    else if (!fs.readFileSync(path.join(dir, file)).equals(Buffer.from(await res.arrayBuffer()))) found.push(`${address} is not this build: another version, or something changed it`)
    for (const [name, value] of headers) {
      const got = res.headers.get(name)
      if (got !== value) found.push(`${address} has ${name}: ${got ?? '(missing)'}\n  expected: ${value}`)
    }
  } catch (e) {
    found.push(`${address} can't be read: ${e.cause?.message ?? e.message}`)
  }
  return found
}
const problems = async () => (await Promise.all(files.map(check))).flat()

const end = Date.now() + Number(seconds) * 1000
let found = await problems()
while (found.length && Date.now() < end) {
  await sleep(3000)
  found = await problems()
}
found.forEach(p => console.error(p))
process.exitCode = found.length ? 1 : 0
