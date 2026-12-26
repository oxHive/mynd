import { test as base, expect } from '@playwright/test'

const API_BASE = `http://127.0.0.1:${process.env.MYND_E2E_PORT || 3456}`

// Every test gets a clean memory store (DELETE /api/v1/memories/all) --
// the backend itself is only spun up once per Playwright run (see
// playwright.config.js's webServer), so tests can't rely on process
// isolation the way the Rust test suite does.
export const test = base.extend({
  api: async ({ request }, use) => {
    await request.delete(`${API_BASE}/api/v1/memories/all`)
    await use(request)
  },
})

export { expect, API_BASE }

export async function createMemory(request, { title, content = 'e2e test content', tags = [], layer } = {}) {
  const resp = await request.post(`${API_BASE}/api/v1/memories`, {
    data: { title, content, tags, layer },
  })
  expect(resp.ok()).toBeTruthy()
  return resp.json()
}

// A project with an index tree: root > Keys > Leaked > `leaf`, and a memory no index reaches. Returns them by name.
export async function createTree(request, project, leaf = 'Deep leaf') {
  const tags = [`project:${project}`]
  const index = (title, under, role = 'role:index') =>
    createMemory(request, { title, content: `[${under.title}](child:${under.id})`, tags: [...tags, role] })
      .then(({ id }) => ({ id, title }))
  const deep = { ...await createMemory(request, { title: leaf, tags }), title: leaf }
  const leaked = await index(`${project} leaked`, deep)
  const keys = await index(`${project} keys`, leaked)
  const root = await index(`${project} root`, keys, 'role:root')
  await createMemory(request, { title: `${project} loose`, tags })
  return { root, keys, leaked, deep }
}

// WCAG 2.x contrast ratio of two computed `rgb(r, g, b)` colors.
export function ratio(a, b) {
  // rgba() drops its alpha here, so a transparent fill would read as black.
  const opaque = s => { if (!s.startsWith('rgb(')) throw new Error(`ratio needs an opaque rgb() color, got ${s}`); return s }
  const lum = s => opaque(s).match(/\d+/g).slice(0, 3).map(n => n / 255)
    .map(c => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
    .reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i], 0)
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}

// Shows Memories as 'Graph', 'List' or 'Tree'.
export const showAs = (page, view) =>
  page.getByRole('group', { name: 'Show memories as' }).getByRole('button', { name: view }).click()
