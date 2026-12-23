import { defineConfig } from '@playwright/test'

// The hosted site (MYND-020), as built, on Cloudflare's local server, which applies its _headers. It needs no Mynd server.
const port = 4173
export default defineConfig({
  testDir: './e2e-hosted',
  fullyParallel: true, // each page has its own data
  retries: process.env.CI ? 1 : 0,
  reporter: 'list',
  use: { baseURL: `http://localhost:${port}`, actionTimeout: 5000, trace: 'retain-on-failure' },
  webServer: {
    command: `bun run build:hosted && bunx wrangler dev --port ${port}`,
    env: { WRANGLER_SEND_METRICS: 'false' },
    url: `http://localhost:${port}`,
    timeout: 60_000,
    reuseExistingServer: false,
  },
})
