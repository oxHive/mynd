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
  for (const name of ['Memories', 'Analytics', 'Feedback', 'Settings']) {
    await expect(navItem(page, name)).toHaveCount(1)
    await expect(navLabel(page, name)).toHaveCSS('opacity', '0')
    await expect(navLabel(page, name)).not.toHaveCSS('display', 'none')
  }
  await expect(aside(page).getByText('Mynd', { exact: true })).toBeHidden()
})

test('a rail label shows 12px right of its item on hover and on keyboard focus', async ({ page }) => {
  await page.goto('/#/memories')
  await navItem(page, 'Feedback').hover()
  await expect(navLabel(page, 'Feedback')).toHaveCSS('opacity', '1')
  const [i, l] = [await box(navItem(page, 'Feedback')), await box(navLabel(page, 'Feedback'))]
  expect(Math.abs(l.x - (i.x + i.width + 12))).toBeLessThanOrEqual(1)
  await page.mouse.move(600, 400)
  await expect(navLabel(page, 'Feedback')).toHaveCSS('opacity', '0')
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

// WCAG 1.4.13: content shown on focus can be dismissed without moving focus.
test('Escape hides a focused rail label and keeps focus on the item', async ({ page }) => {
  await page.goto('/#/graph')
  await tabTo(page, navItem(page, 'Analytics'))
  await expect(navLabel(page, 'Analytics')).toHaveCSS('opacity', '1')
  await page.keyboard.press('Escape')
  await expect(navLabel(page, 'Analytics')).toHaveCSS('opacity', '0')
  await expect(navItem(page, 'Analytics')).toBeFocused()
  // Space must still press the item, not toggle the graph's pan mode.
  await page.keyboard.press('Space')
  await expect(navItem(page, 'Analytics')).toHaveAttribute('aria-current', 'page')
  // The next focus shows tooltips again.
  await page.keyboard.press('Tab')
  await expect(navLabel(page, 'Feedback')).toHaveCSS('opacity', '1')
  await page.keyboard.press('Shift+Tab')
  await expect(navLabel(page, 'Analytics')).toHaveCSS('opacity', '1')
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

test.describe('theme flyout', () => {
  const trigger = page => page.getByRole('button', { name: /^Theme: / })
  const radio = (page, name) => page.getByRole('radio', { name })
  const flyout = page => page.getByRole('radiogroup', { name: 'Theme' })

  test('at 1280px the switcher sits in the card and there is no trigger', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 })
    await page.goto('/#/memories')
    await expect(trigger(page)).toBeHidden()
    await expect(radio(page, 'Dark theme')).toBeVisible()
  })

  test('hover opens it 10px right of the trigger, and an option sets the theme', async ({ page }) => {
    await page.goto('/#/memories')
    await expect(radio(page, 'Dark theme')).toBeHidden()
    await trigger(page).hover()
    await expect(radio(page, 'Dark theme')).toBeVisible()
    const t = await box(trigger(page))
    await expect.poll(async () => Math.round((await box(flyout(page))).x - (t.x + t.width))).toBe(10)
    await radio(page, 'Dark theme').click()
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
    await expect(trigger(page)).toHaveAccessibleName('Theme: Dark')
  })

  test('the pointer can rest in the gap on its way to the options', async ({ page }) => {
    await page.goto('/#/memories')
    await trigger(page).hover()
    const t = await box(trigger(page))
    await page.mouse.move(t.x + t.width + 5, t.y + t.height / 2)
    await page.waitForTimeout(300)
    await radio(page, 'Dark theme').click()
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  })

  test('Tab opens it and reaches each option; tabbing past them closes it', async ({ page }) => {
    await page.goto('/#/memories')
    await tabTo(page, trigger(page))
    for (const name of ['System theme', 'Light theme', 'Dark theme']) {
      await page.keyboard.press('Tab')
      await expect(radio(page, name)).toBeFocused()
    }
    await page.keyboard.press('Tab')
    await expect(radio(page, 'Dark theme')).toBeHidden()
  })

  test('Escape closes it from an option and returns focus to the trigger, which reopens it', async ({ page }) => {
    await page.goto('/#/memories')
    await tabTo(page, trigger(page))
    await page.keyboard.press('Tab')
    await expect(radio(page, 'System theme')).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(radio(page, 'System theme')).toBeHidden()
    await expect(trigger(page)).toBeFocused()
    await page.keyboard.press('Enter')
    await expect(radio(page, 'System theme')).toBeVisible()
  })

  test('with reduced motion it neither slides nor grows', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await page.goto('/#/memories')
    await trigger(page).hover()
    // A position check races the 140ms slide, so check the timing: at most style.css's global 0.01ms.
    const durations = await flyout(page).evaluate(el => getComputedStyle(el).transitionDuration.split(',').map(parseFloat))
    expect(Math.max(...durations)).toBeLessThanOrEqual(0.0001)
    await radio(page, 'Dark theme').hover()
    await expect(radio(page, 'Dark theme')).toHaveCSS('scale', 'none')
  })

  test('on a 600px tall window the trigger stays on screen', async ({ page }) => {
    await page.setViewportSize({ width: 1024, height: 600 })
    await page.goto('/#/memories')
    const t = await box(trigger(page))
    expect(t.y + t.height).toBeLessThanOrEqual(600)
  })

  test.describe('on touch', () => {
    test.use({ hasTouch: true })

    test('a tap opens it, a tap picks an option, a tap elsewhere closes it', async ({ page }) => {
      await page.goto('/#/memories')
      await trigger(page).tap()
      await radio(page, 'Dark theme').tap()
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
      await page.touchscreen.tap(700, 400)
      await expect(radio(page, 'Dark theme')).toBeHidden()
    })
  })
})
