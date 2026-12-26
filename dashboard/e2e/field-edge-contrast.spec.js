import { test, expect, createMemory, ratio, showAs } from './fixtures.js'

// A field's edge (width, style), its color, and the first opaque background behind it.
// Waits for transitions, since fields fade border-color for 0.15s after a theme flip; not for
// infinite ones (the .hm-skeleton shimmer), whose finished never settles.
const edgeOnSurface = loc => loc.evaluate(async el => {
  await Promise.allSettled(document.getAnimations()
    .filter(a => a.effect?.getComputedTiming().endTime !== Infinity).map(a => a.finished))
  let p = el.parentElement
  while (p && !getComputedStyle(p).backgroundColor.startsWith('rgb(')) p = p.parentElement
  const s = getComputedStyle(el)
  return { edge: `${s.borderTopWidth} ${s.borderTopStyle}`, color: s.borderTopColor, surface: getComputedStyle(p ?? document.body).backgroundColor }
})
const setTheme = (page, t) => page.evaluate(t => { document.documentElement.dataset.theme = t }, t)

test.describe('text field edges (#211)', () => {
  test('the tag "add value" field edge is at least 3:1 on its row, and focus draws the ring', async ({ page }) => {
    await page.goto('/#/settings')
    await page.getByRole('button', { name: 'Tags', exact: true }).click()
    await page.getByLabel('New namespace name').fill('edge-test')
    await page.getByRole('button', { name: 'Add namespace' }).click()
    const input = page.getByLabel('Add value')
    const wrapper = input.locator('..')
    for (const theme of ['light', 'dark']) {
      await setTheme(page, theme)
      const { edge, color, surface } = await edgeOnSurface(wrapper)
      expect(edge, theme).toBe('1px dashed')
      expect(ratio(color, surface), theme).toBeGreaterThanOrEqual(3)
    }
    await input.focus()
    // A solid 1px ring, then the 4px glow (after Tailwind's empty shadows); a bare /rgb/ also matches the glow's color(srgb …).
    await expect(wrapper).toHaveCSS('box-shadow', /rgb\(\d+, \d+, \d+\) 0px 0px 0px 1px, color\(srgb [^)]+\) 0px 0px 0px 4px$/)
  })

  test('the memory search edge is at least 3:1 on the toolbar', async ({ page }) => {
    await page.goto('/#/graph')
    const input = page.getByRole('textbox', { name: 'Search memories' })
    for (const theme of ['light', 'dark']) {
      await setTheme(page, theme)
      const { edge, color, surface } = await edgeOnSurface(input)
      expect(edge, theme).toBe('1px solid')
      expect(ratio(color, surface), theme).toBeGreaterThanOrEqual(3)
    }
  })

  test('the tag rename field edge is at least 3:1 on the detail panel', async ({ page, api }) => {
    await createMemory(api, { title: 'Edge rename', tags: ['edge-test'] })
    await page.goto('/#/memories')
    await showAs(page, 'List')
    await page.getByRole('button', { name: /Edge rename/ }).first().click()
    await page.getByRole('button', { name: 'Edit tag edge-test' }).click()
    const input = page.getByRole('textbox', { name: 'Edit tag edge-test' })
    const wrapper = input.locator('..')
    for (const theme of ['light', 'dark']) {
      await setTheme(page, theme)
      const { edge, color, surface } = await edgeOnSurface(wrapper)
      expect(edge, theme).toBe('1px solid')
      expect(ratio(color, surface), theme).toBeGreaterThanOrEqual(3)
    }
    // One outline, as the design's .tag-input: the focused input draws no ring of its own.
    await expect(input).toBeFocused()
    await expect(input).toHaveCSS('box-shadow', 'none')
  })
})
