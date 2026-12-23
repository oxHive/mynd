import { test, expect } from '@playwright/test'
import { execFile } from 'node:child_process'
import fs from 'node:fs'
import http from 'node:http'
import path from 'node:path'
import { headersFor } from '../scripts/headers.js'

const root = path.join(import.meta.dirname, '..')
const built = file => fs.readFileSync(path.join(root, 'dist-hosted', file))

const check = (...args) => new Promise(resolve => execFile(process.execPath, [path.join(root, 'scripts/check-live.js'), ...args],
  (e, _out, err) => resolve({ code: e ? e.code : 0, err })))

// Serves dist-hosted/. `changed`: other content, by path. `oldFor`: how long it still serves another version, in ms.
const servers = []
async function site({ headers = headersFor, changed = {}, oldFor = 0 } = {}) {
  const start = Date.now()
  const server = http.createServer((req, res) => {
    res.writeHead(200, headers(req.url))
    res.end(Date.now() - start < oldFor ? 'the previous version' : changed[req.url] ?? built(req.url.replace(/\/$/, '/index.html')))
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
  const { code, err } = await check(await site({ headers: () => ({}) }))
  expect(code).toBe(1)
  expect(err).toContain('Content-Security-Policy')
})

test("the live check fails when the landing page can't embed the demo", async () => {
  const { code, err } = await check(await site({ headers: () => headersFor('/') }))
  expect(code).toBe(1)
  expect(err).toContain('/demo/ has Content-Security-Policy')
})

test('the live check fails when an older build is served', async () => {
  const { code, err } = await check(await site({ changed: { '/': '<!doctype html><title>Mynd</title>' } }))
  expect(code).toBe(1)
  expect(err).toContain('not this build')
})

test('the live check fails when something is added to the page', async () => {
  const added = '<script src="https://static.cloudflareinsights.com/beacon.min.js"></script></body>'
  const { code, err } = await check(await site({ changed: { '/': built('index.html').toString().replace('</body>', added) } }))
  expect(code).toBe(1)
  expect(err).toContain('not this build')
})

test('the live check fails when a file the page loads later is wrong', async () => {
  const chunk = `/assets/${fs.readdirSync(path.join(root, 'dist-hosted/assets')).find(f => /^HostedApp.*\.js$/.test(f))}`
  const { code, err } = await check(await site({ changed: { [chunk]: '' } }))
  expect(code).toBe(1)
  expect(err).toContain(`${chunk} is not this build`)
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
