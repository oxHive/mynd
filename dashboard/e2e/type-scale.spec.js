import { test, expect, createMemory } from './fixtures.js'

const VIEWS = ['analytics', 'memories', 'graph', 'feedback', 'settings']

test.describe('type scale (MYND-009)', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 })
  })

  test('body text is 14px', async ({ page }) => {
    await page.goto('/#/memories')
    expect(await page.evaluate(() => getComputedStyle(document.body).fontSize)).toBe('14px')
  })

  test('no view overflows horizontally at 1280px', async ({ page, api }) => {
    // Real content, so lists, cards and tag pills render at their new sizes.
    await createMemory(api, { title: 'Type scale check', tags: ['project:mynd', 'kind:decision'] })
    await page.goto('/#/memories')
    await expect(page.getByText('Type scale check').first()).toBeVisible()
    for (const view of VIEWS) {
      await page.goto('/#/' + view)
      const fits = await page.evaluate(() => {
        const shell = document.querySelector('.hm-shell')
        return shell.scrollWidth <= shell.clientWidth
      })
      expect(fits, `${view} fits 1280px`).toBe(true)
    }
  })
})
