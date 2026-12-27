import { test, expect, createMemory, showAs, API_BASE } from './fixtures.js'

// What the server and other clients do to a memory while the dashboard shows it (#263).
const tags = ['project:e2e']
const button = (page, name) => page.getByRole('button', { name, exact: true })
const card = (page, m) => page.locator(`.memory-card[data-memory-id="${m.id}"]`)
const read = async (api, path) => (await api.get(`${API_BASE}/api/v1/${path}`)).json()

// A with a suggestion to B and one to C, each with a link to add to its text.
async function suggest(page, api) {
  const made = {}
  for (const title of ['A', 'B', 'C']) made[title] = await createMemory(api, { title, content: `text of ${title}`, tags })
  const edge = title => ({ source_id: made.A.id, target_id: made[title].id, relationship: 'sibling', status: 'pending', link_text: `to ${title}` })
  const resp = await api.post(`${API_BASE}/api/v1/import`, { data: { version: 1, memories: [], edges: [edge('B'), edge('C')] } })
  expect(resp.ok()).toBeTruthy()
  await page.goto('/#/memories')
  await expect(page.getByText('2 suggested connections')).toBeVisible()
  return made
}

test('"Accept all" adds the link of every suggestion', async ({ page, api }) => {
  const { A, B, C } = await suggest(page, api)
  await button(page, 'Accept all').click()
  await expect(page.getByText(/suggested connection/)).toHaveCount(0)
  await expect.poll(async () => (await read(api, `memories/${A.id}`)).content).toContain(`(sibling:${C.id})`)
  expect((await read(api, `memories/${A.id}`)).content).toContain(`(sibling:${B.id})`)
  expect((await read(api, 'edges')).edges.map(e => e.status)).toEqual(['active', 'active'])
})

test('accepting one suggestion, and saving, keep the other one', async ({ page, api }) => {
  const { A } = await suggest(page, api)
  await button(page, 'Review next').click()
  await expect(page.locator('#mem-title')).toHaveValue('A')
  // The open memory is the only one with suggestions: the button leads to them.
  await button(page, 'Review next').click()
  const accepts = page.locator('[data-accept]')
  await expect(accepts.first()).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(page.getByText('1 suggested connection')).toBeVisible()
  await button(page, 'Raw').click()
  await expect(page.locator('#mem-content')).toHaveValue(/sibling:/)
  await page.locator('#mem-title').fill('A, renamed')
  await button(page, 'Save').click()
  await expect.poll(async () => (await read(api, `memories/${A.id}`)).title).toBe('A, renamed')
  expect((await read(api, 'edges')).edges.map(e => e.status).sort()).toEqual(['active', 'pending'])
  await expect(accepts).toHaveCount(1)
})

test('an edit of a memory deleted elsewhere can be saved as a new one', async ({ page, api }) => {
  const m = await createMemory(api, { title: 'Doomed', content: 'old text', tags })
  await createMemory(api, { title: 'Other', tags })
  await page.goto('/#/memories')
  await showAs(page, 'List')
  await card(page, m).click()
  await button(page, 'Raw').click()
  await page.locator('#mem-content').fill('my edit')
  expect((await api.delete(`${API_BASE}/api/v1/memories/${m.id}`)).ok()).toBeTruthy()
  await expect(page.getByText('This memory was deleted elsewhere while you were editing.')).toBeVisible()
  await expect(button(page, 'Flag for review')).toBeDisabled()

  await page.reload() // and it is still there
  const nav = name => page.locator('aside > nav button', { hasText: name })
  await nav('Analytics').click()
  await expect(page.locator('.statgrid')).toContainText('0 personal · 1 workspace')
  await nav('Memories').click()
  await showAs(page, 'List')
  await expect(card(page, m)).toContainText('deleted')
  await card(page, m).click()
  await button(page, 'Raw').click()
  await expect(page.locator('#mem-content')).toHaveValue('my edit')
  await page.locator('#mem-title').fill('Doomed again')
  await button(page, 'Save').click()
  await expect(page.getByText('Memory created')).toBeVisible()
  await expect(page.getByText('This memory was deleted elsewhere')).toHaveCount(0)
  await expect(card(page, m)).toHaveCount(0)
  const { memories } = await read(api, 'memories')
  expect(memories.map(x => [x.title, x.content]).sort()).toEqual([['Doomed again', 'my edit'], ['Other', 'e2e test content']])
})

test('the focused card keeps the focus when its memory changes elsewhere', async ({ page, api }) => {
  const m = await createMemory(api, { title: 'First', tags: ['project:alpha'] })
  await createMemory(api, { title: 'Second', tags: ['project:beta'] })
  await page.goto('/#/memories')
  await showAs(page, 'List')
  await card(page, m).focus()
  await api.patch(`${API_BASE}/api/v1/memories/${m.id}`, { data: { title: 'Moved', tags: ['project:gamma'] } })
  await expect(card(page, m)).toContainText('Moved')
  await expect(card(page, m)).toBeFocused()
})

test('the graph label says DRAFT as soon as there is an unsaved edit, until it is reset', async ({ page, api }) => {
  const m = await createMemory(api, { title: 'Label', content: 'text', tags })
  await page.addInitScript(id => {
    localStorage.setItem('mynd.graph.camera', JSON.stringify({ x: 0, y: 0, k: 1 }))
    localStorage.setItem('mynd.graph.pinned', JSON.stringify({ [id]: { x: 200, y: 200 } }))
    const { fillText } = CanvasRenderingContext2D.prototype
    window.labels = []
    CanvasRenderingContext2D.prototype.fillText = function (text, ...at) { window.labels.push(text); return fillText.call(this, text, ...at) }
  }, m.id)
  await page.goto('/#/memories')
  await page.locator('canvas').click({ position: { x: 200, y: 200 } })
  await button(page, 'Raw').click()
  await page.mouse.move(0, 0)
  // Until nothing else redraws: the layout and the camera take a while to settle.
  const still = () => expect.poll(async () => {
    await page.evaluate(() => { window.labels = [] })
    await page.waitForTimeout(400)
    return page.evaluate(() => window.labels.length)
  }, { timeout: 15_000 }).toBe(0)
  // The last label drawn: its text, after the [DRAFT] in front of it if there is one.
  const last = () => page.evaluate(() => window.labels.slice(-2).join(''))
  await page.locator('#mem-content').focus()
  await still()
  await page.keyboard.type('x')
  await expect.poll(last).toBe('[DRAFT] Label')
  await button(page, 'Reset').click()
  await still()
  await page.getByRole('dialog').getByRole('button', { name: 'Reset', exact: true }).click()
  await expect.poll(last).toMatch(/^(?!.*DRAFT).*Label$/)
})

test('a change reloads the tree of its own project only', async ({ page, api }) => {
  const made = {}
  for (const p of ['a', 'b', 'c']) made[p] = await createMemory(api, { title: `root ${p}`, tags: [`project:${p}`, 'role:root'] })
  await page.goto('/#/memories')
  await showAs(page, 'Tree')
  for (const p of ['a', 'b', 'c']) await expect(page.getByText(`root ${p}`)).toBeVisible()
  const asked = []
  page.on('request', r => { const p = /projects\/(\w+)\/tree/.exec(r.url()); if (p) asked.push(p[1]) })
  await api.patch(`${API_BASE}/api/v1/memories/${made.b.id}`, { data: { title: 'root b, renamed' } })
  await expect(page.getByText('root b, renamed')).toBeVisible()
  await page.waitForTimeout(500)
  expect([...new Set(asked)]).toEqual(['b'])
})
