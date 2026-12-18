import { expect, test } from './fixtures';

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
});
