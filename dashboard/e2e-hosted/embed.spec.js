import { test, expect } from '@playwright/test'

// Chrome stops public sites from framing localhost, which would hide what the header does.
test.use({ launchOptions: { args: ['--disable-features=LocalNetworkAccessChecks'] } })

const embed = async (page, site, address, width = 1200) => {
  await page.route(`${site}/`, r => r.fulfill({ contentType: 'text/html', body: `<iframe src="${address}" width="${width}" height="${width > 640 ? 800 : 640}"></iframe>` }))
  await page.goto(`${site}/`)
  return page.frameLocator('iframe')
}

test('the landing page can embed the demo, without a way to the sign-in page', async ({ page, baseURL }) => {
  const demo = await embed(page, 'https://oxhive.dev', `${baseURL}/demo/#/graph`)
  await expect(demo.getByLabel('Memory graph')).toBeVisible()
  await expect(demo.getByRole('button', { name: 'Reset demo' })).toBeVisible()
  await expect(demo.getByRole('button', { name: 'Exit demo' })).toHaveCount(0)
})

for (const [site, path] of [['https://example.com', '/demo/'], ['https://example.com', '/demo/embed/'], ['https://oxhive.dev', '/']]) {
  test(`${site} can't embed ${path}`, async ({ page, baseURL }) => {
    const refused = page.waitForEvent('console', m => /frame-ancestors/.test(m.text()))
    await embed(page, site, baseURL + path)
    await refused
  })
}

// The embed at /demo/embed/ (MYND-028)
const START = 'Prices are integers in cents'

async function openEmbed(page, baseURL, { query = '', width } = {}) {
  const problems = []
  page.on('console', m => m.type() === 'error' && problems.push(m.text()))
  page.on('pageerror', e => problems.push(String(e)))
  const demo = await embed(page, 'https://oxhive.dev', `${baseURL}/demo/embed/${query}`, width)
  await expect(demo.getByLabel('Memory graph')).toBeVisible()
  return { demo, problems }
}
// An unknown icon name is drawn as its text, wider than one em.
const wideIcons = demo => demo.locator('.material-symbols-outlined:visible').evaluateAll(els => els
  .filter(el => el.getBoundingClientRect().width > parseFloat(getComputedStyle(el).fontSize) + 1).map(el => el.textContent.trim()))

test('the embed is the Memories screen alone, with details that can be hidden', async ({ page, baseURL }) => {
  const { demo, problems } = await openEmbed(page, baseURL)
  await expect(demo.locator('#mem-title')).toHaveValue(START)
  await expect(demo.getByRole('navigation')).toHaveCount(0)
  await expect(demo.getByRole('button', { name: 'Reset demo' })).toHaveCount(0)
  await expect(demo.locator('html')).toHaveAttribute('data-theme', 'light')
  await expect(demo.getByText('3 suggested connections')).toBeVisible()
  expect(await wideIcons(demo)).toEqual([])

  const graph = demo.getByLabel('Memory graph')
  const before = (await graph.boundingBox()).width
  await demo.getByRole('button', { name: 'Hide details' }).click()
  const details = demo.getByRole('button', { name: `Details ${START}` })
  await expect(details).toBeFocused()
  expect((await graph.boundingBox()).width).toBeGreaterThan(before + 300)
  expect(await wideIcons(demo)).toEqual([])
  await details.click()
  await expect(demo.getByRole('button', { name: 'Hide details' })).toBeFocused()

  const opened = page.waitForEvent('popup')
  await demo.getByRole('link', { name: 'Open the full demo' }).click()
  await expect((await opened).getByRole('region', { name: 'About this demo' })).toBeVisible()
  expect(problems).toEqual([])
})

test('the embed is dark when the landing page asks', async ({ page, baseURL }) => {
  const { demo } = await openEmbed(page, baseURL, { query: '?theme=dark' })
  await expect(demo.locator('html')).toHaveAttribute('data-theme', 'dark')
})

test('/demo/embed opens the embed', async ({ page }) => {
  await page.goto('/demo/embed')
  await expect(page.getByRole('link', { name: 'Open the full demo' })).toBeVisible()
})

test('on a phone the embed shows the graph first and fits', async ({ page, baseURL }) => {
  const { demo, problems } = await openEmbed(page, baseURL, { width: 358 })
  await expect(demo.locator('#mem-title')).toBeHidden()
  await expect(demo.getByRole('button', { name: 'Accept all' })).toBeHidden()
  await expect(demo.getByRole('status').filter({ hasText: 'memories' })).toBeHidden()
  expect(await demo.locator('html').evaluate(() => Math.max(...[...document.querySelectorAll('button, a, input')]
    .filter(el => el.checkVisibility()).map(el => el.getBoundingClientRect().right)))).toBeLessThanOrEqual(358)
  await expect(demo.getByLabel('Memory graph')).toHaveCSS('touch-action', 'pan-y') // a swipe scrolls the landing page
  await demo.getByRole('button', { name: 'List', exact: true }).click()
  await demo.getByLabel('Group by').click({ trial: true }) // not under the Details button
  await demo.getByRole('button', { name: `Details ${START}` }).click()
  await expect(demo.locator('#mem-title')).toHaveValue(START)
  await demo.getByRole('button', { name: '/memory-edit' }).click()
  const toast = await demo.getByText('With Mynd installed').boundingBox()
  expect(toast.x).toBeGreaterThanOrEqual(0)
  expect(toast.x + toast.width).toBeLessThanOrEqual(358)
  await demo.getByRole('button', { name: 'Hide details' }).click()
  await demo.getByRole('button', { name: 'Review next' }).click()
  await expect(demo.getByRole('button', { name: /accept/i }).filter({ visible: true }).first()).toBeVisible()
  expect(problems).toEqual([])
})

test.describe('by touch', () => {
  test.use({ hasTouch: true })
  test('in the embed one finger leaves the graph alone, two fingers zoom it', async ({ page }) => {
    await page.goto('/demo/embed/')
    const graph = page.getByLabel('Memory graph')
    await expect(graph).toBeVisible()
    const { x, y, width, height } = await graph.boundingBox()
    const cdp = await page.context().newCDPSession(page)
    const touch = (type, ...xs) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: xs.map((dx, id) => ({ x: x + width / 2 + dx, y: y + height / 2, id })) })
    const camera = () => page.evaluate(() => JSON.parse(localStorage.getItem('mynd.graph.camera')))
    await expect.poll(camera).not.toBeNull() // it opens centered on a memory
    await graph.click({ button: 'right' }) // after any press the settling layout no longer centers that memory again
    const before = await camera()
    // Sideways, since the browser itself takes a vertical swipe.
    await touch('touchStart', 0)
    for (const dx of [20, 40, 80]) await touch('touchMove', dx)
    await touch('touchEnd')
    expect(await camera()).toEqual(before)
    await touch('touchStart', -40)
    await touch('touchStart', -40, 40)
    for (const dx of [60, 80]) await touch('touchMove', -dx, dx)
    await touch('touchEnd')
    expect((await camera()).k).toBeGreaterThan(before.k * 1.5)
  })
})

test('on the smallest phone the Filter menu and the list fit', async ({ page, baseURL }) => {
  const { demo } = await openEmbed(page, baseURL, { width: 276 })
  const fits = async at => {
    const { x, width } = await at.boundingBox()
    expect(x).toBeGreaterThanOrEqual(0)
    expect(x + width).toBeLessThanOrEqual(276)
  }
  await demo.getByRole('button', { name: 'Filter', exact: true }).click()
  await fits(demo.getByRole('group', { name: 'Filters' }))
  await demo.getByRole('button', { name: 'Done' }).click()
  await demo.getByRole('button', { name: 'List', exact: true }).click()
  await fits(demo.locator('.memory-card').first())
})
