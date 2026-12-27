import fs from 'node:fs'
import { test, expect, createMemory, showAs, API_BASE } from './fixtures.js'

// What the Graph and Memories screens could do before they became one (#263), where no other test covers it.
const canvas = page => page.locator('canvas')
const content = page => page.locator('#mem-content')
const card = (page, m) => page.locator(`.memory-card[data-memory-id="${m.id}"]`)
const button = (page, name) => page.getByRole('button', { name, exact: true })

// Alpha at (200, 200) and Beta at (200, 320), linked, with world space == canvas pixels (as in graph-drag.spec.js).
async function seed(page, api) {
  const a = await createMemory(api, { title: 'Alpha', content: 'first text', tags: ['project:e2e'] })
  const b = await createMemory(api, { title: 'Beta', content: 'second text', tags: ['project:e2e'] })
  const made = await api.post(`${API_BASE}/api/v1/edges`, { data: { source_id: a.id, target_id: b.id, relationship: 'sibling' } })
  expect(made.ok()).toBeTruthy()
  await page.addInitScript(pins => {
    if (localStorage.getItem('mynd.graph.pinned')) return
    localStorage.setItem('mynd.graph.camera', JSON.stringify({ x: 0, y: 0, k: 1 }))
    localStorage.setItem('mynd.graph.pinned', JSON.stringify(pins))
  }, { [a.id]: { x: 200, y: 200 }, [b.id]: { x: 200, y: 320 } })
  await page.goto('/#/memories')
  await expect(page.getByRole('status').filter({ hasText: '2 memories' })).toBeVisible()
  return { a, b }
}
async function openInList(page, m) {
  await showAs(page, 'List')
  await card(page, m).click()
}

test('graph: hover card, edge tooltip, zoom levels and re-layout', async ({ page, api }) => {
  const { a, b } = await seed(page, api)
  let box = await canvas(page).boundingBox()
  const hover = async (x, y) => {
    await page.mouse.move(box.x + x + 1, box.y + y)
    await page.mouse.move(box.x + x, box.y + y)
  }
  const left = page.getByTestId('left')
  await hover(200, 200)
  await expect(left.getByText('first text')).toBeVisible()
  await expect(left.getByText('1 connection', { exact: true })).toBeVisible()

  // Only a suggestion has a tooltip.
  const { edges } = await (await api.get(`${API_BASE}/api/v1/edges`)).json()
  expect((await api.patch(`${API_BASE}/api/v1/edges/${edges[0].id}`, { data: { status: 'pending' } })).ok()).toBeTruthy()
  await expect(page.getByText('1 suggested connection')).toBeVisible()
  box = await canvas(page).boundingBox() // the suggestions bar moved it down
  await hover(200, 260)
  await expect(left.getByText('first text')).toBeHidden()
  await expect(page.locator('.hm-tooltip')).toHaveText('sibling')

  const level = n => expect(left.getByText(`L${n}`, { exact: true })).toBeVisible()
  await level(2)
  await button(page, 'Zoom in').click()
  await level(3)
  await button(page, 'Reset zoom').click()
  await level(2)
  await button(page, 'Zoom out').click()
  await level(1)

  const pins = () => page.evaluate(() => Object.keys(JSON.parse(localStorage.getItem('mynd.graph.pinned') || '{}')))
  expect((await pins()).sort()).toEqual([a.id, b.id].sort())
  await button(page, 'Re-layout graph').click()
  await expect.poll(pins).toEqual([])
})

test('details: Markdown and Raw, an @ mention, the token count, tags, and a draft that survives a reload', async ({ page, api }) => {
  const { a, b } = await seed(page, api)
  await openInList(page, a)
  await expect(button(page, 'Markdown')).toHaveAttribute('aria-pressed', 'true')
  await button(page, 'Raw').click()
  await expect(content(page)).toHaveValue('first text')
  const count = page.getByTestId('details-body').getByText(/^\d+\/\d+$/)
  await expect(count).toBeVisible()
  const before = await count.textContent()

  await content(page).press('End')
  await content(page).pressSequentially(' see @Bet')
  await expect(button(page, 'Beta').last()).toBeVisible()
  await page.keyboard.press('Enter')
  await page.keyboard.press('ArrowDown') // sibling, then parent
  await page.keyboard.press('Enter')
  const text = `first text see [Beta](parent:${b.id})`
  await expect(content(page)).toHaveValue(text)
  await expect(count).not.toHaveText(before)

  const addTag = page.getByRole('combobox', { name: 'Add tag' })
  await addTag.fill('topic:new')
  await addTag.press('Enter')
  await page.reload()
  await openInList(page, a)
  await button(page, 'Raw').click()
  await expect(content(page)).toHaveValue(text)
  await button(page, 'Save').click()
  await expect(page.getByText('Changes saved')).toBeVisible()
  const saved = await (await api.get(`${API_BASE}/api/v1/memories/${a.id}`)).json()
  expect(saved.content).toBe(text)
  expect(saved.tags.sort()).toEqual(['project:e2e', 'topic:new'])

  await content(page).fill('word '.repeat(3000))
  await expect(page.getByTitle(/^Exceeds max_content_tokens/)).toBeVisible()
})

test('details: download, flag and delete', async ({ page, api }) => {
  const { a, b } = await seed(page, api)
  await openInList(page, a)
  const [file] = await Promise.all([page.waitForEvent('download'), button(page, 'Download as Markdown').click()])
  expect(file.suggestedFilename()).toBe('alpha.md')
  expect(fs.readFileSync(await file.path(), 'utf8')).toBe('first text')

  await button(page, 'Flag for review').click()
  await button(page, 'outdated').click()
  await expect(page.getByText('Flagged as outdated')).toBeVisible()
  const { items } = await (await api.get(`${API_BASE}/api/v1/feedback`)).json()
  expect(items.filter(f => f.memory_id === a.id).map(f => f.signal)).toEqual(['outdated'])

  await button(page, 'Delete memory').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete', exact: true }).click()
  await expect(card(page, a)).toHaveCount(0)
  await expect(page.getByRole('region', { name: 'Memory details' })).toBeHidden()
  await expect(card(page, b)).toBeVisible()
  expect((await api.get(`${API_BASE}/api/v1/memories/${a.id}`)).status()).toBe(404)
})

test('a tag expression with more than 50 matches shows all of them in every view', async ({ page, api }) => {
  await Promise.all(Array.from({ length: 60 }, (_, i) => createMemory(api, { title: `Hit ${i}`, tags: ['project:e2e', 'area:cli'] })))
  await createMemory(api, { title: 'Miss', tags: ['project:e2e'] })
  await page.goto('/#/memories')
  await page.getByRole('textbox', { name: 'Search memories' }).fill('tag:area:cli & !tag:area:web')
  for (const view of ['Graph', 'List', 'Tree']) {
    await showAs(page, view)
    await expect(page.getByRole('status').filter({ hasText: /^\s*60 of 61/ })).toBeVisible()
    if (view !== 'Graph') await expect(page.getByTestId('left').locator('[data-memory-id]')).toHaveCount(60)
  }
})

test('a link from Feedback opens the memory, clearing the filter that hides it', async ({ page, api }) => {
  const { a } = await seed(page, api)
  expect((await api.post(`${API_BASE}/api/v1/feedback`, { data: { memory_id: a.id, signal: 'outdated' } })).ok()).toBeTruthy()
  await page.reload()
  await page.getByRole('textbox', { name: 'Search memories' }).fill('second')
  await page.locator('aside > nav button', { hasText: 'Feedback' }).click()
  await page.getByRole('tab', { name: 'feedback' }).click()
  await button(page, a.id).click() // feedback comes without a title
  await expect(page.locator('#mem-title')).toHaveValue('Alpha')
  await expect(page.getByRole('textbox', { name: 'Search memories' })).toHaveValue('')
})
