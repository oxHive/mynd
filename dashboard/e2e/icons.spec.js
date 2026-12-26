import { test, expect, createMemory, showAs } from './fixtures.js'

// Material Symbols draws an icon from its ligature name; an unknown name
// renders the name itself, several em wide instead of 1em.
async function expectIconsDrawn(page) {
  await page.evaluate(() => document.fonts.ready)
  const wide = await page.locator('.material-symbols-outlined:visible').evaluateAll(els => els
    .filter(el => el.getBoundingClientRect().width > parseFloat(getComputedStyle(el).fontSize) + 1)
    .map(el => el.textContent.trim()))
  expect(wide).toEqual([])
}

test('icons render as glyphs, not ligature names', async ({ page, api }) => {
  await createMemory(api, { title: 'icon check', tags: ['project:e2e'] })
  await page.goto('/#/memories')
  await showAs(page, 'List')
  await page.getByText('icon check').first().click()
  await expectIconsDrawn(page)
  await page.goto('/#/graph')
  await page.getByRole('button', { name: 'audit' }).click()
  await expectIconsDrawn(page)
})
