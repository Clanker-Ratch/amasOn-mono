import { APIRequestContext, expect } from '@playwright/test';
import { spawnSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';

// Shared by the demo-script checks on dev (demo.spec.ts and refusals.spec.ts,
// #265): the environment, logins, throwaway employees and curl for FTPS and
// IMAP. flows.spec.ts predates them and keeps its own helpers.

export const SITE = new URL(process.env['E2E_BASE_URL'] ?? 'https://dev.amas0n.me/en/');
export const API = `${SITE.origin}/api/v1`;
export const FTP_HOST = process.env['E2E_FTP_HOST'] ?? SITE.hostname;
export const MAIL_HOST = process.env['E2E_MAIL_HOST'] ?? 'mail.amas0n.me';
/** Domain of the employees' mailboxes: dev.amas0n.me on dev. */
export const MAIL_DOMAIN = process.env['E2E_MAIL_DOMAIN'] ?? SITE.hostname;
export const ADMIN_EMAIL = process.env['E2E_ADMIN_EMAIL'] ?? '';
export const ADMIN_PASSWORD = process.env['E2E_ADMIN_PASSWORD'] ?? '';

export interface Employee {
  id: number;
  /** User name: the part of the email before the @, used by FTP and IMAP. */
  name: string;
  email: string;
  password: string;
  token: string;
}

export interface AuditEntry {
  action: string;
  entity: string;
  process: string | null;
}

export function bearer(token: string) {
  return { authorization: `Bearer ${token}` };
}

export async function login(request: APIRequestContext, email: string, password: string) {
  const response = await request.post(`${API}/auth/login`, { data: { email, password } });
  expect(response.status(), `login of ${email}`).toBe(200);
  return ((await response.json()) as { access_token: string }).access_token;
}

/** The administrator's token. Without the account a skip would look green. */
export async function adminLogin(request: APIRequestContext) {
  expect(ADMIN_EMAIL && ADMIN_PASSWORD, 'E2E_ADMIN_EMAIL and E2E_ADMIN_PASSWORD').toBeTruthy();
  return login(request, ADMIN_EMAIL, ADMIN_PASSWORD);
}

/**
 * A new employee for one run, named after the spec and the run so that it
 * never collides with the demo accounts. `retire` deactivates it at the end.
 */
export async function employee(
  request: APIRequestContext,
  adminToken: string,
  label: string,
): Promise<Employee> {
  const name = `e2e.${label}.${Date.now()}`;
  const email = `${name}@amason.com`;
  // A real login on dev for the length of the run: never a guessable one.
  const password = `E2e-${randomBytes(12).toString('base64url')}-Aa1`;
  const created = await request.post(`${API}/users`, {
    headers: bearer(adminToken),
    data: { email, name: 'E2E', last_name: label, type: 'employee', password },
  });
  expect(created.status(), await created.text()).toBe(201);
  const id = ((await created.json()) as { id: number }).id;
  return { id, name, email, password, token: await login(request, email, password) };
}

export async function retire(
  request: APIRequestContext,
  adminToken: string,
  people: (Employee | undefined)[],
) {
  for (const person of people) {
    if (person) await request.delete(`${API}/users/${person.id}`, { headers: bearer(adminToken) });
  }
}

/** The person's audit entries of one action, newest first. */
export async function audit(
  request: APIRequestContext,
  adminToken: string,
  person: Employee,
  params: Record<string, string> = {},
): Promise<AuditEntry[]> {
  const response = await request.get(`${API}/audit-log`, {
    headers: bearer(adminToken),
    params: { user: String(person.id), ...params },
  });
  expect(response.status(), await response.text()).toBe(200);
  return (await response.json()) as AuditEntry[];
}

/**
 * Runs curl and returns its exit code. curl is on every runner and speaks
 * FTPS and IMAPS, so no FTP or mail library is needed. Useful codes: 0 done,
 * 21 FTP command refused, 18 or 25 upload refused, 67 login refused.
 */
export function curl(...args: string[]): number {
  const result = spawnSync('curl', ['--silent', '--show-error', '--max-time', '30', ...args], {
    encoding: 'utf8',
  });
  return result.status ?? -1;
}

/** curl over explicit FTPS as the person, or anonymously with `null`. */
export function ftp(person: Employee | null, path: string, ...args: string[]): number {
  const user = person ? `${person.name}:${person.password}` : 'anonymous:e2e@example.com';
  return curl('--ssl-reqd', '--user', user, `ftp://${FTP_HOST}/${path}`, ...args);
}

/** Opens a mailbox over IMAPS with a password, without changing it. */
export function imap(person: Employee, password: string): number {
  return curl(
    '--user',
    `${person.name}@${MAIL_DOMAIN}:${password}`,
    `imaps://${MAIL_HOST}/INBOX`,
    '--request',
    'EXAMINE INBOX',
  );
}
