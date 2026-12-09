import { test, expect } from './fixtures.js'

// Icon rail below 1280px (MYND-010). Requesting `api` empties the store, so no badge text joins a nav name.
const RAIL = { width: 1024, height: 800 }
// :has(> nav): Settings keeps its own <aside> in the DOM (v-show).
const aside = page => page.locator('aside:has(> nav)')
const navItem = (page, name) => aside(page).locator('nav').getByRole('button', { name, exact: true })
const navLabel = (page, name) => navItem(page, name).locator('.nav__label')
const box = locator => locator.boundingBox()

async function tabTo(page, locator, max = 40) {
  for (let i = 0; i < max; i++) {
    await page.keyboard.press('Tab')
    if (await locator.evaluate(el => el === document.activeElement)) return
  }
  throw new Error(`Tab never reached ${locator} in ${max} presses`)
}

test.beforeEach(async ({ page, api }) => {
  await page.setViewportSize(RAIL)
})

test('at 1280px the sidebar keeps its full width and labels', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/#/memories')
  expect((await box(aside(page))).width).toBe(248)
  await expect(navLabel(page, 'Memories')).toHaveCSS('opacity', '1')
  await expect(aside(page).getByText('Mynd', { exact: true })).toBeVisible()
})

test('at 1279px it is a 68px rail and every item keeps its name', async ({ page }) => {
  await page.setViewportSize({ width: 1279, height: 800 })
  await page.goto('/#/memories')
  expect((await box(aside(page))).width).toBe(68)
  for (const name of ['Memories', 'Graph', 'Analytics', 'Feedback', 'Settings']) {
    await expect(navItem(page, name)).toHaveCount(1)
    await expect(navLabel(page, name)).toHaveCSS('opacity', '0')
    await expect(navLabel(page, name)).not.toHaveCSS('display', 'none')
  }
  await expect(aside(page).getByText('Mynd', { exact: true })).toBeHidden()
})

test('a rail label shows 12px right of its item on hover and on keyboard focus', async ({ page }) => {
  await page.goto('/#/memories')
  await navItem(page, 'Graph').hover()
  await expect(navLabel(page, 'Graph')).toHaveCSS('opacity', '1')
  const [i, l] = [await box(navItem(page, 'Graph')), await box(navLabel(page, 'Graph'))]
  expect(Math.abs(l.x - (i.x + i.width + 12))).toBeLessThanOrEqual(1)
  await page.mouse.move(600, 400)
  await expect(navLabel(page, 'Graph')).toHaveCSS('opacity', '0')
  await tabTo(page, navItem(page, 'Analytics'))
  await expect(navLabel(page, 'Analytics')).toHaveCSS('opacity', '1')
})

test('hidden rail labels let clicks through to the content', async ({ page }) => {
  await page.goto('/#/memories')
  const [a, i] = [await box(aside(page)), await box(navItem(page, 'Memories'))]
  const hitsSidebar = await page.evaluate(([x, y]) => !!document.elementFromPoint(x, y)?.closest('aside'),
    [a.x + a.width + 20, i.y + i.height / 2])
  expect(hitsSidebar).toBe(false)
})

test('the rail status card shows the dot and keeps the status for screen readers', async ({ page }) => {
  await page.goto('/#/memories')
  const state = aside(page).getByText('Connected', { exact: true })
  await expect(state).not.toHaveCSS('display', 'none')
  expect((await box(state)).width).toBeLessThanOrEqual(1)
  await expect(aside(page).getByText(/^localhost:\d+$/)).toBeHidden()
  await expect(aside(page).getByText('Conflicts', { exact: true })).toBeHidden()
  await expect(aside(page).locator('[title^="Connected to localhost:"]')).toHaveCount(1)
})
