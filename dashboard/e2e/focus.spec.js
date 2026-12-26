import { test, expect, createMemory, createTree, showAs, API_BASE } from './fixtures.js'

// Memories once per left view.
const VIEWS = [['analytics'], ['memories', 'List'], ['memories', 'Tree'], ['memories', 'Graph'], ['feedback'], ['settings']]
const RING = ':where(button, a[href], summary, input[type="range"], [tabindex]:not([tabindex="-1"]))'

// Two linked memories, so hub rows and connection rows render.
async function seed(api) {
  const tags = ['project:mynd', 'topic:a11y']
  const a = await createMemory(api, { title: 'Tab walk alpha', tags })
  const b = await createMemory(api, { title: 'Tab walk beta', tags })
  const resp = await api.post(`${API_BASE}/api/v1/edges`, { data: { source_id: a.id, target_id: b.id, relationship: 'sibling' } })
  expect(resp.ok()).toBeTruthy()
  await createTree(api, 'tabwalk')
}

// Presses Tab until `locator` has focus; keyboard focus is what :focus-visible
// draws for, so the ring under test is the one a keyboard user sees.
async function tabTo(page, locator, max = 80) {
  for (let i = 0; i < max; i++) {
    await page.keyboard.press('Tab')
    if (await locator.evaluate(el => el === document.activeElement)) return
  }
  throw new Error(`Tab never reached ${locator} in ${max} presses`)
}

async function ring(locator) {
  return locator.evaluate(el => {
    const s = getComputedStyle(el)
    return { style: s.outlineStyle, width: s.outlineWidth, color: s.outlineColor, offset: s.outlineOffset }
  })
}

test.describe('focus ring (MYND-006)', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 })
    await page.emulateMedia({ colorScheme: 'light' })
  })

  test('sidebar nav items show a #7da0d4 ring drawn inside', async ({ page }) => {
    await page.goto('/#/memories')
    const nav = page.locator('aside > nav button').first()
    await tabTo(page, nav)
    await expect.poll(() => ring(nav)).toEqual({ style: 'solid', width: '2px', color: 'rgb(125, 160, 212)', offset: '-2px' })
  })

  test('buttons in a view show a 2px accent ring 2px out', async ({ page }) => {
    await page.goto('/#/memories')
    const btn = page.getByRole('button', { name: /^New/ })
    await tabTo(page, btn)
    await expect.poll(() => ring(btn)).toEqual({ style: 'solid', width: '2px', color: 'rgb(69, 95, 136)', offset: '2px' })
  })

  test('memory cards show the ring 1px out', async ({ page, api }) => {
    await createMemory(api, { title: 'Focus ring card' })
    await page.goto('/#/memories')
    await showAs(page, 'List')
    const card = page.getByRole('button', { name: /Focus ring card/ }).first()
    await tabTo(page, card)
    await expect.poll(() => ring(card)).toMatchObject({ style: 'solid', width: '2px', offset: '1px' })
  })

  test('a mouse click draws no ring', async ({ page }) => {
    await page.goto('/#/memories')
    const nav = page.locator('aside > nav button').first()
    await nav.click()
    expect((await ring(nav)).style).toBe('none')
  })

  test('every Tab stop in every view shows a ring and has a name', async ({ page, api }) => {
    await seed(api)
    for (const [view, left] of VIEWS) {
      await page.goto('/#/' + view)
      // A hash-only goto resolves before the hashchange handler swaps views; wait for it.
      await expect(page.locator('aside > nav [aria-current="page"]')).toContainText(new RegExp(view, 'i'))
      if (left) await showAs(page, left)
      if (left === 'Tree') await expect(page.getByRole('button', { name: 'Deep leaf' })).toBeVisible()
      if (left === 'List') await page.getByRole('button', { name: /Tab walk alpha/ }).first().click()
      // Same document across views, so clear the previous walk's marks. blur() would
      // leave Tab's starting point on the clicked card; focusing <body> moves it to the top.
      await page.evaluate(() => {
        document.querySelectorAll('[data-walked]').forEach(el => el.removeAttribute('data-walked'))
        document.body.tabIndex = -1
        document.body.focus()
        document.body.removeAttribute('tabindex')
      })
      let stops = 0
      for (let i = 0; i < 150; i++) {
        await page.keyboard.press('Tab')
        const s = await page.evaluate(ring => {
          const el = document.activeElement
          if (!el || el === document.body || el.dataset.walked) return null
          el.dataset.walked = '1'
          const cs = getComputedStyle(el)
          const desc = `${el.tagName.toLowerCase()}.${[...el.classList].slice(0, 2).join('.')} "${el.textContent.trim().slice(0, 30)}"`
          return { desc, ringEl: el.matches(ring), style: cs.outlineStyle, width: parseFloat(cs.outlineWidth), inSidebar: !!el.closest('aside') }
        }, RING)
        if (!s) break
        stops++
        const at = `${left ?? view}: ${s.desc}`
        if (stops === 1) expect(s.inSidebar, `${at} is the first stop, so the walk skipped the top of the page`).toBe(true)
        // Fields keep their own glow (theme.contrast.test.js), so only ring elements are checked here.
        if (s.ringEl) expect.soft(s.style !== 'none' && s.width >= 2, `${at} ring`).toBe(true)
        await expect.soft(page.locator(':focus'), `${at} name`).toHaveAccessibleName(/\S/)
      }
      expect(stops, `${left ?? view} Tab stops`).toBeGreaterThan(5)
    }
  })

  test('hub rows span the panel, 8px past each side', async ({ page, api }) => {
    await seed(api)
    await page.goto('/#/analytics')
    const row = page.locator('button.hubrow').first()
    const r = await row.boundingBox()
    const list = await row.locator('..').boundingBox()
    expect(Math.abs(r.width - (list.width + 16))).toBeLessThanOrEqual(1)
    expect(Math.abs(r.x - (list.x - 8))).toBeLessThanOrEqual(1)
  })
})
