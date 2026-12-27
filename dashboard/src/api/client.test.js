import { afterEach, expect, it, vi } from 'vitest'
import * as client from './client.js'
import { createMemory, deleteMemory, getMemory, getProjectTree, importMemories, listMemories, patchMemory } from './memories.js'

afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals() })

it("openEvents opens the server's event stream", async () => {
  const urls = []
  vi.stubGlobal('EventSource', class { constructor(url) { urls.push(url) } })
  await client.openEvents()
  expect(urls).toHaveLength(1)
  expect(urls[0]).toMatch(/\/api\/v1\/events$/)
})

// A server that never answers: fetch ends only when its signal does.
function hang() {
  const giveUp = new AbortController()
  const timeout = vi.spyOn(AbortSignal, 'timeout').mockReturnValue(giveUp.signal)
  const fetch = vi.fn((_, { signal }) => new Promise((_, reject) => signal?.addEventListener('abort', () => reject(signal.reason))))
  vi.stubGlobal('fetch', fetch)
  return { giveUp, timeout, fetch }
}

it.each([
  ['listMemories', () => listMemories(1000)], ['getMemory', () => getMemory('m')], ['createMemory', () => createMemory({})],
  ['patchMemory', () => patchMemory('m', {})], ['deleteMemory', () => deleteMemory('m')], ['getProjectTree', () => getProjectTree('a')],
])('%s gives up on a server that never answers', async (_, call) => {
  const { giveUp, timeout } = hang()
  const answer = call()
  expect(timeout).toHaveBeenCalledWith(30_000)
  giveUp.abort(new Error('timed out'))
  await expect(answer).rejects.toThrow('timed out')
})

it('an import may take as long as it needs', () => {
  const { fetch } = hang()
  importMemories({})
  expect(fetch.mock.calls[0][1].signal).toBeUndefined()
})
