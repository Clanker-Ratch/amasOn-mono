import { SessionUser } from './session-user';

/**
 * The area a user opens after logging in, from the permission codes of the
 * session (ADR 0009, "Redirect by role"). When several match, the driver app
 * wins over the logistics panel, and that over the management web. The
 * administrator holds every code, so it is sent to the management web first.
 * A customer account opens its account area. Department names are not used:
 * the codes are the ones the catalogue fixes.
 * This is only a convenience: the guards and the API still decide.
 */
export function homeUrl(user: SessionUser): string {
  if (user.type === 'customer') return '/account';
  if (user.type === 'admin') return '/app';
  if (user.permissions.includes('routes.drive')) return '/driver';
  if (user.permissions.includes('shipments.manage')) return '/app/shipments';
  return '/app';
}
