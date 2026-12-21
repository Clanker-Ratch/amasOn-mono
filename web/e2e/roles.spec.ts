import { expect, json, test } from './fixtures';

const admin = {
  id: 1,
  email: 'admin@example.test',
  name: 'Admin',
  type: 'admin',
  department: null,
  is_department_head: false,
  permissions: [],
  services: [],
};

const original = {
  id: 8,
  name: 'Dispatch viewer',
  description: null,
  department_id: 10,
  permission_ids: [1],
};

for (const width of [375, 1280]) {
  test(`administrator can create and configure a role at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    let roles = [original];
    await page.route('**/api/v1/auth/login', (route) => json(route, { access_token: 'fixture' }));
    await page.route('**/api/v1/auth/me', (route) => json(route, admin));
    await page.route('**/api/v1/alerts*', (route) => json(route, { unread: 0, alerts: [] }));
    await page.route('**/api/v1/departments', (route) =>
      json(route, [
        { id: 10, name: 'Logistics' },
        { id: 20, name: 'Administration' },
      ]),
    );
    await page.route('**/api/v1/permissions', (route) =>
      json(route, [
        { id: 1, code: 'tracking.view', description: 'Read locations', department_id: null },
        { id: 2, code: 'billing.issue', description: 'Issue invoices', department_id: 20 },
      ]),
    );
    await page.route('**/api/v1/roles', (route) => {
      if (route.request().method() === 'POST') {
        const created = { ...route.request().postDataJSON(), id: 9, permission_ids: [] };
        roles = [...roles, created];
        return json(route, created, 201);
      }
      return json(route, roles);
    });
    await page.route('**/api/v1/roles/9/permissions', (route) => {
      const permission_ids = route.request().postDataJSON().permission_ids;
      expect(permission_ids).toEqual([1]);
      return json(route, { ...roles[1], permission_ids });
    });
    await page.goto('/app/roles');
    await page.getByLabel('Email').fill(admin.email);
    await page.getByLabel('Password').fill('fixture password');
    await page.getByRole('button', { name: 'Log in' }).click();
    await expect(page.getByRole('heading', { name: 'Roles' })).toBeVisible();
    await expect(page.getByRole('link', { name: 'Roles' })).toBeVisible();
    await page.getByRole('button', { name: 'New role' }).click();
    await page.getByLabel('Name', { exact: true }).fill('Custom role');
    await page.getByRole('combobox', { name: 'Department', exact: true }).selectOption('10');
    await page.getByRole('button', { name: 'Create role' }).click();
    await expect(page.getByRole('heading', { name: 'Permissions for Custom role' })).toBeVisible();
    await expect(page.getByText('billing.issue')).toHaveCount(0);
    await page.getByRole('checkbox', { name: /tracking.view/ }).check();
    await page.getByRole('button', { name: 'Save permissions' }).click();
    await expect(page.getByRole('status')).toContainText('Permissions saved');
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      width,
    );
  });
}
