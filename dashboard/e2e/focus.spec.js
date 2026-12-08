import { test, expect, createMemory } from './fixtures.js'

// Presses Tab until `locator` has focus; keyboard focus is what :focus-visible
// draws for, so the ring under test is the one a keyboard user sees.
async function tabTo(page, locator, max = 80) {
  for (let i = 0; i < max; i++) {
    await page.keyboard.press('Tab')
    if (await locator.evaluate(el => el === document.activeElement)) return
  }
  throw new Error(`Tab never reached ${locator} in ${max} presses`)
}

async function ring(locator) {
  return locator.evaluate(el => {
    const s = getComputedStyle(el)
    return { style: s.outlineStyle, width: s.outlineWidth, color: s.outlineColor, offset: s.outlineOffset }
  })
}

test.describe('focus ring (MYND-006)', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 })
    await page.emulateMedia({ colorScheme: 'light' })
  })

  test('sidebar nav items show a #7da0d4 ring drawn inside', async ({ page }) => {
    await page.goto('/#/memories')
    const nav = page.locator('aside > nav button').first()
    await tabTo(page, nav)
    await expect.poll(() => ring(nav)).toEqual({ style: 'solid', width: '2px', color: 'rgb(125, 160, 212)', offset: '-2px' })
  })

  test('buttons in a view show a 2px accent ring 2px out', async ({ page }) => {
    await page.goto('/#/memories')
    const btn = page.getByRole('button', { name: /^New/ })
    await tabTo(page, btn)
    await expect.poll(() => ring(btn)).toEqual({ style: 'solid', width: '2px', color: 'rgb(69, 95, 136)', offset: '2px' })
  })

  test('memory cards show the ring 1px out', async ({ page, api }) => {
    await createMemory(api, { title: 'Focus ring card' })
    await page.goto('/#/memories')
    const card = page.getByRole('button', { name: /Focus ring card/ }).first()
    await tabTo(page, card)
    await expect.poll(() => ring(card)).toMatchObject({ style: 'solid', width: '2px', offset: '1px' })
  })

  test('a mouse click draws no ring', async ({ page }) => {
    await page.goto('/#/memories')
    const nav = page.locator('aside > nav button').first()
    await nav.click()
    expect((await ring(nav)).style).toBe('none')
  })
})
