import { test, expect } from './fixtures.js'

test.describe('Settings > Appearance base font size', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/#/settings')
  })

  test('the info tooltip opens on hover and keyboard focus and closes on Escape', async ({ page }) => {
    const info = page.getByRole('button', { name: 'About Base font size' })
    const tip = page.getByText('The size of body text')
    await expect(tip).toBeHidden()
    await info.hover()
    await expect(tip).toBeVisible()
    await page.mouse.move(0, 0)
    await expect(tip).toBeHidden()
    await info.focus()
    await expect(tip).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(tip).toBeHidden()
  })

  test('the tooltip stays open while the pointer moves onto it', async ({ page }) => {
    const tip = page.getByText('The size of body text')
    await page.getByRole('button', { name: 'About Base font size' }).hover()
    await expect(tip).toBeVisible()
    const box = await tip.boundingBox()
    // Small steps, so the pointer crosses the gap between button and bubble.
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 20 })
    await expect(tip).toBeVisible()
  })

  test('a keyboard-focused stepper button draws its focus ring inside', async ({ page }) => {
    // The stepper clips overflow, so an outside ring would be cut off.
    await page.getByLabel('Base font size in pixels, 12 to 20').click()
    await page.keyboard.press('Shift+Tab')
    const focused = await page.evaluate(() => {
      const el = document.activeElement
      return { label: el.getAttribute('aria-label'), offset: getComputedStyle(el).outlineOffset }
    })
    expect(focused).toEqual({ label: 'Smaller, 1 px', offset: '-2px' })
  })

  test('a preset zooms the page by px / 14', async ({ page }) => {
    const large = page.getByRole('button', { name: 'Large 16' })
    await large.click()
    await expect(large).toHaveAttribute('aria-pressed', 'true')
    const zoom = await page.evaluate(() => parseFloat(document.documentElement.style.zoom))
    expect(zoom).toBeCloseTo(16 / 14)
  })
})
