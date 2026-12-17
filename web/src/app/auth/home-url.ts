import { SessionUser } from './session-user';

/**
 * The view a user opens after logging in, and the one the installed PWA
 * opens, from the account type, the services of `GET /auth/me` and the
 * permission codes (ADR 0009, "Redirect by role"; PWA-01). When several
 * match, the driver view wins over the pickup point, and that over the
 * logistics panel and the management web. The administrator holds every code,
 * so it is sent to the management web first. An outside account (customer or
 * collaborator) opens the driver, pickup point or seller view it is approved
 * for, or else the customer's account area, or the store for a collaborator
 * that has no service yet. Department names are not used: the codes are the
 * ones the catalogue fixes.
 * This is only a convenience: the guards and the API still decide.
 */
export function homeUrl(user: SessionUser): string {
  if (user.type === 'admin') return '/app';
  const services = user.services ?? [];
  if (services.includes('driver') || user.permissions.includes('routes.drive')) return '/driver';
  if (services.includes('pickup_point')) return '/pickup-point';
  if (services.includes('seller')) return '/seller';
  if (user.type === 'customer') return '/account';
  if (user.type === 'collaborator') return '/store';
  if (user.permissions.includes('shipments.manage')) return '/app/shipments';
  return '/app';
}
