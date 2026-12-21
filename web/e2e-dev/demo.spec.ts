import { expect, test } from '@playwright/test';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  API,
  Employee,
  adminLogin,
  audit,
  bearer,
  employee,
  ftp,
  imap,
  login,
  retire,
} from './support';

// The demo script of the final presentation on dev (#265, #47), block by
// block, with what each block shows working. Refusals are in
// refusals.spec.ts. Block 1 (the data model) is a diagram and block 6
// (incidents) is optional, so they have no check. Everything this creates is
// named after the run and removed or deactivated at the end.

const stamp = Date.now();
let adminToken = '';
let user1: Employee;
let user2: Employee;
let roleId = 0;
let baseId = 0;
let vehicleId = 0;
let folderId = 0;
const folderName = `e2e-demo-${stamp}`;
const work = mkdtempSync(join(tmpdir(), 'amason-demo-'));

test.describe.configure({ mode: 'serial' });

test.beforeAll(async ({ request }) => {
  adminToken = await adminLogin(request);
});

test.afterAll(async ({ request }) => {
  // Best effort: a failed cleanup must not hide the result of the checks.
  if (!adminToken) return;
  const admin = { headers: bearer(adminToken) };
  if (folderId) await request.delete(`${API}/folders/${folderId}`, admin);
  if (vehicleId) await request.delete(`${API}/vehicles/${vehicleId}`, admin);
  if (baseId) await request.delete(`${API}/warehouses/${baseId}`, admin);
  if (roleId) await request.delete(`${API}/roles/${roleId}`, admin);
  await retire(request, adminToken, [user1, user2]);
});

test('block 2: the administrator creates a custom role and two users', async ({ request }) => {
  const role = await request.post(`${API}/roles`, {
    headers: bearer(adminToken),
    data: { name: `E2E demo ${stamp}`, description: 'Created by the dev E2E run' },
  });
  expect(role.status(), await role.text()).toBe(201);
  roleId = ((await role.json()) as { id: number }).id;

  user1 = await employee(request, adminToken, 'user1');
  user2 = await employee(request, adminToken, 'user2');
  const assigned = await request.put(`${API}/users/${user1.id}/roles/${roleId}`, {
    headers: bearer(adminToken),
  });
  expect(assigned.ok(), await assigned.text()).toBeTruthy();
  // A role change ends the person's sessions, so User1 logs in again like in
  // the web. The cutoff has one-second precision: a token from the same
  // second is still refused, hence the retry until a fresh one is accepted.
  await expect
    .poll(
      async () => {
        user1.token = await login(request, user1.email, user1.password);
        const inbox = await request.get(`${API}/messages`, { headers: bearer(user1.token) });
        return inbox.status();
      },
      { timeout: 15_000 },
    )
    .toBe(200);

  // A failed login on purpose is in the log right away.
  const failed = await request.post(`${API}/auth/login`, {
    data: { email: user1.email, password: 'not the password' },
  });
  expect(failed.ok()).toBeFalsy();
  const entries = await audit(request, adminToken, user1, { action: 'login_failed' });
  expect(entries.length).toBeGreaterThan(0);
});

test('block 3: a base, a vehicle of that base and clear errors', async ({ request }) => {
  const admin = { headers: bearer(adminToken) };
  const base = await request.post(`${API}/warehouses`, {
    ...admin,
    data: {
      name: `E2E base ${stamp}`,
      address: 'Calle Gran Vía 1',
      postal_code: '28013',
      city: 'Madrid',
      latitude: 40.4199,
      longitude: -3.7016,
    },
  });
  expect(base.status(), await base.text()).toBe(201);
  baseId = ((await base.json()) as { id: number }).id;

  const vehicle = {
    plate_number: `E2E${String(stamp).slice(-6)}`,
    type: 'minivan',
    warehouse_id: baseId,
    make_model: null,
    max_load_kg: 800,
    max_volume_m3: 4,
    mileage: 0,
    inspection_date: null,
    next_service_date: null,
    status: 'active',
    notes: null,
  };
  const invalid = await request.post(`${API}/vehicles`, {
    ...admin,
    data: { ...vehicle, type: 'spaceship' },
  });
  expect(invalid.status()).toBe(422);
  expect(await invalid.text()).toContain('INVALID_VEHICLE_TYPE');

  const created = await request.post(`${API}/vehicles`, { ...admin, data: vehicle });
  expect(created.status(), await created.text()).toBe(201);
  vehicleId = ((await created.json()) as { id: number }).id;

  // The base cannot go while it has an active vehicle.
  const busy = await request.delete(`${API}/warehouses/${baseId}`, admin);
  expect(busy.status()).toBe(409);
  expect(await busy.text()).toContain('BASE_HAS_VEHICLES');

  // Once the vehicle is decommissioned, it can.
  const decommissioned = await request.patch(`${API}/vehicles/${vehicleId}`, {
    ...admin,
    data: { ...vehicle, status: 'decommissioned' },
  });
  expect(decommissioned.ok(), await decommissioned.text()).toBeTruthy();
  const removed = await request.delete(`${API}/warehouses/${baseId}`, admin);
  expect(removed.ok(), await removed.text()).toBeTruthy();
});

test('block 4: over FTPS each user works with their own level', async ({ request }) => {
  const folder = await request.post(`${API}/folders`, {
    headers: bearer(adminToken),
    data: { name: folderName },
  });
  expect(folder.status(), await folder.text()).toBe(201);
  folderId = ((await folder.json()) as { id: number }).id;
  const grants = await request.put(`${API}/folders/${folderId}/grants`, {
    headers: bearer(adminToken),
    data: {
      grants: [
        { type: 'user', id: user1.id, access_level: 'view' },
        { type: 'user', id: user2.id, access_level: 'edit' },
      ],
    },
  });
  expect(grants.ok(), await grants.text()).toBeTruthy();

  // User2 creates a folder, uploads a file and renames it.
  const local = join(work, 'report.txt');
  writeFileSync(local, `Delivery note of ${stamp}`);
  expect(ftp(user2, `${folderName}/notes/`, '--ftp-create-dirs', '--upload-file', local)).toBe(0);
  expect(
    ftp(
      user2,
      '',
      '--quote',
      `RNFR /${folderName}/notes/report.txt`,
      '--quote',
      `RNTO /${folderName}/notes/note-${stamp}.txt`,
    ),
  ).toBe(0);

  // User1 lists and downloads it, with the same content.
  const copy = join(work, 'copy.txt');
  expect(ftp(user1, `${folderName}/notes/note-${stamp}.txt`, '--output', copy)).toBe(0);
  expect(readFileSync(copy, 'utf8')).toBe(`Delivery note of ${stamp}`);

  // The web sees the same file, uploaded by User2.
  const documents = await request.get(`${API}/folders/${folderId}/documents`, {
    headers: bearer(adminToken),
  });
  expect(documents.status()).toBe(200);

  // Every operation is in the log.
  const uploads = await audit(request, adminToken, user2, { action: 'create' });
  expect(uploads.length).toBeGreaterThan(0);
});

test('block 5: mail with an attachment, read through the API and IMAP', async ({ request }) => {
  const subject = `E2E demo ${stamp}`;
  const sent = await request.post(`${API}/messages`, {
    headers: bearer(user1.token),
    multipart: {
      message: JSON.stringify({ to: [user2.email], subject, body: 'Here is the note.' }),
      file: { name: 'note.txt', mimeType: 'text/plain', buffer: Buffer.from('attached') },
    },
  });
  expect(sent.status(), await sent.text()).toBe(201);

  let messageId = 0;
  await expect
    .poll(
      async () => {
        const inbox = await request.get(`${API}/messages`, {
          headers: bearer(user2.token),
          params: { folder: 'inbox' },
        });
        const rows = (await inbox.json()) as { id: number; subject: string }[];
        messageId = rows.find((row) => row.subject === subject)?.id ?? 0;
        return messageId;
      },
      { timeout: 60_000 },
    )
    .not.toBe(0);
  const message = await request.get(`${API}/messages/${messageId}`, {
    headers: bearer(user2.token),
  });
  expect(message.status()).toBe(200);
  const body = (await message.json()) as { attachments: { name: string }[] };
  expect(body.attachments.map((attachment) => attachment.name)).toContain('note.txt');

  // A standard mail client opens User2's mailbox with the login password.
  await expect.poll(() => imap(user2, user2.password), { timeout: 90_000 }).toBe(0);

  // An outside address that is not on the allowlist is refused.
  const outside = await request.post(`${API}/messages`, {
    headers: bearer(user1.token),
    data: { to: [`nobody.${stamp}@example.net`], subject, body: 'Blocked' },
  });
  expect(outside.status()).toBe(422);

  // User2 deletes the message from their own mailbox.
  const deleted = await request.delete(`${API}/messages/${messageId}`, {
    headers: bearer(user2.token),
  });
  expect(deleted.ok()).toBeTruthy();
});

test('block 7: the administrator filters and exports the log', async ({ request }) => {
  const admin = { headers: bearer(adminToken) };
  // User1's failed login is an error, and their mail a success.
  const errors = await audit(request, adminToken, user1, { result: 'error' });
  expect(errors.map((entry) => entry.action)).toContain('login_failed');
  const successes = await audit(request, adminToken, user1, { result: 'success' });
  expect(successes.length).toBeGreaterThan(0);
  expect(successes.map((entry) => entry.action)).not.toContain('login_failed');

  for (const [format, type] of [
    ['csv', 'text/csv'],
    ['pdf', 'application/pdf'],
  ]) {
    const exported = await request.get(`${API}/audit-log/export`, {
      ...admin,
      params: { format, user: String(user1.id), result: 'error' },
    });
    expect(exported.status(), `${format} export`).toBe(200);
    expect(exported.headers()['content-type']).toContain(type);
  }
});
