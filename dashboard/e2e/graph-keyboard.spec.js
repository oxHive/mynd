import { test, expect, createMemory, API_BASE } from './fixtures.js'

// GraphCanvas.vue's localStorage keys (CAMERA_KEY / PINNED_KEY). Pinning every
// node and zeroing the camera makes world space == canvas px, as in graph-drag.spec.js.
const CAMERA_KEY = 'mynd.graph.camera'
const PINNED_KEY = 'mynd.graph.pinned'

// A at the canvas center, B right of it (linked to A), C below it (workspace),
// D 3000px off to the right, so moving to it has to pan.
async function seedGraph(page, api) {
  // The create response doesn't echo the title, so keep it alongside the id.
  const mk = async (title, opts) => ({ ...(await createMemory(api, { title, ...opts })), title })
  const a = await mk('Kbd alpha', { tags: ['project:kbd'], layer: 'personal' })
  const b = await mk('Kbd beta', { layer: 'personal' })
  const c = await mk('Kbd gamma', { layer: 'workspace' })
  const d = await mk('Kbd delta', { layer: 'personal' })
  const resp = await api.post(`${API_BASE}/api/v1/edges`, { data: { source_id: a.id, target_id: b.id, relationship: 'sibling' } })
  expect(resp.ok()).toBeTruthy()

  await page.goto('/#/graph')
  const canvas = page.locator('canvas')
  await expect(canvas).toBeVisible()
  const { cx, cy } = await canvas.evaluate(el => ({ cx: el.clientWidth / 2, cy: el.clientHeight / 2 }))
  await page.evaluate(({ cameraKey, pinnedKey, pins }) => {
    localStorage.setItem(cameraKey, JSON.stringify({ x: 0, y: 0, k: 1 }))
    localStorage.setItem(pinnedKey, JSON.stringify(pins))
  }, {
    cameraKey: CAMERA_KEY,
    pinnedKey: PINNED_KEY,
    pins: { [a.id]: { x: cx, y: cy }, [b.id]: { x: cx + 120, y: cy }, [c.id]: { x: cx, y: cy + 120 }, [d.id]: { x: cx + 3000, y: cy } },
  })
  await page.reload()
  await expect(canvas).toBeVisible()
  return { a, b, c, d, cx, cy }
}

// Presses Tab until `locator` has focus (as in focus.spec.js).
async function tabTo(page, locator, max = 80) {
  for (let i = 0; i < max; i++) {
    await page.keyboard.press('Tab')
    if (await locator.evaluate(el => el === document.activeElement)) return
  }
  throw new Error(`Tab never reached ${locator} in ${max} presses`)
}

// The canvas's own live region (the toast has another one).
const live = page => page.locator('canvas ~ [aria-live="polite"]').textContent()
const hint = page => page.locator('.kbhint')
const panel = page => page.getByRole('region', { name: 'Memory details' })
const panelTitle = page => panel(page).locator('#mem-title')

// Counts --accent pixels along row y, across the hex ring's left flat side
// (8px outside a node of radius ~11 centered at x).
async function ringPixels(page, x, y) {
  return page.evaluate(({ x, y }) => {
    const canvas = document.querySelector('canvas')
    const dpr = window.devicePixelRatio || 1
    const accent = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()
    const [ar, ag, ab] = [1, 3, 5].map(i => parseInt(accent.slice(i, i + 2), 16))
    const ctx = canvas.getContext('2d')
    let n = 0
    for (let px = x - 21; px <= x - 15; px += 0.5) {
      const [r, g, b, a] = ctx.getImageData(Math.round(px * dpr), Math.round(y * dpr), 1, 1).data
      if (a > 200 && Math.hypot(r - ar, g - ag, b - ab) <= 40) n++
    }
    return n
  }, { x, y })
}

test.describe('graph keyboard (MYND-007)', () => {
  test('the canvas is a named, described Tab stop', async ({ page, api }) => {
    await seedGraph(page, api)
    const canvas = page.locator('canvas')
    await expect(canvas).toHaveAttribute('role', 'application')
    await expect(canvas).toHaveAttribute('aria-roledescription', 'memory graph')
    await expect(canvas).toHaveAccessibleName('Memory graph')
    await expect(canvas).toHaveAccessibleDescription('Use the arrow keys to move between memories, Enter to open one, and Escape to close it.')
    await tabTo(page, canvas)
    expect(await canvas.evaluate(el => getComputedStyle(el).outlineOffset)).toBe('-3px')
  })

  test('tabbing in starts on the node nearest the center and announces it', async ({ page, api }) => {
    const { a, cx, cy } = await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await expect.poll(() => live(page)).toBe(`${a.title}. personal memory, 1 connection, cluster kbd.`)
    expect(await ringPixels(page, cx, cy)).toBeGreaterThan(0)
    await expect(hint(page)).toBeVisible()
    await expect(hint(page)).toHaveAttribute('aria-hidden', 'true')
    await expect(page.getByText('1 connection', { exact: true })).toBeVisible()             // mini-card
  })

  test('arrows move to the best node ahead', async ({ page, api }) => {
    const { b, c } = await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('ArrowRight')
    await expect.poll(() => live(page)).toContain(b.title)
    await page.keyboard.press('ArrowLeft')
    await page.keyboard.press('ArrowDown')
    await expect.poll(() => live(page)).toContain(c.title)
  })

  test('a node near the edge is panned to the center', async ({ page, api }) => {
    const { cx, cy } = await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('ArrowRight')   // B
    await page.keyboard.press('ArrowRight')   // D, 3000px off-screen
    // translateTo puts D (cx+3000, cy) at the center (cx, cy): camera x = -3000.
    await expect.poll(async () => (await page.evaluate(() => JSON.parse(localStorage.getItem('mynd.graph.camera')))).x).toBeCloseTo(-3000, 0)
  })

  test('enter and space open the cursor node', async ({ page, api }) => {
    const { a, b } = await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('Enter')
    await expect(panelTitle(page)).toHaveValue(a.title)
    await page.keyboard.press('ArrowRight')
    await page.keyboard.press(' ')
    await expect(panelTitle(page)).toHaveValue(b.title)
    await expect(page.locator('canvas')).toBeFocused()
    // That Space opened B without also toggling pan mode (which would swallow node clicks).
    const box = await page.locator('canvas').boundingBox()
    await page.mouse.move(box.x + 40, box.y + 40)
    expect(await page.locator('canvas').evaluate(el => el.style.cursor)).not.toBe('grab')
  })

  test('tabbing back in after a search jump starts on the selected node', async ({ page, api }) => {
    const { a, c } = await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await expect.poll(() => live(page)).toContain(a.title)     // cursor on A
    const search = page.getByRole('textbox', { name: 'Search memories' })
    await search.fill('gamma')
    await search.press('Enter')
    await expect(panelTitle(page)).toHaveValue(c.title)
    await tabTo(page, page.locator('canvas'))
    await expect.poll(() => live(page)).toContain(c.title)
    await page.keyboard.press('Enter')
    await expect(panelTitle(page)).toHaveValue(c.title)
  })

  test('a mouse click shows no ring until a key is pressed', async ({ page, api }) => {
    await seedGraph(page, api)
    const box = await page.locator('canvas').boundingBox()
    await page.mouse.click(box.x + 40, box.y + 40)   // empty canvas
    await expect(page.locator('canvas')).toBeFocused()
    expect(await page.locator('canvas').evaluate(el => getComputedStyle(el).outlineStyle)).toBe('none')
    await expect(hint(page)).toHaveCount(0)
    await page.keyboard.press('ArrowRight')
    await expect(hint(page)).toBeVisible()
  })

  test('space after a mouse click still toggles pan mode', async ({ page, api }) => {
    await seedGraph(page, api)
    const box = await page.locator('canvas').boundingBox()
    await page.mouse.click(box.x + 40, box.y + 40)
    await page.keyboard.press(' ')
    await page.mouse.move(box.x + 50, box.y + 50)
    expect(await page.locator('canvas').evaluate(el => el.style.cursor)).toBe('grab')
    await expect(panel(page)).toBeHidden()
    await expect(hint(page)).toHaveCount(0)
  })

  test('a click ends keyboard mode: Space pans, and Escape leaves pan mode before it closes the panel', async ({ page, api }) => {
    const { cy } = await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('Enter')                       // the panel shows A, and the narrowed canvas centers it
    await expect.poll(() => page.evaluate(() => JSON.parse(localStorage.getItem('mynd.graph.camera')).x)).not.toBe(0)
    await page.waitForTimeout(400)                           // the camera is stored before it arrives
    const box = await page.locator('canvas').boundingBox()
    await page.mouse.click(box.x + box.width / 2, box.y + cy) // click A
    await expect(panel(page)).toBeVisible()
    await expect(hint(page)).toHaveCount(0)
    await page.keyboard.press(' ')
    await page.mouse.move(box.x + 40, box.y + 40)
    expect(await page.locator('canvas').evaluate(el => el.style.cursor)).toBe('grab')
    await page.keyboard.press('Escape')                      // pan mode only
    await expect(panel(page)).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(panel(page)).toBeHidden()
  })

  test('opening a node near the right edge keeps it in view beside the panel', async ({ page, api }) => {
    const { cx } = await seedGraph(page, api)
    // Camera so A sits 220px from the right edge: inside the 70px margin now, under the panel once it opens.
    await page.evaluate(x => localStorage.setItem('mynd.graph.camera', JSON.stringify({ x, y: 0, k: 1 })), cx - 220)
    await page.reload()
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('Enter')
    await expect(panel(page)).toBeVisible()
    // translateTo centers A in the narrowed canvas: camera x = its width / 2 - cx.
    const { width } = await page.locator('canvas').boundingBox()
    expect(width).toBeLessThanOrEqual(cx + 1) // half and half
    await expect.poll(async () => (await page.evaluate(() => JSON.parse(localStorage.getItem('mynd.graph.camera')))).x).toBeCloseTo(width / 2 - cx, 0)
  })

  test('tabbing back in starts on the selection, not where the cursor was left', async ({ page, api }) => {
    const { a, b } = await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('Enter')                       // select A
    await page.keyboard.press('ArrowRight')                  // cursor on B
    await expect.poll(() => live(page)).toContain(b.title)
    await page.keyboard.press('Shift+Tab')
    await tabTo(page, page.locator('canvas'))
    await expect.poll(() => live(page)).toContain(a.title)
  })

  test('the cursor skips nodes the layer filter dims', async ({ page, api }) => {
    const { a, c } = await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await expect.poll(() => live(page)).toContain(a.title)     // cursor on A, which the filter is about to dim
    await page.getByRole('button', { name: 'Filter', exact: true }).click()
    await page.getByRole('button', { name: 'Workspace', exact: true }).click()
    await page.getByRole('button', { name: 'Done' }).click()
    await page.evaluate(() => { document.body.tabIndex = -1; document.body.focus(); document.body.removeAttribute('tabindex') })
    await tabTo(page, page.locator('canvas'))
    await expect.poll(() => live(page)).toContain(c.title)     // C is the only workspace node
    await page.keyboard.press('ArrowUp')
    await expect.poll(() => live(page)).toContain(c.title)     // A is above but dimmed
    await page.keyboard.press('Enter')
    await expect(panelTitle(page)).toHaveValue(c.title)
  })

  test('blur hides the ring and the hint', async ({ page, api }) => {
    const { cx, cy } = await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('Shift+Tab')
    await expect(hint(page)).toHaveCount(0)
    await expect.poll(() => ringPixels(page, cx, cy)).toBe(0)
  })

  test('escape on the canvas closes the panel and keeps focus', async ({ page, api }) => {
    await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('Enter')
    await page.keyboard.press('Escape')
    await expect(panel(page)).toBeHidden()
    await expect(page.locator('canvas')).toBeFocused()
  })

  test('closing with × returns focus to the canvas on that node', async ({ page, api }) => {
    const { a, b } = await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('Enter')               // the panel shows A
    await page.keyboard.press('ArrowRight')          // the cursor moves on to B; the panel still shows A
    await expect.poll(() => live(page)).toContain(b.title)
    const close = page.getByRole('button', { name: 'Close details' })
    await tabTo(page, close)
    await page.keyboard.press('Enter')
    await expect(close).toBeHidden()
    await expect(page.locator('canvas')).toBeFocused()
    await expect.poll(() => live(page)).toContain(a.title)
  })

  test('escape in the flag menu closes only the menu', async ({ page, api }) => {
    await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('Enter')
    const flag = page.getByRole('button', { name: 'Flag for review' })
    await tabTo(page, flag)
    await page.keyboard.press('Enter')
    await page.keyboard.press('Escape')
    await expect(flag).toBeFocused()
    await expect(panel(page)).toBeVisible()
    await page.keyboard.press('Escape')   // from the flag button, menu closed
    await expect(panel(page)).toBeHidden()
    await expect(page.locator('canvas')).toBeFocused()
  })

  test('escape in the search box keeps the panel', async ({ page, api }) => {
    await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('Enter')
    await page.getByRole('textbox', { name: 'Search memories' }).focus()
    await page.keyboard.press('Escape')
    await expect(panel(page)).toBeVisible()
  })

  test('escape in another view leaves the graph panel open', async ({ page, api }) => {
    await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('Enter')
    await page.locator('aside > nav button', { hasText: /analytics/i }).click()
    await page.keyboard.press('Escape')
    await page.locator('aside > nav button', { hasText: /memories/i }).click()
    await expect(panel(page)).toBeVisible()
  })

  test('following a connection keeps focus in the panel', async ({ page, api }) => {
    const { b } = await seedGraph(page, api)
    await tabTo(page, page.locator('canvas'))
    await page.keyboard.press('Enter')
    const row = panel(page).locator('.conn-row', { hasText: b.title })
    await tabTo(page, row)
    await page.keyboard.press('Enter')
    await expect(panelTitle(page)).toHaveValue(b.title)
    expect(await page.evaluate(() => document.activeElement !== document.body)).toBe(true)
  })
})
