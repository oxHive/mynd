import { test, expect, createMemory, showAs } from './fixtures.js'

// One screen for graph, list, tree and the open memory (MYND-026).
const canvas = page => page.locator('canvas')
const details = page => page.getByRole('region', { name: 'Memory details' })
const title = page => page.locator('#mem-title')
const search = page => page.getByRole('textbox', { name: 'Search memories' })
const viewButton = (page, name) => page.getByRole('group', { name: 'Show memories as' }).getByRole('button', { name })
const card = (page, name) => page.locator('.memory-card', { hasText: name })
const leaf = (page, name) => page.locator('button[data-memory-id]', { hasText: name })
const closeButton = page => page.getByRole('button', { name: 'Close details' })
const left = page => page.getByTestId('left')
const cursor = page => canvas(page).evaluate(el => el.style.cursor)
const live = page => page.locator('canvas ~ [aria-live="polite"]')

// Alpha at (200, 200) and Beta at (200, 320), with world space == canvas pixels (as in graph-drag.spec.js).
async function seed(page, api, hash = '#/memories') {
  const a = await createMemory(api, { title: 'Alpha', content: 'first text', tags: ['project:e2e'] })
  const b = await createMemory(api, { title: 'Beta', content: 'second text', tags: ['project:e2e'] })
  await page.addInitScript(pins => {
    if (localStorage.getItem('mynd.graph.pinned')) return
    localStorage.setItem('mynd.graph.camera', JSON.stringify({ x: 0, y: 0, k: 1 }))
    localStorage.setItem('mynd.graph.pinned', JSON.stringify(pins))
  }, { [a.id]: { x: 200, y: 200 }, [b.id]: { x: 200, y: 320 } })
  await page.goto('/' + hash)
  await expect(canvas(page)).toBeVisible()
  return { a, b }
}
const clickAlpha = page => canvas(page).click({ position: { x: 200, y: 200 } })

test('#/graph and #/memories open the same screen on Graph', async ({ page, api }) => {
  await seed(page, api, '#/graph')
  await expect(viewButton(page, 'Graph')).toHaveAttribute('aria-pressed', 'true')
  await expect(page).toHaveURL(/#\/graph$/)
  await page.goto('/#/memories')
  await expect(viewButton(page, 'Graph')).toHaveAttribute('aria-pressed', 'true')

  // From List, #/graph switches to Graph, and Back leaves the screen as before.
  await page.locator('aside > nav button', { hasText: 'Analytics' }).click()
  await expect(page).toHaveURL(/#\/analytics$/)
  await page.locator('aside > nav button', { hasText: 'Memories' }).click()
  await expect(page).toHaveURL(/#\/memories$/)
  await showAs(page, 'List')
  await page.evaluate(() => { location.hash = '#/graph' })
  await expect(viewButton(page, 'Graph')).toHaveAttribute('aria-pressed', 'true')
  await expect(page).toHaveURL(/#\/graph$/)
  await page.goBack()
  await expect(page).toHaveURL(/#\/memories$/)
  await page.goBack()
  await expect(page).toHaveURL(/#\/analytics$/)
  await expect(canvas(page)).toBeHidden()
  await page.goForward()
  await expect(canvas(page)).toBeVisible()
})

test('a click in the graph opens the full editor beside it', async ({ page, api }) => {
  await seed(page, api)
  await expect(details(page)).toBeHidden()
  await clickAlpha(page)
  await expect(details(page).locator('#mem-title')).toHaveValue('Alpha')
  await expect(details(page)).toContainText('first text')
  await expect(canvas(page)).toBeVisible()
  const [c, d] = [await canvas(page).boundingBox(), await details(page).boundingBox()]
  expect(c.x + c.width).toBeLessThanOrEqual(d.x + 1)
})

test('details start at half and half and can be narrowed', async ({ page, api }) => {
  await page.setViewportSize({ width: 1920, height: 1000 })
  await seed(page, api)
  await clickAlpha(page)
  const widths = async () => [(await left(page).boundingBox()).width, (await details(page).boundingBox()).width]
  const [l, d] = await widths()
  expect(Math.abs(l - d)).toBeLessThanOrEqual(2)
  await page.getByRole('button', { name: 'Make details narrower' }).click()
  await expect.poll(async () => (await widths())[1]).toBe(520)
  await page.reload()
  await showAs(page, 'List')
  await card(page, 'Alpha').click()
  expect((await widths())[1]).toBe(520)
  await page.getByRole('button', { name: 'Back to half and half' }).click()
  await expect.poll(async () => Math.abs((await widths())[0] - (await widths())[1])).toBeLessThanOrEqual(2)
})

test('at 900px details cover the left side and the width button is hidden', async ({ page, api }) => {
  await page.setViewportSize({ width: 900, height: 800 })
  await seed(page, api)
  await showAs(page, 'List')
  await card(page, 'Alpha').focus()
  await page.keyboard.press('Enter')
  await expect(details(page)).toBeFocused()
  expect(await details(page).boundingBox()).toEqual(await left(page).boundingBox())
  await expect(page.getByRole('button', { name: 'Make details narrower' })).toBeHidden()
  await expect(left(page)).toHaveAttribute('inert', '')
  // A whole round of Tab presses never lands on the covered side.
  for (let i = 0; i < 40; i++) {
    await page.keyboard.press('Tab')
    expect(await left(page).evaluate(el => el.contains(document.activeElement))).toBe(false)
  }
  await closeButton(page).focus()
  await page.keyboard.press('Enter')
  await expect(details(page)).toBeHidden()
  await expect(left(page)).not.toHaveAttribute('inert')
  await expect(card(page, 'Alpha')).toBeFocused()

  // Making the window narrow while a card has focus covers that card.
  await page.setViewportSize({ width: 1280, height: 800 })
  // The page hears of the new width with its next frame.
  await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))))
  await page.keyboard.press('Enter')
  await expect(details(page)).toBeVisible()
  await expect(card(page, 'Alpha')).toBeFocused()
  await page.setViewportSize({ width: 900, height: 800 })
  await expect(details(page)).toBeFocused()
})

test('an unsaved edit survives switching view, memory and filter', async ({ page, api }) => {
  await seed(page, api)
  await clickAlpha(page)
  await title(page).fill('Alpha edited')
  for (const view of ['List', 'Tree', 'Graph', 'List']) {
    await showAs(page, view)
    await expect(title(page)).toHaveValue('Alpha edited')
  }
  await card(page, 'Beta').click()
  await expect(title(page)).toHaveValue('Beta')
  await search(page).fill('Beta')
  await expect(card(page, 'Alpha')).toHaveCount(0)
  await search(page).fill('')
  await expect(card(page, 'Alpha')).toContainText('DRAFT')
  await card(page, 'Alpha').click()
  await expect(title(page)).toHaveValue('Alpha edited')
  await search(page).fill('Beta') // hides the open memory in the list, not in the details
  await expect(title(page)).toHaveValue('Alpha edited')
})

test('/ focuses search in every view', async ({ page, api }) => {
  await seed(page, api)
  for (const view of ['Graph', 'List', 'Tree']) {
    await showAs(page, view)
    await expect(search(page)).not.toBeFocused()
    await page.keyboard.press('/')
    await expect(search(page)).toBeFocused()
    await expect(search(page)).toHaveValue('')
  }
})

test('Escape: menu, then pan mode, then details; the delete dialog closes alone', async ({ page, api }) => {
  await seed(page, api)
  await clickAlpha(page)
  await expect(details(page)).toBeVisible()
  const box = await canvas(page).boundingBox()

  await page.keyboard.press('Space') // the canvas has focus from the click
  await page.mouse.move(box.x + 40, box.y + 40)
  expect(await cursor(page)).toBe('grab')
  await page.getByRole('button', { name: 'Filter', exact: true }).click()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('group', { name: 'Filters' })).toBeHidden()
  await page.mouse.move(box.x + 42, box.y + 40)
  expect(await cursor(page)).toBe('grab')
  await page.keyboard.press('Escape')
  await page.mouse.move(box.x + 44, box.y + 40)
  expect(await cursor(page)).not.toBe('grab')
  await expect(details(page)).toBeVisible()

  await page.getByRole('button', { name: 'Delete memory' }).click()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toBeHidden()
  await expect(details(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(details(page)).toBeHidden()

  // After saving, the disabled Save button has no focus to give: Escape still closes.
  await clickAlpha(page)
  await title(page).fill('Alpha two')
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(page.getByText('Changes saved')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(details(page)).toBeHidden()
})

test('closing returns focus to the memory in Graph, List and Tree', async ({ page, api }) => {
  await seed(page, api)
  const closeByKey = async () => {
    await closeButton(page).focus()
    await page.keyboard.press('Enter')
    await expect(details(page)).toBeHidden()
  }
  await clickAlpha(page)
  await closeByKey()
  await expect(canvas(page)).toBeFocused()
  await expect(live(page)).toContainText('Alpha.')
  await showAs(page, 'List')
  await card(page, 'Beta').click()
  await closeByKey()
  await expect(card(page, 'Beta')).toBeFocused()
  await showAs(page, 'Tree')
  await leaf(page, 'Alpha').click()
  await closeByKey()
  await expect(leaf(page, 'Alpha')).toBeFocused()
  // Not shown any more: the view button.
  await showAs(page, 'List')
  await card(page, 'Beta').click()
  await search(page).fill('Alpha')
  await closeByKey()
  await expect(viewButton(page, 'List')).toBeFocused()
})

test('Space in List and Tree does not turn on pan mode', async ({ page, api }) => {
  await seed(page, api)
  for (const view of ['List', 'Tree']) {
    await showAs(page, view)
    await page.evaluate(() => document.activeElement.blur())
    await page.keyboard.press('Space')
    await showAs(page, 'Graph')
    const box = await canvas(page).boundingBox()
    await page.mouse.move(box.x + 40, box.y + 40)
    await page.mouse.move(box.x + 50, box.y + 50)
    await expect.poll(() => cursor(page)).toBe('default')
  }
  await showAs(page, 'List')
  await card(page, 'Alpha').focus()
  await page.keyboard.press('Space')
  await expect(title(page)).toHaveValue('Alpha')
})

test('pan mode left on in Graph does not swallow Escape in List', async ({ page, api }) => {
  await seed(page, api)
  await clickAlpha(page)
  await page.keyboard.press('Space')
  await showAs(page, 'List')
  await page.keyboard.press('Escape')
  await expect(details(page)).toBeHidden()
})

test('New, close, New: the text is still there; Cancel discards it', async ({ page, api }) => {
  await seed(page, api)
  const newButton = page.getByRole('button', { name: /^New/ })
  await newButton.click()
  await expect(title(page)).toBeFocused()
  await page.keyboard.type('Half a thought')
  await page.getByRole('button', { name: 'Close and keep the draft' }).click()
  await expect(title(page)).toBeHidden()
  await expect(newButton).toContainText('DRAFT')
  await newButton.click()
  await expect(title(page)).toHaveValue('Half a thought')
  await page.getByRole('button', { name: 'Cancel' }).click()
  await expect(title(page)).toBeHidden()
  await expect(newButton).not.toContainText('DRAFT')
  await newButton.click()
  await expect(title(page)).toHaveValue('')
})
