import { test, expect, createMemory, createTree, showAs } from './fixtures.js'

// Memories once per left view.
const VIEWS = [['analytics'], ['memories', 'Graph'], ['memories', 'List'], ['memories', 'Tree'], ['feedback'], ['settings']]

test.describe('type scale (MYND-009)', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 })
  })

  test('body text is 14px', async ({ page }) => {
    await page.goto('/#/memories')
    expect(await page.evaluate(() => getComputedStyle(document.body).fontSize)).toBe('14px')
  })

  test("text ignores the browser's root font size", async ({ page }) => {
    await page.goto('/#/memories')
    // A browser set to a larger default font raises the root size; px steps don't follow it.
    await page.evaluate(() => { document.documentElement.style.fontSize = '20px' })
    expect(await page.evaluate(() => getComputedStyle(document.body).fontSize)).toBe('14px')
  })

  test('no view content runs past the window at 1024px', async ({ page, api }) => {
    await page.setViewportSize({ width: 1024, height: 800 })
    // Real content, so lists, cards and tag pills render at their new sizes.
    await createMemory(api, { title: 'Type scale check', tags: ['project:mynd', 'kind:decision'] })
    await createTree(api, 'typescale', 'A long title that has to wrap somewhere, deep in the tree beside the open details')
    await page.goto('/#/memories')
    await showAs(page, 'List')
    // Open it, so the detail pane renders too.
    await page.getByRole('button', { name: /Type scale check/ }).first().click()
    for (const [view, left] of VIEWS) {
      await page.goto('/#/' + view)
      // A hash-only goto resolves before the hashchange handler swaps views; wait for it.
      await expect(page.locator('aside > nav [aria-current="page"]')).toContainText(new RegExp(view, 'i'))
      if (left) await showAs(page, left)
      if (left === 'Tree') await expect(page.getByRole('button', { name: /^A long title/ })).toBeVisible()
      // `main` clips overflow, so measure each element against the window instead.
      const past = await page.evaluate(() =>
        [...document.querySelectorAll('main *')]
          .map(el => ({ el, r: el.getBoundingClientRect() }))
          .filter(({ el, r }) => r.width > 0 && r.right > window.innerWidth + 1 && !el.closest('canvas'))
          .map(({ el, r }) => `${el.tagName.toLowerCase()}.${[...el.classList].slice(0, 3).join('.')} right=${Math.round(r.right)}`))
      expect(past, `${view} ${left ?? ''} at 1024px`).toEqual([])
    }
  })
})
