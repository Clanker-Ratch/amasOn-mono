import { APIRequestContext, expect, test } from '@playwright/test';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';

// The three main flows on dev (#265): marketplace purchase, prepaid shipment
// and logistics. Each run registers a new customer, so it never depends on
// what a previous run left. It stops before anything a person would have to
// undo: the payment reaches the Redsys test page but no card is entered, and
// the parcels it sends to the warehouse are cancelled at the end.

const SITE = new URL(process.env['E2E_BASE_URL'] ?? 'https://dev.amas0n.me/en/');
const API = `${SITE.origin}/api/v1`;
const ADMIN_EMAIL = process.env['E2E_ADMIN_EMAIL'] ?? '';
const ADMIN_PASSWORD = process.env['E2E_ADMIN_PASSWORD'] ?? '';

/** What the flows hand on to the next one. */
interface Run {
  email: string;
  password: string;
  customerId: number;
  customerToken: string;
  adminToken: string;
  orderId?: number;
  shipments: string[];
}

// Kept in a file: Playwright starts a new worker after a failed test, and
// a failed payment must not stop the logistics check that comes after it.
const STATE = join(tmpdir(), 'amason-e2e-dev.json');
const run = (existsSync(STATE) ? JSON.parse(readFileSync(STATE, 'utf8')) : {}) as Run;
function save() {
  writeFileSync(STATE, JSON.stringify(run));
}

/** A valid Spanish tax ID (DNI): 8 digits and their control letter. */
function taxId(): string {
  const number = 10_000_000 + Math.floor(Math.random() * 89_999_999);
  return `${number}${'TRWAGMYFPDXBNJZSQVHLCKE'[number % 23]}`;
}

async function login(request: APIRequestContext, email: string, password: string) {
  const response = await request.post(`${API}/auth/login`, { data: { email, password } });
  expect(response.status(), `login of ${email}`).toBe(200);
  return ((await response.json()) as { access_token: string }).access_token;
}

function bearer(token: string) {
  return { authorization: `Bearer ${token}` };
}

/** The shipment of a tracking code, as logistics sees it. */
async function shipmentId(request: APIRequestContext, code: string): Promise<number> {
  // Newest first: the run's shipments are on the first page.
  const response = await request.get(`${API}/shipments?limit=100`, {
    headers: bearer(run.adminToken),
  });
  expect(response.status()).toBe(200);
  const body = (await response.json()) as
    { id: number; tracking_code: string }[] | { items: { id: number; tracking_code: string }[] };
  const rows = Array.isArray(body) ? body : body.items;
  const found = rows.find((row) => row.tracking_code === code);
  expect(found, `shipment ${code} in the list`).toBeDefined();
  return found!.id;
}

/** Opens a payment link and checks that it hands the customer to Redsys. */
async function reachesRedsys(page: import('@playwright/test').Page, url: string) {
  await page.goto(url);
  // The page only holds the signed form and a button (its CSP allows no
  // scripts), so the customer has to press it to go to the Redsys test POS.
  await page.getByRole('button', { name: 'Continuar a Redsys' }).click();
  await page.waitForURL(/sis-t\.redsys\.es/, { timeout: 30_000 });
  await expect(page.locator('body')).not.toContainText(/SIS0\d{3}/);
}

test.beforeAll(async ({ request }) => {
  // Without the account nothing can be checked, and a skip would look green.
  expect(ADMIN_EMAIL && ADMIN_PASSWORD, 'E2E_ADMIN_EMAIL and E2E_ADMIN_PASSWORD').toBeTruthy();
  run.adminToken = await login(request, ADMIN_EMAIL, ADMIN_PASSWORD);
  run.shipments ??= [];
  save();
});

test('a visitor browses the store and tracks a parcel without an account', async ({ page }) => {
  await page.goto('store/catalogue');
  await expect(page.getByRole('link', { name: /.+/ }).first()).toBeVisible();
  await expect(page.locator('main')).not.toContainText(/error/i);

  const tracking = await page.request.get(`${API}/public/tracking/AMS-DOES-NOT-EXIST`);
  expect(tracking.status()).toBe(404);
});

test('a new customer registers and logs in', async ({ page, request }) => {
  run.email = `e2e.${Date.now()}@example.com`;
  run.password = `E2e-${Math.random().toString(36).slice(2)}A1`;
  const registered = await request.post(`${API}/auth/register`, {
    data: {
      email: run.email,
      password: run.password,
      name: 'E2E',
      last_name: 'Dev',
      tax_id: taxId(),
    },
  });
  expect(registered.status(), await registered.text()).toBe(201);
  run.customerId = ((await registered.json()) as { customer_id: number }).customer_id;
  run.customerToken = await login(request, run.email, run.password);
  run.shipments = [];
  save();

  // The address: the customer's own form when the API has it (#516),
  // otherwise administration fills it in, as it does for a phone customer.
  const address = { address: 'Calle Gran Vía 1', postal_code: '28013', city: 'Madrid' };
  const own = await request.put(`${API}/account/address`, {
    headers: bearer(run.customerToken),
    data: address,
  });
  if (!own.ok()) {
    const current = await request.get(`${API}/customers/${run.customerId}`, {
      headers: bearer(run.adminToken),
    });
    expect(current.status()).toBe(200);
    const customer = (await current.json()) as Record<string, unknown>;
    const fields = ['type', 'tax_id', 'name', 'email', 'phone', 'latitude', 'longitude'];
    const body: Record<string, unknown> = { ...address, latitude: 40.4199, longitude: -3.7016 };
    for (const field of fields) body[field] ??= customer[field];
    body['billing_mode'] = customer['billing_mode'];
    body['billing_day'] = customer['billing_day'];
    body['max_installments'] = customer['max_installments'];
    const patched = await request.patch(`${API}/customers/${run.customerId}`, {
      headers: bearer(run.adminToken),
      data: body,
    });
    expect(patched.status(), await patched.text()).toBe(200);
  }

  await page.goto('login');
  await page.getByLabel('Email').fill(run.email);
  await page.getByLabel('Password').fill(run.password);
  await page.getByRole('button', { name: 'Log in' }).click();
  await expect(page.getByRole('heading', { name: 'My account' })).toBeVisible();
});

test('marketplace purchase: the cart becomes an order and its payment reaches Redsys', async ({
  page,
}) => {
  const products = await page.request.get(`${API}/store/products`);
  expect(products.status()).toBe(200);
  const product = ((await products.json()) as { id: number; in_stock: boolean }[]).find(
    (p) => p.in_stock,
  );
  expect(product, 'a product in stock').toBeDefined();

  await page.goto('login');
  await page.getByLabel('Email').fill(run.email);
  await page.getByLabel('Password').fill(run.password);
  await page.getByRole('button', { name: 'Log in' }).click();
  await expect(page.getByRole('heading', { name: 'My account' })).toBeVisible();

  await page.goto(`store/products/${product!.id}`);
  await page.getByRole('button', { name: 'Add to cart' }).click();
  await page.goto('store/cart');
  const placed = page.waitForResponse(
    (r) => r.url().endsWith('/api/v1/store/orders') && r.request().method() === 'POST',
  );
  await page.getByRole('button', { name: 'Place order' }).click();
  const response = await placed;
  expect(response.status(), await response.text()).toBe(201);
  const order = (await response.json()) as {
    order: { id: number };
    shipment: { tracking_code: string };
  };
  run.orderId = order.order.id;
  run.shipments.push(order.shipment.tracking_code);
  save();

  // Each order creates its shipment, which anyone can track with its code.
  const tracked = await page.request.get(`${API}/public/tracking/${order.shipment.tracking_code}`);
  expect(tracked.status()).toBe(200);

  const link = await page.request.post(`${API}/store/orders/${run.orderId}/payment-link`, {
    headers: bearer(run.customerToken),
    data: {},
  });
  expect(link.status(), await link.text()).toBe(200);
  await reachesRedsys(page, ((await link.json()) as { url: string }).url);
});

test('prepaid shipment: a quoted parcel is registered and its payment reaches Redsys', async ({
  page,
  request,
}) => {
  const parcel = { type: 'parcel', weight_grams: 1500, length_cm: 30, width_cm: 20, height_cm: 15 };
  const quote = await request.post(`${API}/shipments/prepaid/quote`, {
    headers: bearer(run.customerToken),
    data: parcel,
  });
  expect(quote.status(), await quote.text()).toBe(200);
  expect(((await quote.json()) as { price_cents: number }).price_cents).toBeGreaterThan(0);

  const points = await request.get(`${API}/public/pickup-points`);
  expect(points.status()).toBe(200);
  const point = ((await points.json()) as { id: number }[])[0];
  expect(point, 'an active pickup point').toBeDefined();

  const prepaid = await request.post(`${API}/shipments/prepaid`, {
    headers: bearer(run.customerToken),
    data: {
      ...parcel,
      sender_name: 'E2E Dev',
      sender_address: 'Calle Gran Vía 1, 28013 Madrid',
      recipient_name: 'E2E Recipient',
      recipient_phone: null,
      recipient_email: null,
      recipient_address: 'Calle de Alcalá 50',
      recipient_postal_code: '28014',
      recipient_city: 'Madrid',
      drop_off_point_id: point!.id,
    },
  });
  expect(prepaid.status(), await prepaid.text()).toBe(201);
  const body = (await prepaid.json()) as { tracking_code: string; payment_url: string };
  run.shipments.push(body.tracking_code);
  save();
  await reachesRedsys(page, body.payment_url);
});

test('logistics: a parcel in the warehouse gets a vehicle proposed', async ({ request }) => {
  const code = run.shipments[0];
  expect(code, 'the shipment of the purchase').toBeDefined();
  const id = await shipmentId(request, code);
  // The run does not pay with a card, so logistics moves its own parcel on
  // by hand to the warehouse, as it can for any shipment.
  for (const status of ['paid', 'in_warehouse']) {
    const moved = await request.patch(`${API}/shipments/${id}/status`, {
      headers: bearer(run.adminToken),
      data: { status, comment: 'E2E check on dev (#265)' },
    });
    expect(moved.status(), await moved.text()).toBe(200);
  }

  const scan = await request.post(`${API}/warehouse/scan`, {
    headers: bearer(run.adminToken),
    data: { qr_code: code },
  });
  expect(scan.status(), await scan.text()).toBe(200);
  const proposal = (await scan.json()) as { suggested_vehicle: { id: number } | null };
  expect(proposal.suggested_vehicle, 'a vehicle with a driver for today').not.toBeNull();
});

// Last, and a test rather than afterAll: afterAll also runs when a worker
// stops after a failure, which would cancel the parcels too early.
test('the parcels of the run are cancelled, so nobody delivers them', async ({ request }) => {
  for (const code of run.shipments ?? []) {
    const id = await shipmentId(request, code);
    const cancelled = await request.post(`${API}/shipments/${id}/cancel`, {
      headers: bearer(run.adminToken),
    });
    expect(cancelled.status(), await cancelled.text()).toBe(200);
  }
});
