import { test, expect, createMemory } from './fixtures.js'

// WCAG 2.x contrast ratio of two computed `rgb(r, g, b)` colors.
function ratio(a, b) {
  const lum = s => s.match(/\d+/g).slice(0, 3).map(n => n / 255)
    .map(c => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
    .reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i], 0)
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}

test.describe('selected memory card (#154)', () => {
  // Org needs a configured org store, so it is covered by the unit tests only.
  for (const layer of ['personal', 'workspace']) {
    test(`a selected ${layer} card's date is at least 4.5:1 in light and dark`, async ({ page, api }) => {
      await createMemory(api, { title: `Contrast ${layer}`, layer })
      await page.goto('/#/memories')
      const card = page.getByRole('button', { name: new RegExp(`Contrast ${layer}`) }).first()
      await card.click()
      await page.mouse.move(0, 0) // off the card: hover has its own surface
      for (const theme of ['light', 'dark']) {
        await page.evaluate(t => { document.documentElement.dataset.theme = t }, theme)
        // Read once the card's 0.1s transitions end: a sample mid-fade from the
        // hover surface (4.78:1) could pass for a failing selected surface.
        const [fg, bg, shadow, edge] = await card.evaluate(async el => {
          await Promise.allSettled(el.getAnimations().map(a => a.finished))
          const s = getComputedStyle(el)
          return [getComputedStyle(el.querySelector('.memory-card__date')).color,
            s.backgroundColor, s.boxShadow, `${s.borderLeftWidth} ${s.borderLeftColor}`]
        })
        expect(ratio(fg, bg), `${layer}, ${theme}`).toBeGreaterThanOrEqual(4.5)
        // 'none' here would mean --shadow-sm is undefined.
        expect(shadow).not.toBe('none')
        // The layer edge: 3px and colored (transparent on a card that isn't selected).
        expect(edge).toMatch(/^3px rgb\(/)
      }
    })
  }

  // Forced colors paint every border one color, the transparent edge included.
  test('in forced-colors mode a selected card keeps a distinct edge', async ({ page, api }) => {
    await createMemory(api, { title: 'Forced selected', layer: 'personal' })
    await createMemory(api, { title: 'Forced other', layer: 'personal' })
    await page.emulateMedia({ forcedColors: 'active' })
    await page.goto('/#/memories')
    await page.getByRole('button', { name: /Forced selected/ }).first().click()
    await page.mouse.move(0, 0)
    const edge = name => page.getByRole('button', { name }).first().evaluate(async el => {
      await Promise.allSettled(el.getAnimations().map(a => a.finished))
      return getComputedStyle(el).borderLeftColor
    })
    expect(await edge(/Forced selected/)).not.toBe(await edge(/Forced other/))
  })
})
