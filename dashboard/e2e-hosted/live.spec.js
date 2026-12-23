import { test, expect } from '@playwright/test'
import { execFile } from 'node:child_process'
import fs from 'node:fs'
import http from 'node:http'
import path from 'node:path'

const root = path.join(import.meta.dirname, '..')
const built = () => fs.readFileSync(path.join(root, 'dist-hosted/index.html'), 'utf8')
const rightHeaders = () => Object.fromEntries(fs.readFileSync(path.join(root, 'dist-hosted/_headers'), 'utf8')
  .split('\n').filter(l => l.startsWith('  ')).map(l => l.trim().split(/: (.*)/)))

const check = (...args) => new Promise(resolve => execFile(process.execPath, [path.join(root, 'scripts/check-live.js'), ...args],
  (e, _out, err) => resolve({ code: e ? e.code : 0, err })))

// A site that answers every path the same way. `oldFor`: how long it still serves another page, in ms.
const servers = []
async function site({ headers = rightHeaders(), body = built(), oldFor = 0 } = {}) {
  const start = Date.now()
  const server = http.createServer((_req, res) => {
    res.writeHead(200, headers)
    res.end(Date.now() - start < oldFor ? 'the previous version' : body)
  })
  servers.push(server)
  await new Promise(done => server.listen(0, '127.0.0.1', done))
  return `http://127.0.0.1:${server.address().port}`
}
test.afterEach(() => servers.splice(0).forEach(s => s.close()))

test('the live check passes on the site it was built for', async ({ baseURL }) => {
  expect(await check(baseURL)).toEqual({ code: 0, err: '' })
})

test('the live check fails when a header is missing', async () => {
  const { code, err } = await check(await site({ headers: {} }))
  expect(code).toBe(1)
  expect(err).toContain('Content-Security-Policy')
})

test('the live check fails when an older build is served', async () => {
  const { code, err } = await check(await site({ body: '<!doctype html><title>Mynd</title>' }))
  expect(code).toBe(1)
  expect(err).toContain('not this build')
})

test('the live check fails when something is added to the page', async () => {
  const added = '<script src="https://static.cloudflareinsights.com/beacon.min.js"></script></body>'
  const { code, err } = await check(await site({ body: built().replace('</body>', added) }))
  expect(code).toBe(1)
  expect(err).toContain('not this build')
})

test('the live check waits for the new version', async () => {
  const url = await site({ oldFor: 2000 })
  expect(await check(url, '10')).toEqual({ code: 0, err: '' })
})

test('the live check names a site it cannot reach', async () => {
  const { code, err } = await check('http://127.0.0.1:1')
  expect(code).toBe(1)
  expect(err).toContain('http://127.0.0.1:1')
})
