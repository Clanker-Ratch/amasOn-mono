import { expect, json, test } from './fixtures';

const CUSTOMER = {
  email: 'ana@example.com',
  department: null,
  is_department_head: false,
  type: 'customer',
  permissions: [],
};

test.describe('session', () => {
  test('a private page sends a visitor to the login and back after logging in', async ({
    page,
    api,
  }) => {
    await page.route('**/api/v1/auth/login', (route) => json(route, { access_token: 'token-1' }));
    await page.route('**/api/v1/auth/me', (route) => json(route, CUSTOMER));
    await page.goto('/account');
    await expect(page).toHaveURL(/\/login/);
    // A visitor never asked for a refresh, so the console has no 401.
    expect(api.urls.filter((url) => url.includes('/auth/refresh'))).toEqual([]);

    await page.getByLabel('Email').fill('ana@example.com');
    await page.getByLabel('Password').fill('correct horse');
    await page.getByRole('button', { name: 'Log in' }).click();

    await expect(page).toHaveURL(/\/account/);
  });

  test('the customer account stays readable at mobile and desktop widths', async ({ page }) => {
    await page.route('**/api/v1/auth/login', (route) => json(route, { access_token: 'token-1' }));
    await page.route('**/api/v1/auth/me', (route) => json(route, CUSTOMER));
    await page.route('**/api/v1/auth/logout', (route) => route.fulfill({ status: 204 }));
    await page.route('**/api/v1/account/orders', (route) =>
      json(route, [
        {
          id: 1,
          number: 'W-0123456789ABCDEF',
          date: '2026-12-20',
          channel: 'web',
          status: 'in_logistics',
          total_cents: 2420,
          tracking_code: 'AM0000000001',
        },
      ]),
    );
    await page.route('**/api/v1/account/shipments', (route) => json(route, []));
    await page.route('**/api/v1/account/invoices', (route) =>
      json(route, [
        {
          id: 3,
          number: 'F26-0001',
          date: '2026-12-20',
          due_date: '2026-12-20',
          total_cents: 2771,
          order_id: 1,
          status: null,
        },
      ]),
    );
    await page.route('**/api/v1/account/profile', (route) =>
      json(route, {
        email: CUSTOMER.email,
        name: 'Ana',
        last_name: 'Lopez',
        phone: null,
        tax_id: '12345678Z',
        type: 'individual',
      }),
    );
    await page.route('**/api/v1/account/address', (route) =>
      json(route, { address: null, postal_code: null, city: null, complete: false }),
    );
    await page.goto('/login');
    await page.getByLabel('Email').fill(CUSTOMER.email);
    await page.getByLabel('Password').fill('correct horse');
    await page.getByRole('button', { name: 'Log in' }).click();
    await expect(page.getByRole('heading', { name: 'My account' })).toBeVisible();
    await expect(page.getByText(CUSTOMER.email)).toBeVisible();

    const actions = page.getByRole('navigation', { name: 'What you can do' });
    await expect(actions.getByRole('link')).toHaveCount(7);
    for (const width of [320, 1024]) {
      await page.setViewportSize({ width, height: 900 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        width,
      );
      await expect(actions.getByRole('link', { name: 'Send a parcel' })).toBeVisible();
      await expect(actions.getByRole('link', { name: /Become a collaborator/ })).toBeVisible();
    }

    await expect(page.getByText('W-0123456789ABCDEF')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Download invoice F26-0001' })).toBeVisible();
    await page.setViewportSize({ width: 320, height: 900 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      320,
    );
    await page.setViewportSize({ width: 1024, height: 900 });
    await page.screenshot({
      path: process.env['SHOT'] ?? 'test-results/account.png',
      fullPage: true,
    });

    await page.getByRole('button', { name: 'Log out' }).click();
    await expect(page).toHaveURL(/\/login/);
  });

  test('a wrong password shows one error and keeps the form', async ({ page }) => {
    await page.route('**/api/v1/auth/login', (route) =>
      route.fulfill({
        status: 401,
        contentType: 'application/json',
        body: '{"code":"INVALID_CREDENTIALS"}',
      }),
    );
    await page.goto('/login');
    await page.getByLabel('Email').fill('ana@example.com');
    await page.getByLabel('Password').fill('wrong');
    await page.getByRole('button', { name: 'Log in' }).click();

    await expect(page.getByRole('alert')).toHaveCount(1);
    await expect(page).toHaveURL(/\/login/);
  });

  test('the access token is never written to the browser storage', async ({ page }) => {
    await page.route('**/api/v1/auth/login', (route) =>
      json(route, { access_token: 'secret-token' }),
    );
    await page.route('**/api/v1/auth/me', (route) => json(route, CUSTOMER));
    await page.goto('/login');
    await page.getByLabel('Email').fill('ana@example.com');
    await page.getByLabel('Password').fill('correct horse');
    await page.getByRole('button', { name: 'Log in' }).click();
    await expect(page).not.toHaveURL(/\/login/);

    const stored = await page.evaluate(() =>
      JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie]),
    );
    expect(stored).not.toContain('secret-token');
  });

  test('an unknown address lands on the public store for a visitor', async ({ page }) => {
    await page.goto('/this/does/not/exist');
    await expect(page).toHaveURL(/\/store/);
  });
});
