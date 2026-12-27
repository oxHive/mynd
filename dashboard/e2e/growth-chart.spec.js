import { test, expect, createMemory } from './fixtures.js'

// Presses Tab until `locator` has focus (as in focus.spec.js).
async function tabTo(page, locator, max = 80) {
  for (let i = 0; i < max; i++) {
    await page.keyboard.press('Tab')
    if (await locator.evaluate(el => el === document.activeElement)) return
  }
  throw new Error(`Tab never reached ${locator} in ${max} presses`)
}

test('the growth chart reads by keyboard, with a visible ring and the tooltip on the plot', async ({ page, api }) => {
  await createMemory(api, { title: 'Growth alpha' })
  await createMemory(api, { title: 'Growth beta' })
  await page.setViewportSize({ width: 1280, height: 900 })
  await page.goto('/#/analytics')
  const plot = page.locator('.growth-plot')
  await expect(plot).toHaveAccessibleName(/^2 memories stored\. 2 added in the last 90 days\./)
  await tabTo(page, plot)

  // Inside the plot: .growth-wrap clips anything drawn outside it.
  await expect(plot).toHaveCSS('outline-style', 'solid')
  await expect(plot).toHaveCSS('outline-width', '2px')
  await expect(plot).toHaveCSS('outline-offset', '-2px')

  const live = plot.locator('[aria-live="polite"]')
  await expect(live).toContainText('2 added, 2 total.')
  const [p, t] = [await plot.boundingBox(), await page.locator('.growth-tip').boundingBox()]
  expect(Math.abs(t.y - p.y - 4)).toBeLessThanOrEqual(1)

  await page.keyboard.press('ArrowLeft')
  await expect(live).toHaveText(/0 added, 0 total\.$/)
})
