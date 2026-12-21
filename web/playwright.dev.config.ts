import { defineConfig, devices } from '@playwright/test';

// End-to-end checks of the three main flows on the deployed dev environment
// (#265). Unlike playwright.config.ts they use the real API and database, so
// they run after each dev deploy (dev-e2e.yml), never in the PR checks.
export default defineConfig({
  testDir: 'e2e-dev',
  // The flows share the accounts and the orders they create, in order.
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 90_000,
  reporter: process.env['CI'] ? [['github'], ['list']] : 'list',
  use: {
    // The English build: the tests read English labels.
    baseURL: process.env['E2E_BASE_URL'] ?? 'https://dev.amas0n.me/en/',
    trace: 'off',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
});
