import { defineConfig, devices } from '@playwright/test'

export default defineConfig({
  testDir: './tests/website',
  fullyParallel: false,
  workers: 1,
  timeout: 60_000,
  expect: { timeout: 10_000 },
  reporter: [
    ['list'],
    ['html', { outputFolder: 'playwright-report-website', open: 'never' }],
  ],
  outputDir: 'test-results/website',
  use: {
    baseURL: 'http://127.0.0.1:4173/Miyo',
    channel: 'chrome',
    locale: 'en-US',
    viewport: { width: 1440, height: 900 },
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  webServer: {
    command: 'node ../scripts/preview_site.mjs',
    url: 'http://127.0.0.1:4173/Miyo/',
    reuseExistingServer: true,
    timeout: 60_000,
  },
  projects: [
    {
      name: 'desktop-chrome',
      use: { ...devices['Desktop Chrome'], channel: 'chrome' },
    },
  ],
})
