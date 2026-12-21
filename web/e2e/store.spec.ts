import { HONEY, expect, json, test } from './fixtures';

test.describe('public store', () => {
  test('a visitor browses the catalogue without logging in', async ({ page, api }) => {
    await page.goto('/store/catalogue');

    await expect(page.getByText('Orange blossom honey')).toBeVisible();
    await expect(page.getByText('Olive oil')).toBeVisible();
    // 10.00 + 10 % VAT.
    await expect(page.getByText('11.00').first()).toBeVisible();
    // No session, so no refresh and no private call.
    expect(api.urls.filter((url) => url.includes('/auth/'))).toEqual([]);
  });

  test('searching sends the text and shows only what matches', async ({ page, api }) => {
    await page.goto('/store');
    await page.getByRole('searchbox', { name: 'Search products' }).fill('olive');
    await page.getByRole('button', { name: 'Search' }).click();

    await expect(page.getByText('Olive oil')).toBeVisible();
    await expect(page.getByText('Orange blossom honey')).toHaveCount(0);
    expect(api.urls).toContain('GET /api/v1/store/products');
  });

  test('a product that is gone says so instead of failing', async ({ page }) => {
    await page.route('**/api/v1/store/products/99', (route) =>
      route.fulfill({ status: 404, contentType: 'application/json', body: '{"code":"NOT_FOUND"}' }),
    );
    await page.goto('/store/products/99');
    await expect(page.getByRole('main')).toBeVisible();
    await expect(page.getByText('UNPLANNED')).toHaveCount(0);
  });

  test('checkout follows the stored order through a signed payment and a reload', async ({
    page,
    context,
    api,
  }) => {
    let paid = false;
    const storedOrder = {
      order: { id: 8, number: 'W-DEMO', status: 'registered', total_cents: 1100 },
      shipment: null,
      shipping_cents: 351,
      total_cents: 1451,
    };
    await page.route('**/api/v1/store/products/1', (route) => json(route, HONEY));
    await page.route('**/api/v1/auth/login', (route) => json(route, { access_token: 'fixture' }));
    await page.route('**/api/v1/auth/refresh', (route) => json(route, { access_token: 'fixture' }));
    await page.route('**/api/v1/auth/me', (route) =>
      json(route, {
        email: 'customer@example.test',
        department: null,
        is_department_head: false,
        type: 'customer',
        permissions: [],
      }),
    );
    await page.route('**/api/v1/store/orders', (route) => json(route, storedOrder, 201));
    await page.route('**/api/v1/store/orders/8', (route) =>
      json(route, {
        ...storedOrder,
        order: { ...storedOrder.order, status: paid ? 'in_logistics' : 'registered' },
        payment_status: paid ? 'collected' : 'pending',
        payment_matches_total: true,
        shipment: paid ? { tracking_code: 'AMS-DEMO', amount_cents: 290 } : null,
      }),
    );
    await page.route('**/api/v1/store/orders/8/payment-link', (route) =>
      json(route, {
        url: `${new URL(page.url()).origin}/api/v1/payments/redsys/checkout/123?proof=fixture`,
      }),
    );
    await context.route('**/api/v1/payments/redsys/checkout/123?proof=fixture', async (route) => {
      paid = true;
      await route.fulfill({ contentType: 'text/html', body: '<p>Sandbox fixture</p>' });
    });

    await page.goto('/store/products/1');
    await page.getByRole('button', { name: 'Add to cart' }).click();
    await page.getByRole('link', { name: 'See the cart (1)' }).click();
    await page.getByRole('button', { name: 'Log in to place the order' }).click();
    await page.getByLabel('Email').fill('customer@example.test');
    await page.getByLabel('Password').fill('test-password');
    await page.getByRole('button', { name: 'Log in' }).click();
    await page.getByRole('button', { name: 'Place order' }).click();
    await expect(page).toHaveURL(/\/store\/orders\/8/);
    await expect(page.getByRole('heading', { name: 'Waiting for payment' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Payment confirmed' })).toHaveCount(0);
    await expect(page.getByText('Total €14.51')).toBeVisible();
    const popupPromise = page.waitForEvent('popup');
    await page.getByRole('link', { name: 'Pay with Redsys' }).click();
    const popup = await popupPromise;
    await expect(popup.getByText('Sandbox fixture')).toBeVisible();
    await popup.close();
    const refresh = page.getByRole('button', { name: 'Refresh order' });
    if (await refresh.isVisible()) await refresh.click();
    await expect(page.getByRole('heading', { name: 'Payment confirmed' })).toBeVisible();
    await expect(page.getByText('AMS-DEMO')).toBeVisible();
    await page.reload();
    await expect(page.getByRole('heading', { name: 'Payment confirmed' })).toBeVisible();
    expect(api.urls.filter((url) => url === 'POST /api/v1/store/orders')).toHaveLength(1);
    expect(
      api.urls.filter((url) => url === 'POST /api/v1/store/orders/8/payment-link'),
    ).toHaveLength(1);
  });
});
