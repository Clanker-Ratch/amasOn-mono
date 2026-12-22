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
