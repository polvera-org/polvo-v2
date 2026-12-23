import { defineConfig } from '@playwright/test'

export default defineConfig({
  testDir: './apps/web/e2e',
  timeout: 30_000,
  fullyParallel: false,
  // A sandbox sees every core of its host but may use only a few.
  workers: process.env.CI ? undefined : 2,
  retries: process.env.CI ? 1 : 0,
  use: {
    baseURL: 'http://127.0.0.1:4141',
    trace: 'on-first-retry',
    // A test looks at where things end up. The tests of the motion turn it on for themselves.
    contextOptions: { reducedMotion: 'reduce' },
  },
})
