import { test, expect, createMemory, createTree, showAs, API_BASE } from './fixtures.js'

// Suggested connections in the details (MYND-026, MYND-011, #146).
const title = page => page.locator('#mem-title')
const accept = (page, name) => page.getByRole('button', { name: `Accept connection to ${name}` })
const reject = (page, name) => page.getByRole('button', { name: `Reject connection to ${name}` })
const open = (page, name) => page.locator('.memory-card', { hasText: name }).click()

// Alpha suggests Beta and Gamma, Gamma suggests Beta. The REST API makes edges without a link
// text, which an agent's suggestion has, so it is added to the answer.
async function seed(page, api, linkText = null) {
  const [a, b, c] = await Promise.all(['Alpha', 'Beta', 'Gamma'].map(t =>
    createMemory(api, { title: t, content: `${t} text`, tags: ['project:e2e'] })))
  for (const [source, target] of [[a, b], [a, c], [c, b]]) {
    const made = await api.post(`${API_BASE}/api/v1/edges`, { data: { source_id: source.id, target_id: target.id, relationship: 'sibling' } })
    const { id } = await made.json()
    expect((await api.patch(`${API_BASE}/api/v1/edges/${id}`, { data: { status: 'pending' } })).ok()).toBeTruthy()
  }
  if (linkText) {
    await page.route('**/api/v1/edges', async route => {
      const response = await route.fetch()
      const json = await response.json()
      json.edges.forEach(e => { if (e.status === 'pending') e.link_text = linkText })
      await route.fulfill({ response, json })
    })
  }
  await page.goto('/#/memories')
  await showAs(page, 'List')
  return { a, b, c }
}

test('accept and reject a suggestion by keyboard alone (#146)', async ({ page, api }) => {
  await seed(page, api)
  await page.locator('.memory-card', { hasText: 'Alpha' }).press('Enter')
  await accept(page, 'Beta').focus()
  await page.keyboard.press('Enter')
  await expect(accept(page, 'Gamma')).toBeFocused()
  await expect(page.locator('.conn-row', { hasText: 'Beta' })).toBeVisible()
  await page.keyboard.press('Shift+Tab')
  await expect(reject(page, 'Gamma')).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('button', { name: 'Close details' })).toBeFocused()
  await expect(page.locator('.conn-row')).toHaveCount(1)
  const { edges } = await (await api.get(`${API_BASE}/api/v1/edges`)).json()
  expect(edges.map(e => e.status).sort()).toEqual(['active', 'pending', 'rejected'])
})

test('opening a suggested memory by keyboard moves the focus to its details', async ({ page, api }) => {
  await seed(page, api)
  await open(page, 'Alpha')
  await page.getByRole('region', { name: 'Memory details' }).getByRole('button', { name: 'Beta', exact: true }).press('Enter')
  await expect(title(page)).toHaveValue('Beta')
  await expect(page.getByTestId('details-body')).toBeFocused()
})

test('an unsaved edit and the accepted link both survive saving', async ({ page, api }) => {
  const { a, b } = await seed(page, api, 'see beta')
  await open(page, 'Alpha')
  await page.getByRole('button', { name: 'Raw' }).click()
  await page.locator('#mem-content').fill('Alpha text, edited')
  await expect(page.getByText("Accepting adds a link to this memory's text.").first()).toBeVisible()
  await accept(page, 'Beta').click()
  await expect(page.locator('#mem-content')).toHaveValue(`Alpha text, edited\n\nSee also: [see beta](sibling:${b.id})`)
  await expect(page.getByText('updated elsewhere')).toBeHidden()
  await page.keyboard.press('Control+s')
  await expect(page.getByText('Changes saved')).toBeVisible()
  const saved = await (await api.get(`${API_BASE}/api/v1/memories/${a.id}`)).json()
  expect(saved.content).toBe(`Alpha text, edited\n\nSee also: [see beta](sibling:${b.id})`)
  await expect(page.locator('.conn-row', { hasText: 'Beta' })).toBeVisible()
})

test('Review next opens each memory with a suggestion in turn', async ({ page, api }) => {
  await seed(page, api)
  await expect(page.getByText('3 suggested connections')).toBeVisible()
  const next = page.getByRole('button', { name: 'Review next' })
  const seen = []
  for (let i = 0; i < 3; i++) {
    const before = seen.at(-1)
    await next.click()
    if (before) await expect(title(page)).not.toHaveValue(before)
    else await expect(title(page)).toBeVisible()
    seen.push(await title(page).inputValue())
  }
  expect(new Set(seen)).toEqual(new Set(['Alpha', 'Gamma']))
  expect(seen[2]).toBe(seen[0])
})

test('Reject all by keyboard clears the bar and keeps a place for the focus', async ({ page, api }) => {
  await seed(page, api)
  await page.getByRole('button', { name: 'Reject all' }).press('Enter')
  await expect(page.getByText('suggested connection')).toBeHidden()
  await expect(page.getByRole('button', { name: 'List', exact: true })).toBeFocused()
})

test('with audit fixes waiting, Review opens the audit panel', async ({ page, api }) => {
  await page.route('**/api/v1/audit-proposals*', route => route.fulfill({ json: { proposals: [{
    id: 'p1', project: 'e2e', layer: 'workspace', kind: 'stale-pointer', status: 'pending', summary: 'Fix it', reason: 'why', ops: [], base: {}, created_at: 1,
  }] } }))
  await seed(page, api)
  await expect(page.getByText('1 audit fix and 3 connection suggestions pending review')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Review next' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Review', exact: true }).click()
  await expect(page.getByText('Fix it')).toBeVisible()
})

test('the path opens the tree at that memory', async ({ page, api }) => {
  const { deep } = await createTree(api, 'alpha')
  await page.goto('/#/memories')
  await showAs(page, 'List')
  await page.locator(`.memory-card[data-memory-id="${deep.id}"]`).click()
  const path = page.getByRole('button', { name: 'Show in the tree: alpha, alpha keys, alpha leaked' })
  const row = page.locator(`[data-memory-id="${deep.id}"]`)
  await path.click()
  await expect(row).toBeFocused()
  await expect(title(page)).toHaveValue('Deep leaf')

  // Details that cover the tree close.
  await page.setViewportSize({ width: 900, height: 800 })
  await path.click()
  await expect(title(page)).toBeHidden()
  await expect(row).toBeFocused()
})
