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

  test('a preset zooms the page by px / 14', async ({ page }) => {
    const large = page.getByRole('button', { name: 'Large 16' })
    await large.click()
    await expect(large).toHaveAttribute('aria-pressed', 'true')
    const zoom = await page.evaluate(() => parseFloat(document.documentElement.style.zoom))
    expect(zoom).toBeCloseTo(16 / 14)
  })
})
