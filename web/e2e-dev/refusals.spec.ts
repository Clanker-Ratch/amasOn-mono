import { expect, test } from '@playwright/test';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  API,
  Employee,
  FTP_HOST,
  adminLogin,
  audit,
  bearer,
  curl,
  employee,
  ftp,
  imap,
  retire,
} from './support';

// What must be refused on dev (#265), tried the way a curious employee or an
// outsider would: the API, the FTPS server and the mail server. Each refusal
// the API can attribute to a person must also be a `denied` entry in the
// audit log. Each run creates two employees and a shared drive of its own and
// removes them at the end, so it never depends on the demo accounts.

const stamp = Date.now();
let adminToken = '';
let viewer: Employee;
let editor: Employee;
let folderId = 0;
const folderName = `e2e-refusals-${stamp}`;
const fileName = `editor-${stamp}.txt`;
let fileId = 0;
const work = mkdtempSync(join(tmpdir(), 'amason-refusals-'));

test.describe.configure({ mode: 'serial' });

test.beforeAll(async ({ request }) => {
  adminToken = await adminLogin(request);
  viewer = await employee(request, adminToken, 'viewer');
  editor = await employee(request, adminToken, 'editor');

  // A shared drive where the viewer may only read and the editor may write.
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
        { type: 'user', id: viewer.id, access_level: 'view' },
        { type: 'user', id: editor.id, access_level: 'edit' },
      ],
    },
  });
  expect(grants.ok(), await grants.text()).toBeTruthy();

  // The editor's file, which the viewer will try to remove.
  const uploaded = await request.post(`${API}/documents`, {
    headers: bearer(editor.token),
    multipart: {
      folder_id: String(folderId),
      file: { name: fileName, mimeType: 'text/plain', buffer: Buffer.from('owned by the editor') },
    },
  });
  expect(uploaded.status(), await uploaded.text()).toBe(201);
  fileId = ((await uploaded.json()) as { id: number }).id;
});

test.afterAll(async ({ request }) => {
  // Best effort: a failed cleanup must not hide the result of the checks.
  if (!adminToken) return;
  if (folderId) {
    await request.delete(`${API}/folders/${folderId}`, { headers: bearer(adminToken) });
  }
  await retire(request, adminToken, [viewer, editor]);
});

test('an employee cannot read or export the audit log', async ({ request }) => {
  const list = await request.get(`${API}/audit-log`, { headers: bearer(viewer.token) });
  expect(list.status()).toBe(403);
  const csv = await request.get(`${API}/audit-log/export`, {
    headers: bearer(viewer.token),
    params: { format: 'csv' },
  });
  expect(csv.status()).toBe(403);

  const denied = await audit(request, adminToken, viewer, { action: 'denied' });
  const requests = denied.map((entry) => entry.process ?? '');
  expect(requests).toContain('GET /api/v1/audit-log');
  expect(requests).toContain('GET /api/v1/audit-log/export');
});

test("a read-only employee cannot delete someone else's file", async ({ request }) => {
  const deleted = await request.delete(`${API}/documents/${fileId}`, {
    headers: bearer(viewer.token),
  });
  expect(deleted.status()).toBe(403);

  // The file is still there for its owner.
  const listed = await request.get(`${API}/folders/${folderId}/documents`, {
    headers: bearer(editor.token),
  });
  expect(listed.status()).toBe(200);
  expect(JSON.stringify(await listed.json())).toContain(fileName);

  const denied = await audit(request, adminToken, viewer, { action: 'denied' });
  expect(denied.map((entry) => entry.process)).toContain(`DELETE /api/v1/documents/${fileId}`);
});

test('the FTPS server refuses anonymous and plain-text logins', () => {
  expect(ftp(null, '')).toBe(67);
  // Without TLS the server answers 534 before any password is accepted.
  expect(curl('--user', `${viewer.name}:${viewer.password}`, `ftp://${FTP_HOST}/`)).not.toBe(0);
});

test('over FTPS nobody goes beyond their level', async ({ request }) => {
  // The viewer lists and downloads, but cannot upload or delete.
  expect(ftp(viewer, `${folderName}/`, '--list-only', '--output', join(work, 'list'))).toBe(0);
  expect(ftp(viewer, `${folderName}/${fileName}`, '--output', join(work, 'copy'))).toBe(0);
  const local = join(work, 'upload.txt');
  writeFileSync(local, 'from the viewer');
  // curl ends with 18 or 25 depending on when the 550 arrives, so the check
  // is that it failed and that nothing was stored.
  expect(ftp(viewer, `${folderName}/viewer.txt`, '--upload-file', local)).not.toBe(0);
  const stored = await request.get(`${API}/folders/${folderId}/documents`, {
    headers: bearer(adminToken),
  });
  expect(JSON.stringify(await stored.json())).not.toContain('viewer.txt');
  expect(ftp(viewer, '', '--quote', `DELE /${folderName}/${fileName}`)).toBe(21);

  // The editor cannot delete a file of someone else.
  const administrator = await request.post(`${API}/documents`, {
    headers: bearer(adminToken),
    multipart: {
      folder_id: String(folderId),
      file: { name: `admin-${stamp}.txt`, mimeType: 'text/plain', buffer: Buffer.from('admin') },
    },
  });
  expect(administrator.status(), await administrator.text()).toBe(201);
  expect(ftp(editor, '', '--quote', `DELE /${folderName}/admin-${stamp}.txt`)).toBe(21);

  // The refusals are in the log as file operations (the FTP entries carry
  // no HTTP request).
  for (const person of [viewer, editor]) {
    const denied = await audit(request, adminToken, person, { action: 'denied' });
    expect(
      denied.some((entry) => entry.entity === 'document' && entry.process === null),
      `FTP refusals of ${person.name}`,
    ).toBeTruthy();
  }
});

test("nobody opens another employee's mailbox", async ({ request }) => {
  // Sent by the administrator, so the viewer's own mailbox stays empty:
  // message ids are per mailbox, and none of the viewer's can match.
  const subject = `E2E refusals ${stamp}`;
  const sent = await request.post(`${API}/messages`, {
    headers: bearer(adminToken),
    data: { to: [editor.email], subject, body: 'Private' },
  });
  expect(sent.status(), await sent.text()).toBe(201);

  let messageId = 0;
  await expect
    .poll(
      async () => {
        const inbox = await request.get(`${API}/messages`, {
          headers: bearer(editor.token),
          params: { folder: 'inbox' },
        });
        const rows = (await inbox.json()) as { id: number; subject: string }[];
        messageId = rows.find((row) => row.subject === subject)?.id ?? 0;
        return messageId;
      },
      { timeout: 60_000 },
    )
    .not.toBe(0);

  const read = await request.get(`${API}/messages/${messageId}`, {
    headers: bearer(viewer.token),
  });
  expect(read.status()).toBe(404);
  const removed = await request.delete(`${API}/messages/${messageId}`, {
    headers: bearer(viewer.token),
  });
  expect(removed.status()).toBe(404);

  // Over IMAP the editor's mailbox opens with the editor's password only.
  // The mail server gets the new mailbox within a minute of the user.
  await expect.poll(() => imap(editor, editor.password), { timeout: 90_000 }).toBe(0);
  expect(imap(editor, viewer.password)).toBe(67);
});
