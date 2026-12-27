import { test, expect, ratio } from './fixtures.js'

test('active memory filter chips are solid fills with readable text in light and dark (#190)', async ({ page }) => {
  await page.goto('/#/memories')
  await page.getByRole('button', { name: 'Filter', exact: true }).click()
  for (const label of ['All', 'Personal', 'Workspace']) {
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

// Forced colors paint every chip alike; system colors keep the active one apart.
test('in forced-colors mode the active chip stands apart, in light and dark (#190)', async ({ page }) => {
  await page.emulateMedia({ forcedColors: 'active' })
  await page.goto('/#/memories')
  await page.getByRole('button', { name: 'Filter', exact: true }).click()
  const fill = label => page.getByRole('button', { name: label, exact: true }).evaluate(async el => {
    await Promise.allSettled(el.getAnimations().map(a => a.finished))
    return getComputedStyle(el).backgroundColor
  })
  for (const [on, off] of [['All', 'Personal'], ['Personal', 'All']]) {
    await page.getByRole('button', { name: on, exact: true }).click()
    await page.mouse.move(0, 0)
    for (const theme of ['light', 'dark']) {
      await page.evaluate(t => { document.documentElement.dataset.theme = t }, theme)
      expect(await fill(on), `${on} active, ${theme}`).not.toBe(await fill(off))
    }
  }
})
