import { test, expect, createMemory } from './fixtures.js'

// The real backend has no newer release to offer, so its update state is mocked.
async function mockUpdate(page, overrides = {}) {
  const body = {
    available: true, platform_supported: true, apply_enabled: true, upgrade_command: null, status: 'idle',
    current_version: '0.25.0', latest_version: '0.26.0', release_url: null, update_started_at: null, error: null,
    release_notes_md: '### Bug Fixes\n\n' + Array.from({ length: 60 }, (_, i) => `- fix number ${i} (\`abc${i}\`)`).join('\n'),
    ...overrides,
  }
  await page.route('**/api/v1/update', route => route.fulfill({ json: body }))
}
const card = page => page.getByRole('button', { name: /^Update available/ })
const css = (locator, prop) => locator.evaluate((el, p) => getComputedStyle(el)[p], prop)

for (const width of [1400, 1024]) {
  test(`the update card differs from the sidebar at ${width}px and reacts to hover`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 })
    await mockUpdate(page)
    await page.goto('/#/memories')
    const rest = await css(card(page), 'backgroundColor')
    expect(rest).not.toBe('rgba(0, 0, 0, 0)')
    expect(await css(card(page), 'borderTopWidth')).toBe('1px')
    await card(page).hover()
    await expect.poll(() => css(card(page), 'backgroundColor')).not.toBe(rest)
  })
}

const dialog = page => page.getByRole('dialog', { name: /^Update available/ })

test('the dialog is nearly full height and its notes scroll from the keyboard', async ({ page }) => {
  await page.setViewportSize({ width: 1400, height: 900 })
  await mockUpdate(page)
  await page.goto('/#/memories')
  await card(page).click()
  // Polled: it scales in.
  await expect.poll(async () => Math.round((await dialog(page).boundingBox()).width)).toBe(820)
  expect(Math.round((await dialog(page).boundingBox()).height)).toBe(836)
  const notes = page.getByRole('region', { name: 'Release notes' })
  expect(await css(notes.locator('.hm-markdown'), 'fontSize')).toBe('14px')
  expect(await css(notes.locator('code').first(), 'fontSize')).toBe('12px')
  await notes.focus()
  await page.keyboard.press('End')
  await expect.poll(() => notes.evaluate(el => el.scrollTop)).toBeGreaterThan(0)
})

test('the buttons stay on screen at the largest base font in a short window', async ({ page }) => {
  const size = { width: 1024, height: 600 }
  await page.setViewportSize(size)
  await page.addInitScript(() => localStorage.setItem('mynd.baseFontPx', '20'))
  await mockUpdate(page)
  await page.goto('/#/memories')
  await card(page).click()
  for (const el of [dialog(page), page.getByRole('button', { name: 'Later' }), page.getByRole('button', { name: 'Update', exact: true })]) {
    const b = await el.boundingBox()
    expect(b.x).toBeGreaterThanOrEqual(0)
    expect(b.y).toBeGreaterThanOrEqual(0)
    expect(b.x + b.width).toBeLessThanOrEqual(size.width)
    expect(b.y + b.height).toBeLessThanOrEqual(size.height)
  }
})

test('closing returns focus to the sidebar card', async ({ page }) => {
  await mockUpdate(page)
  await page.goto('/#/memories')
  await card(page).focus()
  await page.keyboard.press('Enter')
  await expect(dialog(page).getByRole('heading', { name: /^Update available/ })).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(dialog(page)).toBeHidden()
  await expect(card(page)).toBeFocused()
})

test('a refused update can be retried or closed', async ({ page }) => {
  await mockUpdate(page)
  await page.route('**/api/v1/update/apply', route => route.fulfill({ status: 409, json: { error: 'update already in progress' } }))
  await page.goto('/#/memories')
  await card(page).click()
  await page.getByRole('button', { name: 'Update', exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('update already in progress')
  await expect(page.getByRole('button', { name: 'Retry update' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog(page)).toBeHidden()
})

// With a memory, the graph is mounted behind every page and listens for Space (pan mode).
test('Space scrolls the release notes when there are memories', async ({ page, api }) => {
  await createMemory(api, { title: 'behind the dialog' })
  await mockUpdate(page)
  await page.goto('/#/graph')
  await expect(page.locator('.graph-canvas')).toBeVisible()
  await card(page).click()
  const notes = page.getByRole('region', { name: 'Release notes' })
  await notes.focus()
  await page.keyboard.press('Space')
  await expect.poll(() => notes.evaluate(el => el.scrollTop)).toBeGreaterThan(0)
})
