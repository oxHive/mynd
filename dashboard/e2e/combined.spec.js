import { test, expect, createMemory, showAs, API_BASE } from './fixtures.js'

// One screen for graph, list, tree and the open memory (MYND-026).
const canvas = page => page.locator('canvas')
const details = page => page.getByRole('region', { name: 'Memory details' })
const title = page => page.locator('#mem-title')
const body = page => page.getByTestId('details-body')
const search = page => page.getByRole('textbox', { name: 'Search memories' })
const viewButton = (page, name) => page.getByRole('group', { name: 'Show memories as' }).getByRole('button', { name })
const card = (page, name) => page.locator('.memory-card', { hasText: name })
const leaf = (page, name) => page.locator('button[data-memory-id]', { hasText: name })
const closeButton = page => page.getByRole('button', { name: 'Close details' })
const left = page => page.getByTestId('left')
const cursor = page => canvas(page).evaluate(el => el.style.cursor)
const nextFrame = page => page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))))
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
  await expect(body(page)).toBeFocused()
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
  await nextFrame(page)
  await page.keyboard.press('Enter')
  await expect(details(page)).toBeVisible()
  await expect(card(page, 'Alpha')).toBeFocused()
  await page.setViewportSize({ width: 900, height: 800 })
  await expect(body(page)).toBeFocused()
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

test('closing returns focus to a card in a collapsed group, opening the group', async ({ page, api }) => {
  await seed(page, api)
  await showAs(page, 'List')
  await card(page, 'Beta').click()
  const group = page.getByRole('button', { name: /^e2e/ })
  await group.click()
  await expect(group).toHaveAttribute('aria-expanded', 'false')
  await expect(card(page, 'Beta')).toBeHidden()
  await closeButton(page).click()
  await expect(card(page, 'Beta')).toBeFocused()
  await expect(group).toHaveAttribute('aria-expanded', 'true')
})

test('switching to List shows the card of the open memory, far down and in a collapsed group', async ({ page, api }) => {
  for (let i = 0; i < 30; i++) await createMemory(api, { title: `Filler ${i}`, tags: ['project:e2e'] })
  await page.goto('/#/memories')
  await showAs(page, 'List')
  await expect(page.locator('.memory-card')).toHaveCount(30)
  // Memories made in the same second have no fixed order, so take whichever is last.
  const far = page.locator(`[data-memory-id="${await page.locator('.memory-card').last().getAttribute('data-memory-id')}"]`)
  await expect(far).not.toBeInViewport()
  await far.click()
  const group = page.getByRole('button', { name: /^e2e/ })
  await group.click()
  await showAs(page, 'Tree')
  await showAs(page, 'List')
  await expect(group).toHaveAttribute('aria-expanded', 'true')
  await expect(far).toBeInViewport()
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

const auditPanel = page => page.getByRole('button', { name: 'Run audit' })
const flagButton = page => page.getByRole('button', { name: 'Flag for review' })
const flagOption = page => page.getByRole('button', { name: 'outdated' })
async function openFromSearch(page, name) {
  await search(page).fill(name)
  await search(page).press('Enter')
  await expect(title(page)).toHaveValue(name)
  await search(page).fill('')
}
async function panCursor(page) {
  const box = await canvas(page).boundingBox()
  await page.mouse.move(box.x + 40, box.y + 40)
  await page.mouse.move(box.x + 50, box.y + 50)
  return cursor(page)
}

for (const width of [1280, 900]) {
  test(`Escape closes an open menu first and alone, wherever the focus is, at ${width}px`, async ({ page, api }) => {
    await page.setViewportSize({ width, height: 800 })
    await seed(page, api)
    await openFromSearch(page, 'Alpha')
    const filters = page.getByRole('group', { name: 'Filters' })
    await page.getByRole('button', { name: 'Filter', exact: true }).click()
    await filters.getByText('Layer', { exact: true }).click() // not focusable
    await page.keyboard.press('Escape')
    await expect(filters).toBeHidden()
    await expect(details(page)).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(details(page)).toBeHidden()

    await openFromSearch(page, 'Alpha')
    await flagButton(page).click()
    const box = await flagOption(page).locator('..').boundingBox()
    await page.mouse.click(box.x + box.width / 2, box.y + 2) // the padding
    await expect(flagOption(page)).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(flagOption(page)).toBeHidden()
    await expect(details(page)).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(details(page)).toBeHidden()
  })
}

test('the flag menu closes with its memory', async ({ page, api }) => {
  await seed(page, api)
  await openFromSearch(page, 'Alpha')
  await flagButton(page).click()
  await page.keyboard.press('/')
  await page.keyboard.type('Beta')
  await page.keyboard.press('Enter')
  await expect(title(page)).toHaveValue('Beta')
  await expect(flagOption(page)).toHaveCount(0)
  await flagButton(page).click()
  await closeButton(page).focus()
  await page.keyboard.press('Enter')
  await openFromSearch(page, 'Beta')
  await expect(flagOption(page)).toHaveCount(0)
})

test('Enter on "N more in other projects" only clears the project filter', async ({ page, api }) => {
  await createMemory(api, { title: 'Gamma', tags: ['project:other'] })
  await seed(page, api)
  await page.getByRole('button', { name: 'Filter', exact: true }).click()
  await page.getByRole('group', { name: 'Filters' }).locator('select').selectOption({ label: 'other (1)' })
  await page.getByRole('button', { name: 'Done' }).click()
  await search(page).fill('a')
  const more = page.getByRole('button', { name: '2 more in other projects' })
  await more.focus()
  await page.keyboard.press('Enter')
  await expect(more).toBeHidden()
  await expect(search(page)).toBeFocused()
  await expect(details(page)).toBeHidden()
  await page.keyboard.press('Enter') // a press of its own opens the best match
  await expect(details(page)).toBeVisible()
})

test("Space in the details' text scrolls; Escape from there leaves pan mode", async ({ page, api }) => {
  const long = Array.from({ length: 80 }, (_, i) => `Line ${i}`).join('\n\n')
  await createMemory(api, { title: 'Long', content: long })
  await seed(page, api)
  const scrolled = () => body(page).evaluate(el => el.scrollTop)
  await openFromSearch(page, 'Long')
  await details(page).getByText('Line 3', { exact: true }).click()
  await page.keyboard.press('Space')
  await expect.poll(scrolled).toBeGreaterThan(100)
  expect(await panCursor(page)).not.toBe('grab')

  await page.evaluate(() => document.activeElement.blur())
  await page.keyboard.press('Space')
  expect(await panCursor(page)).toBe('grab')
  await body(page).click({ position: { x: 10, y: 200 } })
  await page.keyboard.press('Escape')
  expect(await panCursor(page)).not.toBe('grab')
  await expect(details(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(details(page)).toBeHidden()

  // Covering the left side moves the focus to the text, where Space scrolls too.
  await page.setViewportSize({ width: 900, height: 800 })
  await nextFrame(page)
  await showAs(page, 'List')
  await card(page, 'Long').focus()
  await page.keyboard.press('Enter')
  await expect(body(page)).toBeFocused()
  await body(page).evaluate(el => { el.scrollTop = 0 })
  await page.keyboard.press('Space')
  await expect.poll(scrolled).toBeGreaterThan(100)
})

test('opening a memory or New closes the audit panel, a background refresh does not', async ({ page, api }) => {
  const { a } = await seed(page, api)
  const openAudit = async () => {
    await page.getByRole('button', { name: 'audit', exact: true }).click()
    await expect(auditPanel(page)).toBeVisible()
    await expect(title(page)).toBeHidden()
  }
  const shows = async name => {
    await expect(auditPanel(page)).toBeHidden()
    await expect(title(page)).toBeVisible()
    await expect(title(page)).toHaveValue(name)
  }
  await openAudit()
  await clickAlpha(page)
  await shows('Alpha')
  await expect(canvas(page)).toBeFocused()

  await openAudit() // Alpha is open behind it
  await clickAlpha(page)
  await shows('Alpha')

  await openAudit()
  await search(page).fill('Beta')
  await search(page).press('Enter')
  await shows('Beta')
  await expect(search(page)).toBeFocused()
  await search(page).fill('')

  await showAs(page, 'List')
  await openAudit()
  await card(page, 'Alpha').click()
  await shows('Alpha')
  await expect(card(page, 'Alpha')).toBeFocused()

  await openAudit()
  const resp = await api.patch(`${API_BASE}/api/v1/memories/${a.id}`, { data: { title: 'Alpha elsewhere' } })
  expect(resp.ok()).toBeTruthy()
  await expect(title(page)).toHaveValue('Alpha elsewhere')
  await expect(auditPanel(page)).toBeVisible()

  const newButton = page.getByRole('button', { name: /^New/ })
  await newButton.click()
  await expect(auditPanel(page)).toBeHidden()
  await expect(title(page)).toBeFocused()
  await openAudit() // the new memory is open behind it
  await newButton.click()
  await expect(auditPanel(page)).toBeHidden()
  await expect(title(page)).toBeFocused()

  await page.setViewportSize({ width: 900, height: 800 })
  await page.getByRole('button', { name: 'Close and keep the draft' }).click()
  await openAudit()
  await card(page, 'Beta').click()
  await shows('Beta')
  await expect(body(page)).toBeFocused()
})

test('Ctrl+S in a dialog saves nothing', async ({ page, api }) => {
  await seed(page, api)
  await clickAlpha(page)
  await title(page).fill('Alpha edited')
  await page.getByRole('button', { name: 'Reset', exact: true }).click()
  await page.keyboard.press('Control+s')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toBeHidden()
  await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeEnabled()
  await expect(page.getByText('Changes saved')).toHaveCount(0)
})

test('Escape in a dialog leaves pan mode on, also when nothing has focus', async ({ page, api }) => {
  await seed(page, api)
  await clickAlpha(page)
  await page.keyboard.press('Space')
  await page.getByRole('button', { name: 'Delete memory' }).click()
  await page.getByRole('dialog').getByText('will be permanently deleted').click()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toBeHidden()
  expect(await panCursor(page)).toBe('grab')
})

test('saving by keyboard keeps the focus in the details', async ({ page, api }) => {
  await seed(page, api)
  const inside = () => details(page).evaluate(el => el.contains(document.activeElement))
  await page.getByRole('button', { name: /^New/ }).click()
  await page.keyboard.type('Typed')
  await page.locator('#mem-content').fill('text')
  await page.getByRole('button', { name: 'Create', exact: true }).focus()
  await page.keyboard.press('Enter')
  await expect(page.getByText('Memory created')).toBeVisible()
  await nextFrame(page)
  expect.soft(await inside(), 'after Create').toBe(true)
  await title(page).fill('Typed again')
  await page.getByRole('button', { name: 'Save', exact: true }).focus()
  await page.keyboard.press('Enter')
  await expect(page.getByText('Changes saved')).toBeVisible()
  await nextFrame(page)
  expect.soft(await inside(), 'after Save').toBe(true)
})

test('#/graph opened from another view stays in the address, and Back returns there', async ({ page, api }) => {
  await createMemory(api, { title: 'Alpha' })
  await page.goto('/#/analytics')
  await expect(page.locator('aside > nav [aria-current="page"]')).toContainText('Analytics')
  await page.evaluate(() => { location.hash = '#/graph' })
  await expect(canvas(page)).toBeVisible()
  await expect(page).toHaveURL(/#\/graph$/)
  await page.goBack()
  await expect(page).toHaveURL(/#\/analytics$/)
  await expect(canvas(page)).toBeHidden()
})

test('a background refresh leaves the flag menu open, with the focus in it', async ({ page, api }) => {
  await seed(page, api)
  await openFromSearch(page, 'Alpha')
  await flagButton(page).focus()
  await page.keyboard.press('Enter')
  await page.keyboard.press('Tab')
  const option = page.getByRole('button', { name: 'incorrect' })
  await expect(option).toBeFocused()
  await createMemory(api, { title: 'Unrelated' })
  await expect(page.getByText('3 memories', { exact: true })).toBeVisible()
  await nextFrame(page)
  await expect(option).toBeFocused()
})

test('resetting, or choosing a version, by keyboard keeps the focus in the details', async ({ page, api }) => {
  const { a } = await seed(page, api)
  const inside = () => details(page).evaluate(el => el.contains(document.activeElement))
  const press = async button => {
    await button.focus()
    await page.keyboard.press('Enter')
    await expect(button).toBeHidden()
    await nextFrame(page)
  }
  await openFromSearch(page, 'Alpha')
  await title(page).fill('Mine')
  await page.getByRole('button', { name: 'Reset', exact: true }).focus()
  await page.keyboard.press('Enter')
  await press(page.getByRole('dialog').getByRole('button', { name: 'Reset' }))
  await expect(title(page)).toHaveValue('Alpha')
  expect.soft(await inside(), 'after Reset').toBe(true)

  for (const choice of ['Keep my draft', 'Load latest version']) {
    await title(page).fill(`Mine before ${choice}`)
    const resp = await api.patch(`${API_BASE}/api/v1/memories/${a.id}`, { data: { title: `Theirs, ${choice}` } })
    expect(resp.ok()).toBeTruthy()
    await press(page.getByRole('button', { name: choice }))
    expect.soft(await inside(), `after ${choice}`).toBe(true)
  }
})

for (const [width, px] of [[1366, 20], [1366, 14], [800, 14]]) {
  test(`the filter menu fits a ${width}px window at a ${px}px base font size`, async ({ page, api }) => {
    await page.setViewportSize({ width, height: 650 })
    await page.addInitScript(size => localStorage.setItem('mynd.baseFontPx', size), px)
    await seed(page, api)
    await page.getByRole('button', { name: 'Filter', exact: true }).click()
    const menu = await page.getByRole('group', { name: 'Filters' }).boundingBox()
    expect(menu.x).toBeGreaterThanOrEqual(0)
    expect(menu.x + menu.width).toBeLessThanOrEqual(width)
    expect(menu.y + menu.height).toBeLessThanOrEqual(650)
    await page.getByRole('button', { name: 'Done' }).click({ timeout: 2000 })
    await expect(page.getByRole('group', { name: 'Filters' })).toHaveCount(0)
  })
}

test('narrower details are narrower at a large base font size too', async ({ page, api }) => {
  await page.setViewportSize({ width: 1366, height: 700 })
  await page.addInitScript(() => localStorage.setItem('mynd.baseFontPx', '20'))
  await seed(page, api)
  await showAs(page, 'List')
  await card(page, 'Alpha').click()
  const { width } = await details(page).boundingBox()
  await page.getByRole('button', { name: 'Make details narrower' }).click()
  expect((await details(page).boundingBox()).width).toBeLessThan(width)
})
