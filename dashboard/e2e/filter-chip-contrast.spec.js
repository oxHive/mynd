import { test, expect, ratio } from './fixtures.js'

test('active memory filter chips are solid fills with readable text in light and dark (#190)', async ({ page }) => {
  await page.goto('/#/memories')
  for (const label of ['all', 'personal', 'workspace']) {
    const chip = page.getByRole('button', { name: label, exact: true })
    await chip.click()
    await expect(chip).toHaveAttribute('aria-pressed', 'true')
    await page.mouse.move(0, 0)
    for (const theme of ['light', 'dark']) {
      await page.evaluate(t => { document.documentElement.dataset.theme = t }, theme)
      const [fg, bg, border] = await chip.evaluate(async el => {
        await Promise.allSettled(el.getAnimations().map(a => a.finished))
        const s = getComputedStyle(el)
        return [s.color, s.backgroundColor, s.borderTopColor]
      })
      expect(bg, `${label}, ${theme}: solid, so fill and border are one color`).toBe(border)
      expect(ratio(fg, bg), `${label}, ${theme}`).toBeGreaterThanOrEqual(4.5)
    }
  }
})
