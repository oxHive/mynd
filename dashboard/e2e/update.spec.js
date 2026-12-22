import { test, expect } from './fixtures.js'

// The real backend has no newer release to offer, so its update state is mocked.
async function mockUpdate(page, overrides = {}) {
  const body = {
    available: true, platform_supported: true, apply_enabled: true, upgrade_command: null, status: 'idle',
    current_version: '0.25.0', latest_version: '0.26.0', release_url: null, update_started_at: null, error: null,
    release_notes_md: '### Bug Fixes\n\n' + Array.from({ length: 60 }, (_, i) => `- fix number ${i} (\`abc${i}\`)`).join('\n'),
    ...overrides,
  }
  await page.route('**/api/v1/update', route => route.fulfill({ json: body }))
}
const card = page => page.getByRole('button', { name: /^Update available/ })
const css = (locator, prop) => locator.evaluate((el, p) => getComputedStyle(el)[p], prop)

for (const width of [1400, 1024]) {
  test(`the update card differs from the sidebar at ${width}px and reacts to hover`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 })
    await mockUpdate(page)
    await page.goto('/#/memories')
    const rest = await css(card(page), 'backgroundColor')
    expect(rest).not.toBe('rgba(0, 0, 0, 0)')
    expect(await css(card(page), 'borderTopWidth')).toBe('1px')
    await card(page).hover()
    await expect.poll(() => css(card(page), 'backgroundColor')).not.toBe(rest)
  })
}
