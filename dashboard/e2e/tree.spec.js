import { test, expect, createMemory, createTree, showAs, API_BASE } from './fixtures.js'

// Every project's index tree at once (MYND-026).
const row = (page, id) => page.locator(`[data-memory-id="${id}"]`)
const section = (page, name) => page.locator('section', { has: page.getByRole('heading', { name: new RegExp(`^${name} \\d+$`) }) })
const scroller = page => page.getByTestId('left').locator('> div.overflow-y-auto')

async function openTree(page) {
  await page.goto('/#/memories')
  await showAs(page, 'Tree')
}
const patch = async (api, id, data) => expect((await api.patch(`${API_BASE}/api/v1/memories/${id}`, { data })).ok()).toBeTruthy()

test('shows the trees of two projects at once, and the loose memories in the list', async ({ page, api }) => {
  const a = await createTree(api, 'alpha')
  const b = await createTree(api, 'beta')
  for (let i = 0; i < 20; i++) await createMemory(api, { title: `Filler ${i}`, tags: ['project:alpha'] })
  await createMemory(api, { title: 'No home' })
  await openTree(page)
  await expect(section(page, 'alpha').locator(row(page, a.deep.id))).toBeVisible()
  await expect(section(page, 'beta').locator(row(page, b.deep.id))).toBeVisible()
  await expect(section(page, 'beta')).toContainText('Not filed under any index')
  await expect(page.getByRole('heading', { name: 'beta 5' })).toBeVisible()

  await row(page, a.root.id).click() // the open memory must not win over the link
  await page.getByRole('button', { name: 'Show in the list' }).click()
  await expect(page.getByRole('button', { name: /^No project/ })).toBeFocused()
  await expect(page.locator('.memory-card', { hasText: 'No home' })).toBeInViewport()
})

test('folds and unfolds with the keyboard, and skips what is folded', async ({ page, api }) => {
  const { keys, leaked, deep } = await createTree(api, 'alpha')
  await openTree(page)
  await page.getByRole('button', { name: 'Fold alpha keys' }).focus()
  await page.keyboard.press('Enter')
  const arrow = page.getByRole('button', { name: 'Unfold alpha keys' })
  await expect(arrow).toBeFocused()
  await expect(arrow).toHaveAttribute('aria-expanded', 'false')
  await expect(row(page, leaked.id)).toBeHidden()
  await page.keyboard.press('Tab')
  await expect(row(page, keys.id)).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(page.getByRole('button', { name: /^Not filed under any index/ })).toBeFocused()
  await arrow.focus()
  await page.keyboard.press('Space')
  await expect(row(page, deep.id)).toBeVisible()
})

test('closing the details returns focus to a row under a folded index', async ({ page, api }) => {
  const { deep } = await createTree(api, 'alpha')
  await openTree(page)
  await row(page, deep.id).click()
  await page.getByRole('button', { name: 'Fold alpha keys' }).click()
  await expect(row(page, deep.id)).toBeHidden()
  await page.getByRole('button', { name: 'Close details' }).focus()
  await page.keyboard.press('Enter')
  await expect(row(page, deep.id)).toBeFocused()
})

test('switching to Tree shows a deeply nested open memory, without taking focus', async ({ page, api }) => {
  await createTree(api, 'alpha')
  for (let i = 0; i < 30; i++) await createMemory(api, { title: `Filler ${i}`, tags: ['project:alpha'] })
  const { deep } = await createTree(api, 'beta', 'Far down')
  await openTree(page)
  await page.getByRole('button', { name: 'Fold beta leaked' }).click()
  await page.getByRole('button', { name: 'Fold beta keys' }).click()
  await page.getByRole('button', { name: /^beta \d/ }).click()
  await showAs(page, 'List')
  await row(page, deep.id).click()
  await showAs(page, 'Tree')
  await expect(row(page, deep.id)).toBeInViewport()
  await expect(row(page, deep.id)).toHaveAttribute('aria-current', 'true')
  await expect(page.getByRole('button', { name: 'Tree', exact: true })).toBeFocused()

  // Opening a row that is in view does not move the tree.
  const top = await scroller(page).evaluate(el => el.scrollTop)
  expect(top).toBeGreaterThan(0)
  await page.getByRole('button', { name: /^beta leaked/ }).click()
  await expect(page.locator('#mem-title')).toHaveValue('beta leaked')
  expect(await scroller(page).evaluate(el => el.scrollTop)).toBe(top)
})

test('a background refresh leaves scrolling, folds and focus alone', async ({ page, api }) => {
  const { deep, leaked } = await createTree(api, 'alpha')
  for (let i = 0; i < 40; i++) await createMemory(api, { title: `Filler ${String(i).padStart(2, '0')}`, tags: ['project:alpha'] })
  const beta = await createTree(api, 'beta')
  await openTree(page)
  await row(page, deep.id).click()
  await page.getByRole('button', { name: 'Fold alpha keys' }).click()
  await page.getByRole('button', { name: 'Fold beta keys' }).focus()
  const top = () => scroller(page).evaluate(el => el.scrollTop)
  await expect.poll(top).toBeGreaterThan(0)
  const before = await top()

  await patch(api, beta.keys.id, { title: 'beta keys, renamed' })
  await expect(page.getByRole('button', { name: 'Fold beta keys, renamed' })).toBeFocused()
  expect(await top()).toBe(before)
  await expect(page.getByRole('button', { name: 'Unfold alpha keys' })).toHaveAttribute('aria-expanded', 'false')
  await expect(row(page, leaked.id)).toBeHidden()
})

test('one project that fails to load leaves the others, and can be tried again', async ({ page, api }) => {
  const a = await createTree(api, 'alpha')
  const b = await createTree(api, 'beta')
  const fail = route => route.fulfill({ status: 500, json: { error: 'database is locked' } })
  await page.route('**/projects/alpha/tree*', fail)
  await openTree(page)
  await expect(section(page, 'alpha')).toContainText('database is locked')
  await expect(row(page, b.deep.id)).toBeVisible()
  await page.unroute('**/projects/alpha/tree*', fail)
  await page.getByRole('button', { name: 'Retry' }).press('Enter')
  await expect(row(page, a.deep.id)).toBeVisible()
  await expect(page.getByRole('button', { name: /^alpha \d/ })).toBeFocused()
})
