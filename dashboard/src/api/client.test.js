import { afterEach, expect, it, vi } from 'vitest'
import * as client from './client.js'

afterEach(() => vi.unstubAllGlobals())

it("openEvents opens the server's event stream", async () => {
  const urls = []
  vi.stubGlobal('EventSource', class { constructor(url) { urls.push(url) } })
  await client.openEvents()
  expect(urls).toHaveLength(1)
  expect(urls[0]).toMatch(/\/api\/v1\/events$/)
})
