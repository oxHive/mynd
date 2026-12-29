import { test, expect, createMemory } from './fixtures.js'

// Dragging the canvas moves the graph, by mouse and by touch (MYND-029).
const canvas = page => page.locator('canvas')
const details = page => page.getByRole('region', { name: 'Memory details' })
const camera = page => page.evaluate(() => JSON.parse(localStorage.getItem('mynd.graph.camera')))
const pins = page => page.evaluate(() => JSON.parse(localStorage.getItem('mynd.graph.pinned')))
const cursor = page => canvas(page).evaluate(el => el.style.cursor)

// One memory at (200, 200), with world space == canvas pixels (as in graph-drag.spec.js).
async function seed(page, api) {
  const { id } = await createMemory(api, { title: 'Alpha', tags: ['project:e2e'] })
  await page.addInitScript(pinned => {
    localStorage.setItem('mynd.graph.camera', JSON.stringify({ x: 0, y: 0, k: 1 }))
    localStorage.setItem('mynd.graph.pinned', JSON.stringify(pinned))
  }, { [id]: { x: 200, y: 200 } })
  await page.goto('/#/memories')
  await expect(canvas(page)).toBeVisible()
  const { x, y } = await canvas(page).boundingBox()
  return { id, at: (dx, dy) => [x + dx, y + dy] }
}

async function drag(page, from, to, options) {
  await page.mouse.move(...from)
  await page.mouse.down(options)
  await page.mouse.move(...to, { steps: 5 })
  await page.mouse.up(options)
}

test('dragging empty canvas moves the graph and nothing else', async ({ page, api }) => {
  const { id, at } = await seed(page, api)
  await canvas(page).click({ position: { x: 200, y: 200 } })
  await expect(details(page)).toBeVisible()
  await page.mouse.move(...at(60, 300))
  expect(await cursor(page)).toBe('grab')
  await page.mouse.down()
  await page.mouse.move(...at(100, 320), { steps: 5 })
  expect(await cursor(page)).toBe('grabbing')
  await page.mouse.up()
  expect(await cursor(page)).toBe('grab')
  expect(await camera(page)).toEqual({ x: 40, y: 20, k: 1 })
  expect(await pins(page)).toEqual({ [id]: { x: 200, y: 200 } })
  await expect(details(page)).toBeVisible()

  // A hand that shakes a little still clicks.
  await drag(page, at(60, 300), at(62, 300))
  await expect(details(page)).toBeHidden()
})

test('dragging a memory leaves the graph where it is', async ({ page, api }) => {
  const { id, at } = await seed(page, api)
  await page.mouse.move(...at(200, 200))
  expect(await cursor(page)).toBe('pointer')
  await drag(page, at(200, 200), at(260, 240))
  expect((await pins(page))[id].x).toBeCloseTo(260, -1)
  expect(await camera(page)).toEqual({ x: 0, y: 0, k: 1 })
})

test('a middle-button drag moves the graph, also from a memory', async ({ page, api }) => {
  const { id, at } = await seed(page, api)
  await drag(page, at(200, 200), at(260, 240), { button: 'middle' })
  expect(await camera(page)).toEqual({ x: 60, y: 40, k: 1 })
  expect(await pins(page)).toEqual({ [id]: { x: 200, y: 200 } })
})

test('Space no longer changes what a click does', async ({ page, api }) => {
  await seed(page, api)
  await page.keyboard.press('Space')
  await canvas(page).click({ position: { x: 200, y: 200 } })
  await expect(details(page)).toBeVisible()
})

test('at another base font size the graph stays under the pointer', async ({ page, api }) => {
  await page.addInitScript(() => localStorage.setItem('mynd.baseFontPx', '20')) // a CSS zoom of 20 / 14
  const { at } = await seed(page, api)
  await drag(page, at(60, 300), at(160, 300))
  expect((await camera(page)).x).toBeCloseTo(100 * 14 / 20, 0)
})

test('leaving the graph during a drag keeps a usable camera', async ({ page, api }) => {
  const { at } = await seed(page, api)
  await page.mouse.move(...at(60, 300))
  await page.mouse.down()
  await page.mouse.move(...at(100, 300))
  await page.evaluate(() => { location.hash = '#/analytics' })
  await expect(canvas(page)).toBeHidden()
  await page.mouse.move(...at(110, 300))
  await page.mouse.up()
  expect(await camera(page)).toEqual({ x: expect.any(Number), y: expect.any(Number), k: 1 })
})

for (const [what, y] of [['empty canvas', 500], ['a memory', 200]]) {
  test(`a press on ${what} closes the Filter menu`, async ({ page, api }) => {
    const { at } = await seed(page, api)
    const menu = page.getByRole('group', { name: 'Filters' })
    await page.getByRole('button', { name: 'Filter', exact: true }).click()
    await expect(menu).toBeVisible()
    await page.mouse.click(...at(200, y))
    await expect(menu).toBeHidden()
  })
}

test.describe('by touch', () => {
  test.use({ hasTouch: true })

  // Each call to what this returns puts the fingers at these page pixels. None lifts them all.
  async function hand(page) {
    const cdp = await page.context().newCDPSession(page)
    let before = 0
    return async (...fingers) => {
      const type = !fingers.length ? 'touchEnd' : fingers.length > before ? 'touchStart' : 'touchMove'
      await cdp.send('Input.dispatchTouchEvent', { type, touchPoints: fingers.map(([x, y], id) => ({ x, y, id })) })
      before = fingers.length
    }
  }

  test('one finger moves the graph, also from a memory', async ({ page, api }) => {
    const { id, at } = await seed(page, api)
    const touch = await hand(page)
    await touch(at(200, 200))
    await touch(at(230, 210))
    await touch(at(260, 240))
    await touch()
    const moved = await camera(page)
    expect(moved.k).toBe(1)
    expect(moved.x).toBeGreaterThan(20)
    expect(moved.y).toBeGreaterThan(20)
    expect(await pins(page)).toEqual({ [id]: { x: 200, y: 200 } })
    await expect(details(page)).toBeHidden()
  })

  test('a finger resting beside the graph does not turn a drag into a zoom', async ({ page, api }) => {
    const { at } = await seed(page, api)
    const touch = await hand(page)
    const resting = at(-100, 300) // on the sidebar
    await touch(resting)
    await touch(resting, at(100, 300))
    await touch(resting, at(130, 300))
    await touch(resting, at(200, 300))
    await touch()
    const moved = await camera(page)
    expect(moved.k).toBe(1)
    expect(moved.x).toBeGreaterThan(20)
  })

  test('two fingers zoom', async ({ page, api }) => {
    const { at } = await seed(page, api)
    const touch = await hand(page)
    await touch(at(150, 300))
    await touch(at(150, 300), at(250, 300))
    await touch(at(125, 300), at(275, 300))
    await touch(at(100, 300), at(300, 300))
    await touch()
    expect((await camera(page)).k).toBeCloseTo(2, 1)
  })

  test('a tap opens a memory, and a tap beside it closes the details', async ({ page, api }) => {
    const { at } = await seed(page, api)
    await page.touchscreen.tap(...at(200, 200))
    await expect(details(page)).toBeVisible()
    await page.touchscreen.tap(...at(60, 300))
    await expect(details(page)).toBeHidden()
  })
})
