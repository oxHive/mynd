import { test as base, expect } from '@playwright/test'

// No test may log an error (a blocked request or style is one) or contact another address.
const test = base.extend({
  page: async ({ page, baseURL }, use) => {
    const problems = []
    page.on('console', m => m.type() === 'error' && problems.push(m.text()))
    page.on('pageerror', e => problems.push(String(e)))
    page.on('request', r => {
      const ownFile = r.url().startsWith(baseURL) && !['fetch', 'xhr', 'eventsource', 'websocket'].includes(r.resourceType())
      if (!ownFile && !/^(data|blob):/.test(r.url())) problems.push(`request to ${r.url()}`)
    })
    await use(page)
    expect(problems).toEqual([])
  },
})

const signIn = page => page.getByRole('heading', { name: 'Sign in to Mynd' })
const nav = (page, name) => page.getByRole('navigation').first().getByRole('button', { name })
const showAs = (page, view) => page.getByRole('group', { name: 'Show memories as' }).getByRole('button', { name: view }).click()
const demoBar = page => page.getByRole('region', { name: 'About this demo' })

// As in e2e/icons.spec.js: an unknown icon name is drawn as its text, wider than one em.
async function expectIconsDrawn(page) {
  await page.evaluate(() => document.fonts.ready)
  const wide = await page.locator('.material-symbols-outlined:visible').evaluateAll(els => els
    .filter(el => el.getBoundingClientRect().width > parseFloat(getComputedStyle(el).fontSize) + 1)
    .map(el => el.textContent.trim()))
  expect(wide).toEqual([])
}

test('sign-in to demo, every view has content', async ({ page }) => {
  await page.goto('/')
  await expect(signIn(page)).toBeFocused()
  await expectIconsDrawn(page)
  await page.getByRole('button', { name: 'Try the demo' }).click()
  await expect(page).toHaveURL(/\/demo\/#\/graph$/)
  await expect(demoBar(page)).toBeVisible()
  await expect(page.getByLabel('Memory graph')).toBeVisible()
  await expectIconsDrawn(page)

  await showAs(page, 'List')
  await expect(page.getByText('teapot root').first()).toBeVisible()
  await expectIconsDrawn(page)
  await nav(page, 'Analytics').click()
  await expect(page.getByText('teapot').filter({ visible: true }).first()).toBeVisible()
  await expectIconsDrawn(page)
  await nav(page, 'Feedback').click()
  await expect(page.getByText('it turns off at midnight')).toBeVisible()
  await page.getByRole('tab', { name: 'feedback' }).click()
  await expect(page.getByText('Migrations now run before the image is pulled.')).toBeVisible()
  await expectIconsDrawn(page)

  await nav(page, 'Settings').click()
  const sections = page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button')
  await expect(sections).toHaveCount(10)
  for (const section of await sections.all()) {
    await section.click()
    await expect(page.getByText('Loading…')).toHaveCount(0)
    await expectIconsDrawn(page)
  }
  await expect(page.getByText('This page only')).toBeVisible()
})

test('every answer has the security headers, and a missing file is a 404', async ({ request }) => {
  for (const [path, status, embedders] of [['/', 200, "'none'"], ['/demo/', 200, 'https://oxhive.dev'], ['/demo/embed/', 200, 'https://oxhive.dev'], ['/assets/gone.js', 404, "'none'"]]) {
    const res = await request.get(path)
    expect(res.status()).toBe(status)
    expect(res.headers()['content-security-policy']).toBe(`default-src 'self'; script-src 'self'; connect-src 'none'; img-src 'self' data:; style-src 'self'; font-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors ${embedders}`)
    expect(res.headers()['x-content-type-options']).toBe('nosniff')
  }
})

test('/demo opens the demo', async ({ page }) => {
  await page.goto('/demo')
  await expect(page).toHaveURL(/\/demo\/$/)
  await expect(demoBar(page)).toBeVisible()
  await expect(page.getByLabel('Memory graph')).toBeVisible()
})

const openMemory = async (page, title) => {
  await page.goto('/demo/#/memories')
  await showAs(page, 'List')
  await page.getByRole('textbox', { name: 'Search memories' }).fill(title)
  await page.getByText(title, { exact: true }).filter({ visible: true }).first().click()
  await expect(page.locator('#mem-title')).toHaveValue(title)
}

test('the demo opens without loading more code', async ({ page }) => {
  await page.goto('/')
  await expect(signIn(page)).toBeFocused()
  await page.route(/\.js$/, r => r.abort()) // offline, or a tab opened before a new deploy
  await page.getByRole('button', { name: 'Try the demo' }).click()
  await expect(demoBar(page)).toBeVisible()
  await expect(nav(page, 'Memories')).toContainText('4')
})

test('edits last until Reset', async ({ page }) => {
  await openMemory(page, 'Stock is reserved at checkout')
  await page.locator('#mem-title').fill('Stock is held for an hour')
  await page.keyboard.press('Control+s')
  await page.getByLabel('Search memories').fill('held for an hour')
  await expect(page.getByText('Stock is held for an hour', { exact: true }).first()).toBeVisible()

  await page.getByRole('button', { name: 'Reset demo' }).click()
  await expect(page.getByText('Sample data restored')).toBeVisible()
  await expect(demoBar(page)).toBeVisible()
  await showAs(page, 'List')
  await page.getByLabel('Search memories').fill('Stock is')
  await expect(page.getByText('Stock is reserved at checkout', { exact: true }).first()).toBeVisible()
  await expect(page.getByText('Stock is held for an hour', { exact: true })).toHaveCount(0)
})

test('Back and Exit return to the sign-in page', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', { name: 'Try the demo' }).click()
  await expect(demoBar(page)).toBeVisible()
  await page.goBack()
  await expect(signIn(page)).toBeFocused()
  await page.getByRole('button', { name: 'Try the demo' }).click()
  await page.getByRole('button', { name: 'Exit demo' }).click()
  await expect(signIn(page)).toBeFocused()
})

test("an edit left open doesn't come back after a reload", async ({ page }) => {
  await openMemory(page, 'Refund rules')
  await page.locator('#mem-title').fill('Half-written title')
  await page.waitForTimeout(700) // drafts are saved with a delay
  await page.reload()
  await openMemory(page, 'Refund rules')
})

test('a suggestion and an audit fix update the page', async ({ page }) => {
  await page.goto('/demo/#/graph')
  const badge = nav(page, 'Memories')
  await expect(badge).toContainText('4') // three connections and one fix
  await page.getByRole('button', { name: 'audit' }).click()
  await page.getByRole('button', { name: 'Approve' }).first().click()
  await expect(badge).toContainText('3')
  await expect(page.getByRole('button', { name: 'Approve' })).toHaveCount(3)
  await page.getByRole('button', { name: 'Approve' }).last().click()
  await expect(badge).toContainText('2')
  await openMemory(page, 'Running the shop')
  await expect(page.getByText('kept 30 days').first()).toBeVisible()
})

test('the counts follow Clear all and a new memory', async ({ page }) => {
  await page.goto('/demo/#/settings')
  await page.getByRole('button', { name: 'Danger zone' }).click()
  await page.getByRole('button', { name: 'Clear all' }).click()
  await page.getByRole('dialog').getByRole('textbox').fill('DELETE')
  await page.getByRole('dialog').getByRole('button').last().click()
  const counts = page.getByRole('complementary').first()
  await expect(counts).toContainText(/Memories\s*0\s*Conflicts\s*0/)
  for (const name of ['Memories', 'Feedback']) await expect(nav(page, name)).not.toContainText(/\d$/)
  await page.getByRole('button', { name: 'New', exact: true }).click()
  await page.locator('#mem-title').fill('First')
  await page.locator('#mem-content').fill('Some text')
  await page.keyboard.press('Control+s')
  await expect(counts).toContainText(/Memories\s*1\s*Conflicts\s*0/)
})

test('the demo starts on Graph again after leaving with unsaved tag settings', async ({ page }) => {
  const dialogs = []
  page.on('dialog', d => { dialogs.push(d.message()); return d.dismiss() })
  await page.goto('/demo/#/settings')
  await page.getByRole('button', { name: 'Tags', exact: true }).click()
  await page.getByLabel('New namespace name').fill('mine')
  await page.keyboard.press('Enter')
  await page.evaluate(() => { history.pushState(null, '', '/'); dispatchEvent(new PopStateEvent('popstate')) }) // as with Back
  await page.getByRole('button', { name: 'Try the demo' }).click()
  await expect(page.getByLabel('Memory graph')).toBeVisible()
  expect(dialogs).toEqual([])
})

test('running an audit says it needs Mynd', async ({ page }) => {
  await page.goto('/demo/#/graph')
  await page.getByRole('button', { name: 'audit' }).click()
  await page.getByRole('button', { name: 'Run audit' }).click()
  await expect(page.getByText('Not available in the demo. Install Mynd to use this.')).toBeVisible()
})

test.describe('on a phone with a dark theme', () => {
  test.use({ viewport: { width: 360, height: 740 }, isMobile: true, colorScheme: 'dark' })
  test('the sign-in page is light and fits', async ({ page }) => {
    await page.goto('/')
    await expect(page.locator('.signin')).toHaveCSS('background-color', 'rgb(247, 249, 251)')
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360)
    expect(await page.locator('.signin').evaluate(el => el.scrollWidth)).toBeLessThanOrEqual(360)
    const [demo, local] = await page.locator('.signin__tile').evaluateAll(els => els.map(el => el.getBoundingClientRect()).map(r => ({ x: r.x, y: r.y })))
    expect(local.x).toBe(demo.x)
    expect(local.y).toBeGreaterThan(demo.y)
    // The dashboard needs more room than a phone has, so it is laid out wider and scaled down.
    await page.getByRole('button', { name: 'Try the demo' }).click()
    await expect.poll(() => page.evaluate(() => document.documentElement.clientWidth)).toBe(980)
    await page.getByRole('button', { name: 'Exit demo' }).click()
    await expect.poll(() => page.evaluate(() => document.documentElement.clientWidth)).toBe(360)
  })
})

// True when nothing is drawn along the canvas edges, so no memory is cut off.
const edgesEmpty = page => page.getByLabel('Memory graph').evaluate(c => {
  const { width: w, height: h } = c, ctx = c.getContext('2d')
  if (!w || !h) return false
  const strips = [[0, 0, w, 4], [0, h - 4, w, 4], [0, 0, 4, h], [w - 4, 0, 4, h]].map(r => ctx.getImageData(...r).data)
  return strips.every(d => d.every((v, i) => v === d[i % 4]))
})
const camera = page => page.evaluate(() => JSON.parse(localStorage.getItem('mynd.graph.camera')))

for (const [how, open] of [
  ['opened first', async page => page.goto('/demo/#/graph')],
  ['opened after another view', async page => { await page.goto('/demo/#/analytics'); await page.waitForTimeout(6000); await nav(page, 'Memories').click() }],
]) {
  test(`the graph fits the window, ${how}`, async ({ page }) => {
    await open(page)
    await page.waitForTimeout(6000) // the layout settles
    expect(await edgesEmpty(page)).toBe(true)
    expect(await camera(page)).toBe(null) // only a view someone chose is remembered
  })
}

test('the graph stops fitting once the view is moved', async ({ page }) => {
  await page.goto('/demo/#/graph')
  await page.getByLabel('Memory graph').hover()
  await page.waitForTimeout(1000)
  expect(await edgesEmpty(page)).toBe(true)
  await page.mouse.wheel(0, -600) // zoom in
  await expect.poll(() => camera(page)).not.toBe(null)
  // Not by what the canvas edges show: whole projects can happen to fit the zoomed view too.
  await page.evaluate(() => {
    window.scales = new Set()
    const { scale } = CanvasRenderingContext2D.prototype
    CanvasRenderingContext2D.prototype.scale = function (x, y) { window.scales.add(x); return scale.call(this, x, y) }
  })
  await page.waitForTimeout(1500) // the layout is still settling
  expect(await page.evaluate(() => [...window.scales])).toEqual([(await camera(page)).k])
})

test('a project chosen while the layout settles ends up fitting the window', async ({ page }) => {
  await page.goto('/demo/#/graph')
  await page.getByRole('button', { name: 'Filter', exact: true }).click()
  await page.getByRole('group', { name: 'Filters' }).getByLabel('Project').selectOption('homelab')
  await page.getByRole('button', { name: 'Done' }).click()
  await page.waitForTimeout(6000) // the layout settles
  expect(await edgesEmpty(page)).toBe(true)
  // The box, about 500px wide or more, covers the middle of the canvas.
  expect(await page.getByLabel('Memory graph').evaluate(c =>
    c.getContext('2d').getImageData(c.width / 2, c.height / 2, 1, 1).data[3])).toBeGreaterThan(0)
  expect(await camera(page)).toBe(null)
})

test('the graph stays fitted while the arrow keys reach an outer memory', async ({ page }) => {
  await page.goto('/demo/#/graph')
  await page.waitForTimeout(6000) // the layout settles
  await page.keyboard.press('Shift') // so the focus counts as keyboard focus
  await page.getByLabel('Memory graph').focus()
  for (let i = 0; i < 8; i++) await page.keyboard.press('ArrowUp')
  expect(await edgesEmpty(page)).toBe(true)
  expect(await camera(page)).toBe(null)
})

test('"Use local Mynd" stays on one line', async ({ page }) => {
  await page.goto('/')
  const lines = await page.locator('.signin__tile:disabled strong').evaluate(el => {
    const range = document.createRange()
    range.selectNodeContents(el.firstChild)
    return new Set([...range.getClientRects()].map(r => Math.round(r.top))).size
  })
  expect(lines).toBe(1)
})
