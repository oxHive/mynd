import { test, expect } from '@playwright/test'

// Chrome stops public sites from framing localhost, which would hide what the header does.
test.use({ launchOptions: { args: ['--disable-features=LocalNetworkAccessChecks'] } })

const embed = async (page, site, address) => {
  await page.route(`${site}/`, r => r.fulfill({ contentType: 'text/html', body: `<iframe src="${address}" width="1200" height="800"></iframe>` }))
  await page.goto(`${site}/`)
  return page.frameLocator('iframe')
}

test('the landing page can embed the demo, without a way to the sign-in page', async ({ page, baseURL }) => {
  const demo = await embed(page, 'https://oxhive.dev', `${baseURL}/demo/#/graph`)
  await expect(demo.getByLabel('Memory graph')).toBeVisible()
  await expect(demo.getByRole('button', { name: 'Reset demo' })).toBeVisible()
  await expect(demo.getByRole('button', { name: 'Exit demo' })).toHaveCount(0)
})

for (const [site, path] of [['https://example.com', '/demo/'], ['https://oxhive.dev', '/']]) {
  test(`${site} can't embed ${path}`, async ({ page, baseURL }) => {
    const refused = page.waitForEvent('console', m => /frame-ancestors/.test(m.text()))
    await embed(page, site, baseURL + path)
    await refused
  })
}
