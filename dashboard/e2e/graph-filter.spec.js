import { test, expect, createMemory, showAs, API_BASE } from './fixtures.js'

// The graph follows the filters and the open memory (MYND-026). Every memory is
// pinned and the camera starts at zero, as in graph-keyboard.spec.js.
const CAMERA_KEY = 'mynd.graph.camera'
const PINNED_KEY = 'mynd.graph.pinned'

const canvas = page => page.locator('canvas')
const title = page => page.locator('#mem-title')
const details = page => page.getByRole('region', { name: 'Memory details' })
const live = page => page.locator('canvas ~ [aria-live="polite"]')
const search = page => page.getByRole('textbox', { name: 'Search memories' })
const stored = (page, key) => page.evaluate(k => localStorage.getItem(k), key)
const size = page => canvas(page).evaluate(el => ({ w: el.clientWidth, h: el.clientHeight }))

// By name, or { index: 0 } for all projects.
async function chooseProject(page, name) {
  await page.getByRole('button', { name: 'Filter', exact: true }).click()
  await page.getByRole('group', { name: 'Filters' }).getByLabel('Project').selectOption(name)
  await page.getByRole('button', { name: 'Done' }).click()
}

// True when a memory is drawn there: the canvas shows a pointer over one.
async function memoryAt(page, x, y) {
  const box = await canvas(page).boundingBox()
  await page.mouse.move(box.x + x + 1, box.y + y)
  await page.mouse.move(box.x + x, box.y + y)
  return canvas(page).evaluate(el => el.style.cursor === 'pointer')
}
const click = (page, x, y) => canvas(page).click({ position: { x, y } })

// How strongly the memory at (x, y) is drawn: the color inside it, against the empty canvas.
const strength = (page, x, y) => canvas(page).evaluate((el, [x, y]) => {
  const dpr = window.devicePixelRatio || 1
  return el.getContext('2d').getImageData(Math.round(x * dpr), Math.round(y * dpr), 1, 1).data[3]
}, [x, y])

// Alpha one and two 400px apart, 3000px to the right, with Beta one halfway between them.
// Beta two at (300, 200), and Loose, without a project, at (300, 350). Alpha one is linked to Beta two.
async function seed(page, api, { camera = { x: 0, y: 0, k: 1 } } = {}) {
  const mk = (t, tags) => createMemory(api, { title: t, content: `text of ${t}`, tags })
  const a1 = await mk('Alpha one', ['project:alpha', 'topic:x'])
  const a2 = await mk('Alpha two', ['project:alpha'])
  const b1 = await mk('Beta one', ['project:beta', 'topic:x'])
  const b2 = await mk('Beta two', ['project:beta'])
  const loose = await mk('Loose', [])
  const resp = await api.post(`${API_BASE}/api/v1/edges`, { data: { source_id: a1.id, target_id: b2.id, relationship: 'sibling' } })
  expect(resp.ok()).toBeTruthy()
  await page.addInitScript(({ camera, pins }) => {
    if (localStorage.getItem('mynd.graph.pinned')) return
    if (camera) localStorage.setItem('mynd.graph.camera', JSON.stringify(camera))
    localStorage.setItem('mynd.graph.pinned', JSON.stringify(pins))
  }, {
    camera,
    pins: {
      [a1.id]: { x: 3000, y: 200 }, [a2.id]: { x: 3400, y: 200 }, [b1.id]: { x: 3200, y: 200 },
      [b2.id]: { x: 300, y: 200 }, [loose.id]: { x: 300, y: 350 },
    },
  })
  // The camera of the last frame, and when that was.
  await page.addInitScript(() => {
    const ctx = CanvasRenderingContext2D.prototype
    const { translate, scale } = ctx
    window.drawn = { at: 0 }
    ctx.translate = function (x, y) { Object.assign(window.drawn, { x, y, at: performance.now() }); return translate.call(this, x, y) }
    ctx.scale = function (k, l) { window.drawn.k = k; return scale.call(this, k, l) }
  })
  await page.goto('/#/memories')
  await expect(canvas(page)).toBeVisible()
  await expect(page.getByRole('status').filter({ hasText: '5 memories' })).toBeVisible()
  return { a1, a2, b1, b2, loose }
}

test('choosing a project hides the others and moves the camera to it', async ({ page, api }) => {
  await seed(page, api)
  await expect.poll(() => memoryAt(page, 300, 200)).toBe(true)
  await chooseProject(page, 'alpha')
  const { w, h } = await size(page)
  await expect.poll(() => memoryAt(page, w / 2 - 200, h / 2)).toBe(true)
  expect(await memoryAt(page, w / 2 + 200, h / 2)).toBe(true)
  // Beta one is halfway between them.
  expect(await memoryAt(page, w / 2, h / 2)).toBe(false)
  await click(page, w / 2, h / 2)
  await expect(details(page)).toBeHidden()
  await click(page, w / 2 - 200, h / 2)
  await expect(title(page)).toHaveValue('Alpha one')
})

test('clearing the project returns the camera to where it was', async ({ page, api }) => {
  await seed(page, api, { camera: { x: 40, y: 30, k: 1 } })
  const before = await stored(page, CAMERA_KEY)
  await chooseProject(page, 'alpha')
  const { w, h } = await size(page)
  await expect.poll(() => memoryAt(page, w / 2 - 200, h / 2)).toBe(true)
  await page.mouse.wheel(0, -200) // a view moved by hand inside a project is not remembered either
  await page.waitForTimeout(400)
  expect(await stored(page, CAMERA_KEY)).toBe(before)
  await chooseProject(page, 'beta') // switching keeps the first camera
  await expect.poll(() => memoryAt(page, w / 2 - 200, h / 2)).toBe(false)
  await chooseProject(page, { index: 0 })
  await expect.poll(() => memoryAt(page, 340, 230)).toBe(true)
  await page.waitForTimeout(400)
  expect(await stored(page, CAMERA_KEY)).toBe(before)
})

test('pinned positions are untouched by choosing a project', async ({ page, api }) => {
  await seed(page, api)
  const before = await stored(page, PINNED_KEY)
  await chooseProject(page, 'alpha')
  const { w, h } = await size(page)
  await expect.poll(() => memoryAt(page, w / 2 - 200, h / 2)).toBe(true)
  await chooseProject(page, { index: 0 })
  await expect.poll(() => memoryAt(page, 300, 200)).toBe(true)
  expect(await stored(page, PINNED_KEY)).toBe(before)
})

test('a memory opened from the list is in view when Graph shows', async ({ page, api }) => {
  await seed(page, api)
  await showAs(page, 'List')
  await page.locator('.memory-card', { hasText: 'Alpha one' }).click()
  await expect(title(page)).toHaveValue('Alpha one')
  await showAs(page, 'Graph')
  const { w, h } = await size(page)
  await expect.poll(() => memoryAt(page, w / 2, h / 2)).toBe(true)
  expect(await strength(page, w / 2, h / 2)).toBe(255) // the open memory is drawn at full strength
})

test('a project chosen in List has the camera when Graph shows', async ({ page, api }) => {
  await seed(page, api)
  await showAs(page, 'List')
  await chooseProject(page, 'alpha')
  await showAs(page, 'Graph')
  const { w, h } = await size(page)
  await expect.poll(() => memoryAt(page, w / 2 - 200, h / 2)).toBe(true)
  expect(await memoryAt(page, w / 2, h / 2)).toBe(false)
  // And cleared in List again.
  await showAs(page, 'List')
  await chooseProject(page, { index: 0 })
  await showAs(page, 'Graph')
  await expect.poll(() => memoryAt(page, 300, 200)).toBe(true)
})

test('the arrow keys skip hidden memories', async ({ page, api }) => {
  await seed(page, api)
  await chooseProject(page, 'alpha')
  const { w, h } = await size(page)
  await expect.poll(() => memoryAt(page, w / 2 - 200, h / 2)).toBe(true)
  await click(page, w / 2, h / 2 + 150)
  await page.keyboard.press('ArrowRight') // the first key places the cursor
  await page.keyboard.press('ArrowLeft')
  await expect(live(page)).toContainText('Alpha one')
  await page.keyboard.press('ArrowRight') // past Beta one
  await expect(live(page)).toContainText('Alpha two')
  await page.keyboard.press('ArrowLeft')
  await expect(live(page)).toContainText('Alpha one')
})

test('opening a memory that stays in view leaves the camera; one under the details is centered', async ({ page, api }) => {
  await seed(page, api, { camera: { x: 0, y: 0, k: 0.9 } })
  const before = await stored(page, CAMERA_KEY)
  await expect.poll(() => memoryAt(page, 270, 180)).toBe(true)
  await click(page, 270, 180)
  await expect(title(page)).toHaveValue('Beta two')
  await page.waitForTimeout(400)
  expect(await memoryAt(page, 270, 180)).toBe(true)
  expect(await stored(page, CAMERA_KEY)).toBe(before)
  await page.keyboard.press('Escape')
  await expect(details(page)).toBeHidden()

  // Now with the memory where the details will be.
  await page.evaluate(([key, c]) => localStorage.setItem(key, c), [CAMERA_KEY, JSON.stringify({ x: 500, y: 0, k: 0.9 })])
  await page.reload()
  await expect.poll(() => memoryAt(page, 770, 180)).toBe(true)
  await click(page, 770, 180)
  await expect(title(page)).toHaveValue('Beta two')
  const { w, h } = await size(page)
  expect(w).toBeLessThan(770)
  await expect.poll(() => memoryAt(page, w / 2, h / 2)).toBe(true)
  await expect.poll(async () => JSON.parse(await stored(page, CAMERA_KEY)).k).toBe(0.9) // labels were readable
})

test('opening a memory zooms in when labels would be unreadable', async ({ page, api }) => {
  await seed(page, api, { camera: { x: 100, y: 100, k: 0.4 } })
  await expect.poll(() => memoryAt(page, 220, 180)).toBe(true)
  await click(page, 220, 180)
  await expect(title(page)).toHaveValue('Beta two')
  await expect.poll(async () => JSON.parse(await stored(page, CAMERA_KEY)).k).toBe(1)
  const { w, h } = await size(page)
  await expect.poll(() => memoryAt(page, w / 2, h / 2)).toBe(true)
})

test('the open memory and what it connects to stay visible in another project', async ({ page, api }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' }) // no positions on the way
  await page.setViewportSize({ width: 1920, height: 1000 })
  await seed(page, api)
  await click(page, 300, 200) // Beta two, linked to Alpha one
  await expect(title(page)).toHaveValue('Beta two')
  await chooseProject(page, 'beta')
  // The view fits the two Betas, 2900px apart, with 80px around them.
  const spot = async (x, y = 200) => {
    const { w, h } = await size(page)
    const k = (w - 16) / (2900 + 160)
    return [w / 2 + (x - 1750) * k, h / 2 + (y - 200) * k]
  }
  const shows = async (...at) => memoryAt(page, ...await spot(...at))
  await expect.poll(() => shows(3000)).toBe(true) // Alpha one
  expect(await shows(300, 350)).toBe(false) // Loose
  // Not dimmed for being in another project.
  await page.mouse.move(0, 0)
  await expect.poll(async () => strength(page, ...await spot(3000))).toBeGreaterThan(150)
  // Closing the memory leaves only the project.
  await page.keyboard.press('Escape')
  await expect(details(page)).toBeHidden()
  await expect.poll(() => shows(3200)).toBe(true)
  expect(await shows(3000)).toBe(false)
})

test('the memory pointed at in the details is ringed, with its line at full strength', async ({ page, api }) => {
  const { a1 } = await seed(page, api)
  // Beta two at 100 and Alpha one at 400, both at y 200, so their line crosses (250, 200).
  await page.evaluate(([key, id]) => {
    const pins = JSON.parse(localStorage.getItem(key))
    for (const other of Object.keys(pins)) if (pins[other].x === 300) pins[other].x = 100
    pins[id].x = 400
    localStorage.setItem(key, JSON.stringify(pins))
  }, [PINNED_KEY, a1.id])
  await page.reload()
  await expect.poll(() => memoryAt(page, 100, 200)).toBe(true)
  await click(page, 100, 200)
  await expect(title(page)).toHaveValue('Beta two')
  await page.mouse.move(0, 0)
  const point = id => page.evaluate(id => {
    document.querySelector('#app').__vue_app__.config.globalProperties.$pinia._s.get('graph').pointedId = id
  }, id)
  const line = () => strength(page, 250, 200)
  const ring = () => strength(page, 400, 200 - 11.5 - 8) // the ring's top corner
  const before = await line()
  await point(a1.id)
  await expect.poll(line).toBe(255)
  expect(await ring()).toBe(255)
  await point(null)
  await expect.poll(line).toBe(before)
  expect(before).toBeLessThan(255)
})

test('a tag expression and a match in the text dim only the others', async ({ page, api }) => {
  await seed(page, api, { camera: { x: -2800, y: 0, k: 1 } }) // Alpha one at 200, Beta one at 400, Alpha two at 600
  await expect.poll(() => memoryAt(page, 200, 200)).toBe(true)
  await page.mouse.move(0, 0)
  const all = async () => [await strength(page, 200, 200), await strength(page, 400, 200), await strength(page, 600, 200)]
  await search(page).fill('tag:project:alpha & tag:topic:x')
  await expect.poll(async () => (await all()).map(s => s > 150)).toEqual([true, false, false])
  await search(page).fill('text of beta')
  await expect.poll(async () => (await all()).map(s => s > 150)).toEqual([false, true, false])
  await search(page).fill('tag:')
  await expect.poll(async () => (await all()).map(s => s > 150)).toEqual([false, false, false])
})

test('Enter in the search goes to the memory it opens', async ({ page, api }) => {
  await seed(page, api)
  await chooseProject(page, 'beta')
  await search(page).fill('one')
  await search(page).press('Enter')
  await expect(title(page)).toHaveValue('Beta one') // not Alpha one, which the graph hides
  const { w, h } = await size(page)
  await expect.poll(() => memoryAt(page, w / 2, h / 2)).toBe(true)
})

test('with reduced motion the camera moves at once', async ({ page, api }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await seed(page, api, { camera: { x: 100, y: 100, k: 0.4 } })
  await expect.poll(() => memoryAt(page, 220, 180)).toBe(true)
  // Every position the camera is stored or drawn at on the way would be a different one.
  await page.evaluate(() => {
    window.scales = new Set()
    const { scale } = CanvasRenderingContext2D.prototype
    CanvasRenderingContext2D.prototype.scale = function (x, y) { window.scales.add(x); return scale.call(this, x, y) }
  })
  await click(page, 220, 180)
  await expect.poll(() => page.evaluate(() => window.scales.has(1))).toBe(true)
  expect(await page.evaluate(() => [...window.scales].filter(k => k !== 0.4 && k !== 1))).toEqual([])
})

test('a chosen project whose last memory is deleted leaves the camera alone', async ({ page, api }) => {
  const { a1, a2 } = await seed(page, api)
  const errors = []
  page.on('pageerror', e => errors.push(String(e)))
  await chooseProject(page, 'alpha')
  const { w, h } = await size(page)
  await expect.poll(() => memoryAt(page, w / 2 - 200, h / 2)).toBe(true)
  for (const { id } of [a1, a2]) expect((await api.delete(`${API_BASE}/api/v1/memories/${id}`)).ok()).toBeTruthy()
  await expect(page.getByText('0 of 3')).toBeVisible()
  await expect.poll(() => memoryAt(page, w / 2 - 200, h / 2)).toBe(false)
  await showAs(page, 'List')
  await showAs(page, 'Graph')
  await chooseProject(page, { index: 0 })
  await expect.poll(() => memoryAt(page, 300, 200)).toBe(true)
  expect(errors).toEqual([])
})

// With the layout at rest nothing is drawn any more. Until then every step of it places the
// camera again, which hides a move that was missed.
const settled = page => expect.poll(() => page.evaluate(() => performance.now() - window.drawn.at), { timeout: 20000 }).toBeGreaterThan(600)
const drawn = page => page.evaluate(() => ({ ...window.drawn }))
const stores = (page, change, arg) => page.evaluate(([change, arg]) => {
  const pinia = document.querySelector('#app').__vue_app__.config.globalProperties.$pinia._s
  return new Function('memories', 'graph', 'arg', change)(pinia.get('memories'), pinia.get('graph'), arg)
}, [change, arg])

// The memory at (wx, wy) of the layout is in the canvas as it is now, clear of its edges.
async function expectInView(page, wx, wy) {
  await expect.poll(async () => {
    const [{ x, y, k }, { w, h }] = [await drawn(page), await size(page)]
    const [px, py] = [wx * k + x, wy * k + y]
    return px >= 69 && px <= w - 69 && py >= 69 && py <= h - 69 && memoryAt(page, px, py)
  }).toBe(true)
}

const pressSlowly = async (page, x, y) => {
  const box = await canvas(page).boundingBox()
  await page.mouse.move(box.x + x, box.y + y)
  await page.mouse.down()
  await page.waitForTimeout(400)
  await page.mouse.up()
}
const openBySearch = async (page, text) => {
  await search(page).fill(text)
  await search(page).press('Enter')
}

test.describe('in a graph at rest', () => {
  test.setTimeout(60000)
  // Beta two is at x 716: in the whole canvas, and under the details once they are open.
  const under = { camera: { x: 416, y: 0, k: 1 } }
  const ways = {
    'a fast click': page => click(page, 716, 200),
    'Enter in the search': page => openBySearch(page, 'Beta two'),
    'the list, and then Graph': async page => {
      await showAs(page, 'List')
      await page.locator('.memory-card', { hasText: 'Beta two' }).click()
      await showAs(page, 'Graph')
    },
  }
  for (const [how, open] of Object.entries(ways)) for (const details of ['half', 'narrow']) {
    test(`a memory opened by ${how} is in view beside ${details} details`, async ({ page, api }) => {
      await seed(page, api, under)
      if (details === 'narrow') {
        await click(page, 716, 200)
        await page.getByRole('button', { name: 'Make details narrower' }).click()
        await page.keyboard.press('Escape')
        await page.evaluate(([key, view]) => localStorage.setItem(key, JSON.stringify(view)), [CAMERA_KEY, under.camera])
        await page.reload()
        await expect(canvas(page)).toBeVisible()
      }
      await settled(page)
      expect((await size(page)).w).toBeGreaterThan(716)
      await open(page)
      await expect(title(page)).toHaveValue('Beta two')
      expect((await size(page)).w).toBeLessThan(716)
      await expectInView(page, 300, 200)
    })
  }

  test('opening a memory zooms in from an unreadable scale, centered in the narrowed canvas', async ({ page, api }) => {
    await seed(page, api, { camera: { x: 596, y: 100, k: 0.4 } })
    await settled(page)
    await click(page, 716, 180)
    await expect(title(page)).toHaveValue('Beta two')
    await expect.poll(async () => (await drawn(page)).k).toBe(1)
    const { w, h } = await size(page)
    expect(await drawn(page)).toMatchObject({ x: w / 2 - 300, y: h / 2 - 200 })
  })

  test('the open memory stays in view when the window or the details change size', async ({ page, api }) => {
    await page.setViewportSize({ width: 1600, height: 800 })
    await seed(page, api, { camera: { x: 260, y: 0, k: 1 } }) // Beta two at 560
    await settled(page)
    await click(page, 560, 200)
    await expect(title(page)).toHaveValue('Beta two')
    await page.waitForTimeout(400)
    expect((await drawn(page)).x).toBe(260) // it was in view
    await page.setViewportSize({ width: 1200, height: 800 })
    await expectInView(page, 300, 200)
    // Moved by hand, the view is the user's.
    await canvas(page).hover({ position: { x: 200, y: 400 } })
    await page.mouse.wheel(0, -900)
    await page.waitForTimeout(400)
    const by = await drawn(page)
    await page.setViewportSize({ width: 1100, height: 800 })
    await page.waitForTimeout(400)
    expect(await drawn(page)).toMatchObject({ x: by.x, y: by.y, k: by.k })
  })

  for (const wait of [0, 300, 1000]) {
    test(`clearing the project ${wait}ms after a slow press on a memory returns the camera`, async ({ page, api }) => {
      await seed(page, api, { camera: { x: 40, y: 30, k: 0.9 } })
      const before = await stored(page, CAMERA_KEY)
      await settled(page)
      await chooseProject(page, 'alpha')
      await settled(page)
      const { w, h } = await size(page)
      await pressSlowly(page, w / 2 + 200, h / 2) // Alpha two, where the details will be
      await expect(title(page)).toHaveValue('Alpha two')
      await page.waitForTimeout(wait)
      await stores(page, 'memories.projectFilter = null')
      await page.waitForTimeout(400)
      await settled(page)
      expect(await drawn(page)).toMatchObject({ x: 40, y: 30, k: 0.9 })
      expect(await stored(page, CAMERA_KEY)).toBe(before)
    })
  }

  test('a camera move cut short saves where it was going, and never the view of a project', async ({ page, api }) => {
    await seed(page, api, under)
    await settled(page)
    await click(page, 716, 200)
    await page.waitForTimeout(100)
    await stores(page, "memories.projectFilter = 'alpha'") // during the move
    const { w, h } = await size(page)
    const target = { x: w / 2 - 300, y: h / 2 - 200, k: 1 }
    await page.waitForTimeout(400)
    expect(JSON.parse(await stored(page, CAMERA_KEY))).toEqual(target)
    // A zoom by hand inside the project, and the project cleared before that gesture has ended.
    await canvas(page).hover({ position: { x: 200, y: 400 } })
    await page.mouse.wheel(0, -200)
    await page.waitForTimeout(50)
    await stores(page, 'memories.projectFilter = null')
    await page.waitForTimeout(600)
    expect(JSON.parse(await stored(page, CAMERA_KEY))).toEqual(target)
    expect(await drawn(page)).toMatchObject(target)
  })

  test('the card of a memory does not stay behind when the click on it moves the camera', async ({ page, api }) => {
    // Beside the details, but too near their edge, so the mouse stays over the canvas.
    await seed(page, api, { camera: { x: 180, y: 0, k: 1 } })
    await settled(page)
    const card = page.getByText('1 connection', { exact: true })
    await memoryAt(page, 480, 200)
    await expect(card).toBeVisible()
    await page.mouse.down()
    await page.mouse.up()
    await expect(title(page)).toHaveValue('Beta two')
    await expect.poll(async () => (await drawn(page)).x).not.toBe(180)
    await expect(card).toHaveCount(0)
  })
})

// How far the picture moved between two frames, at most: the canvas' corners, in pixels.
async function largestStep(page, change) {
  const { w, h } = await size(page)
  await page.evaluate(([w, h]) => {
    let last = { ...window.drawn }
    window.largest = 0
    const watch = () => {
      const now = { ...window.drawn }
      for (const [px, py] of [[0, 0], [w, 0], [0, h], [w, h]]) {
        const [wx, wy] = [(px - last.x) / last.k, (py - last.y) / last.k]
        window.largest = Math.max(window.largest, Math.hypot(wx * now.k + now.x - px, wy * now.k + now.y - py))
      }
      last = now
      requestAnimationFrame(watch)
    }
    watch()
  }, [w, h])
  await change()
  await settled(page)
  return page.evaluate(() => window.largest)
}

test.describe('a background refresh in a graph at rest that still fits the window', () => {
  test.setTimeout(60000)
  const more = (api, names, tags) => Promise.all(names.map(title => createMemory(api, { title, content: 'new', tags })))
  const changes = {
    'adds a memory': api => more(api, ['Alpha three'], ['project:alpha']),
    'adds several memories': api => more(api, ['Alpha three', 'Alpha four', 'Alpha five', 'Alpha six'], ['project:alpha']),
    'adds a memory without a project': api => more(api, ['Loose two'], []),
    'changes the project of a memory': async (api, { b1 }) => {
      const resp = await api.patch(`${API_BASE}/api/v1/memories/${b1.id}`, { data: { tags: ['project:alpha'] } })
      expect(resp.ok()).toBeTruthy()
    },
  }
  for (const project of ['alpha', 'all projects']) for (const [what, change] of Object.entries(changes)) {
    test(`${what}: no jump, with ${project} shown`, async ({ page, api }) => {
      const made = await seed(page, api, { camera: null })
      if (project === 'alpha') await chooseProject(page, 'alpha')
      await settled(page)
      const before = await drawn(page)
      const step = await largestStep(page, async () => {
        await change(api, made)
        await expect.poll(() => stores(page, `return memories.all.some(m =>
          m.content === 'new' || (m.title === 'Beta one' && m.tags.includes('project:alpha')))`)).toBe(true)
        await page.waitForTimeout(300)
      })
      expect(step).toBeLessThan(40)
      const after = await drawn(page)
      expect(after.k / before.k).toBeGreaterThan(0.7)
      // Alpha one is where it was.
      expect(await memoryAt(page, 3000 * after.k + after.x, 200 * after.k + after.y)).toBe(true)
      expect(await stored(page, CAMERA_KEY)).toBe(null)
    })
  }
})

test('a resize keeps the keyboard cursor in view, but leaves a view moved by hand alone', async ({ page, api }) => {
  await page.setViewportSize({ width: 1600, height: 800 })
  await seed(page, api, { camera: { x: 260, y: 0, k: 1 } }) // Beta two at 560
  await settled(page)
  await canvas(page).click({ position: { x: 300, y: 500 } })
  await page.keyboard.press('ArrowRight') // places the cursor
  await expect(live(page)).toContainText(/Loose|Beta two/)
  await page.keyboard.press('ArrowUp')
  await expect(live(page)).toContainText('Beta two')
  await page.setViewportSize({ width: 850, height: 800 })
  await expectInView(page, 300, 200)
  await page.setViewportSize({ width: 1600, height: 800 })
  await page.keyboard.press('Enter')
  await expect(title(page)).toHaveValue('Beta two')
  await page.waitForTimeout(400)
  await canvas(page).hover({ position: { x: 20, y: 700 } })
  await page.mouse.wheel(0, -900)
  await page.waitForTimeout(400)
  const by = await drawn(page)
  const { w } = await size(page)
  expect(300 * by.k + by.x > w || 200 * by.k + by.y < 0).toBe(true) // out of view
  await page.setViewportSize({ width: 1300, height: 800 })
  await page.waitForTimeout(500)
  expect(await drawn(page)).toMatchObject({ x: by.x, y: by.y, k: by.k })
})

test.describe('a memory changes its project', () => {
  test.setTimeout(60000)
  const pageErrors = page => {
    const errors = []
    page.on('pageerror', e => errors.push(e.message))
    return errors
  }
  const retag = async (api, { id }, tags) =>
    expect((await api.patch(`${API_BASE}/api/v1/memories/${id}`, { data: { tags } })).ok()).toBeTruthy()

  // Alpha has six memories, beta three and solo one. None is without a project.
  const cases = [
    ['to a new one', 500, (api, { alpha }) => retag(api, alpha, ['project:fresh']), 4],
    ['to a new one, with the boxes already in place', 3000, (api, { alpha }) => retag(api, alpha, ['project:fresh']), 4],
    ['to none', 500, (api, { alpha }) => retag(api, alpha, []), 3],
    ['and leaves the old one empty', 500, (api, { solo }) => retag(api, solo, ['project:fresh']), 3],
    ['by being deleted, the only one of its project', 500, async (api, { solo }) =>
      expect((await api.delete(`${API_BASE}/api/v1/memories/${solo.id}`)).ok()).toBeTruthy(), 2],
  ]
  for (const [what, after, change, count] of cases) {
    test(`while the layout settles: ${what}`, async ({ page, api }) => {
      const errors = pageErrors(page)
      const made = {}
      for (const [project, n] of [['alpha', 6], ['beta', 3], ['solo', 1]]) {
        for (let i = 0; i < n; i++) made[project] = await createMemory(api, { title: `${project} ${i}`, tags: [`project:${project}`] })
      }
      // The project boxes of the last frame: only they have round corners.
      await page.addInitScript(() => {
        const ctx = CanvasRenderingContext2D.prototype
        const { translate, arcTo } = ctx
        window.drawn = { at: 0, corners: [] }
        ctx.translate = function (x, y) { window.drawn = { at: performance.now(), corners: [] }; return translate.call(this, x, y) }
        ctx.arcTo = function (...to) { window.drawn.corners.push(to); return arcTo.apply(this, to) }
      })
      await page.goto('/#/memories')
      await expect(page.getByRole('status').filter({ hasText: '10 memories' })).toBeVisible()
      await page.waitForTimeout(after)
      expect(await page.evaluate(() => performance.now() - window.drawn.at)).toBeLessThan(300) // still settling
      await change(api, made)
      const boxes = async () => {
        const { corners } = await drawn(page)
        return Array.from({ length: corners.length / 4 }, (_, i) => {
          const [[x1, y0], [, y1, x0]] = corners.slice(i * 4)
          return { x0, y0, x1, y1 }
        })
      }
      await expect.poll(async () => (await boxes()).length).toBe(count)
      await settled(page)
      expect(errors).toEqual([])
      const all = await boxes()
      expect(all).toHaveLength(count)
      expect(all.flatMap((a, i) => all.slice(i + 1).filter(b => a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1))).toEqual([])
    })
  }

  for (const [what, tags] of [['to a new one', ['project:fresh']], ['to none', []]]) {
    test(`at rest, ${what}: it keeps its place, and a drag of another one works`, async ({ page, api }) => {
      const errors = pageErrors(page)
      const { b2, loose } = await seed(page, api)
      if (!tags.length) await retag(api, loose, ['project:beta']) // then no memory is without a project
      await page.reload()
      await settled(page)
      await retag(api, b2, tags)
      await expect.poll(() => stores(page, 'return memories.all.find(m => m.id === arg).tags', b2.id)).toEqual(tags)
      expect(await memoryAt(page, 300, 350)).toBe(true)
      await page.mouse.down()
      const box = await canvas(page).boundingBox()
      await page.mouse.move(box.x + 500, box.y + 450, { steps: 10 })
      await page.mouse.up()
      await settled(page)
      expect(errors).toEqual([])
      expect(await memoryAt(page, 300, 200)).toBe(true)
      expect(await memoryAt(page, 500, 450)).toBe(true)
    })
  }
})

test('Enter in the search right after a load, then clearing the project, returns the camera', async ({ page, api }) => {
  await seed(page, api, { camera: { x: 40, y: 30, k: 0.9 } })
  const before = await stored(page, CAMERA_KEY)
  await chooseProject(page, 'alpha')
  await openBySearch(page, 'Alpha two')
  await expect(title(page)).toHaveValue('Alpha two')
  await search(page).fill('')
  await stores(page, 'memories.projectFilter = null')
  await settled(page)
  expect(await drawn(page)).toMatchObject({ x: 40, y: 30, k: 0.9 })
  expect(await stored(page, CAMERA_KEY)).toBe(before)
})

test('a background refresh keeps the label of a connection the mouse is on', async ({ page, api }) => {
  await seed(page, api, { camera: { x: 0, y: 0, k: 0.3 } }) // Alpha one at (900, 60), Beta two at (90, 60)
  await stores(page, "graph.edges = graph.edges.map(e => ({ ...e, status: 'pending' }))")
  await stores(page, "memories.select(memories.all.find(m => m.title === 'Alpha one')); memories.projectFilter = 'alpha'")
  await settled(page)
  const label = page.locator('.hm-tooltip')
  const box = await canvas(page).boundingBox()
  const at = async wx => { const { x, y, k } = await drawn(page); return [box.x + wx * k + x, box.y + 200 * k + y] }
  await page.mouse.move(...await at(2950))
  await page.mouse.move(...await at(2951))
  await expect(label).toHaveText('sibling')
  await stores(page, 'memories.all = [...memories.all]')
  await page.waitForTimeout(200)
  await expect(label).toHaveText('sibling')
  await stores(page, 'memories.select(null)') // now Beta two is hidden, and the connection with it
  await expect(label).toHaveCount(0)
})

test('the graph zooms when the browser stores nothing', async ({ page, api }) => {
  await seed(page, api)
  // Until the layout rests, it redraws by itself.
  await expect.poll(() => page.evaluate(() => performance.now() - window.drawn.at), { timeout: 15000 }).toBeGreaterThan(1000)
  await canvas(page).hover({ position: { x: 500, y: 500 } })
  await page.evaluate(() => { Storage.prototype.setItem = () => { throw new DOMException('full', 'QuotaExceededError') } })
  await page.mouse.wheel(0, -400)
  await expect.poll(() => page.evaluate(() => window.drawn.k)).toBeGreaterThan(1.2)
})
