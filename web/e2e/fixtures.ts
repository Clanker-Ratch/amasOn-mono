import { Route, test as base } from '@playwright/test';

/** A product as `GET /api/v1/store/products` sends it. */
export const HONEY = {
  id: 1,
  reference: 'HON-1',
  name: 'Orange blossom honey',
  description: 'From the hills of Málaga.',
  price_cents: 1000,
  vat_rate: 10,
  seller: 'Miel del Sur',
  in_stock: true,
};

export const OIL = { ...HONEY, id: 2, reference: 'OIL-1', name: 'Olive oil', price_cents: 2000 };

/** What the API was asked while a test ran. */
export interface ApiCalls {
  readonly urls: string[];
}

function json(route: Route, body: unknown, status = 200) {
  return route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) });
}

/**
 * Answers the API of the page. Anything a test did not plan for gets a 500, so
 * a new request shows up as a failure and not as a silent hang.
 */
export const test = base.extend<{ api: ApiCalls }>({
  api: async ({ page }, use) => {
    const calls: ApiCalls = { urls: [] };
    page.on('request', (request) => {
      const url = new URL(request.url());
      if (url.pathname.startsWith('/api/')) calls.urls.push(`${request.method()} ${url.pathname}`);
    });
    await page.route('**/api/**', (route) => json(route, { code: 'UNPLANNED' }, 500));
    await page.route('**/api/v1/store/products*', (route) => {
      const url = new URL(route.request().url());
      const text = url.searchParams.get('q')?.toLowerCase();
      return json(
        route,
        [HONEY, OIL].filter((product) => !text || product.name.toLowerCase().includes(text)),
      );
    });
    await use(calls);
  },
});

export { json };
export { expect } from '@playwright/test';
