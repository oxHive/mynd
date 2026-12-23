import { defineConfig } from '@playwright/test'

// The hosted site (MYND-020), as built, with its Content-Security-Policy. It needs no Mynd server.
const port = 4173
export default defineConfig({
  testDir: './e2e-hosted',
  fullyParallel: true, // each page has its own data
  retries: process.env.CI ? 1 : 0,
  reporter: 'list',
  use: { baseURL: `http://localhost:${port}`, actionTimeout: 5000, trace: 'retain-on-failure' },
  webServer: {
    command: `bun run build:hosted && bunx vite preview --outDir dist-hosted --port ${port} --strictPort`,
    env: { VITE_TARGET: 'hosted' },
    url: `http://localhost:${port}`,
    timeout: 60_000,
    reuseExistingServer: false,
  },
})
