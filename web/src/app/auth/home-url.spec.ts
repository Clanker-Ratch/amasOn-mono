import { canOpen, homeUrl } from './home-url';
import { SessionUser } from './session-user';

function user(
  permissions: string[],
  type: SessionUser['type'] = 'employee',
  services: SessionUser['services'] = [],
): SessionUser {
  return {
    email: 'someone@amason.com',
    department: null,
    is_department_head: false,
    type,
    permissions,
    services,
  };
}

describe('homeUrl', () => {
  it('opens the driver app for a driver', () => {
    expect(homeUrl(user(['routes.drive']))).toBe('/driver');
  });

  it('opens the logistics panel for whoever manages shipments', () => {
    expect(homeUrl(user(['shipments.manage', 'tracking.view']))).toBe('/app/shipments');
  });

  it('prefers the driver app when the user matches several areas', () => {
    expect(homeUrl(user(['shipments.manage', 'routes.drive']))).toBe('/driver');
  });

  it('opens the account area for a customer', () => {
    expect(homeUrl(user([], 'customer'))).toBe('/account');
  });

  it('opens the management web for any other employee', () => {
    expect(homeUrl(user([]))).toBe('/app');
    expect(homeUrl(user(['customers.manage']))).toBe('/app');
  });

  it('opens the management web for the administrator, who holds every code', () => {
    expect(homeUrl(user(['routes.drive', 'shipments.manage'], 'admin'))).toBe('/app');
  });

  it('opens the view of each service an outside account is approved for', () => {
    expect(homeUrl(user([], 'collaborator', ['driver']))).toBe('/driver');
    expect(homeUrl(user([], 'collaborator', ['pickup_point']))).toBe('/pickup-point');
    expect(homeUrl(user([], 'collaborator', ['seller']))).toBe('/seller');
    // Collaborators who applied from their customer account.
    expect(homeUrl(user([], 'customer', ['seller']))).toBe('/seller');
    expect(homeUrl(user([], 'customer', ['pickup_point']))).toBe('/pickup-point');
  });

  it('prefers the driver view, then the pickup point, then the seller panel', () => {
    expect(homeUrl(user([], 'collaborator', ['seller', 'pickup_point', 'driver']))).toBe('/driver');
    expect(homeUrl(user([], 'collaborator', ['seller', 'pickup_point']))).toBe('/pickup-point');
  });

  it('opens the pickup point view for the account of an own point', () => {
    expect(homeUrl(user(['shipments.manage'], 'employee', ['pickup_point']))).toBe('/pickup-point');
  });

  it('opens the store for a collaborator with no service yet', () => {
    expect(homeUrl(user([], 'collaborator'))).toBe('/store');
  });

  it('works with an answer that has no services', () => {
    const { services: _, ...older } = user(['shipments.manage']);
    expect(homeUrl(older)).toBe('/app/shipments');
  });
});

describe('canOpen', () => {
  it('only a customer can return to a private store order receipt', () => {
    expect(canOpen(user([], 'customer'), '/store/orders/8')).toBe(true);
    expect(canOpen(user([], 'employee'), '/store/orders/8')).toBe(false);
    expect(canOpen(user([], 'employee'), '/store/cart')).toBe(true);
  });
  it('lets a driver, a pickup point and a seller open their views only', () => {
    expect(canOpen(user([], 'collaborator', ['driver']), '/driver')).toBe(true);
    expect(canOpen(user([], 'collaborator', ['driver']), '/pickup-point')).toBe(false);
    expect(canOpen(user([], 'collaborator', ['pickup_point']), '/pickup-point')).toBe(true);
    expect(canOpen(user([], 'collaborator', ['seller']), '/seller/products')).toBe(true);
    expect(canOpen(user([], 'customer'), '/driver')).toBe(false);
  });

  it('lets an employee with the driving permission open the driver app', () => {
    expect(canOpen(user(['routes.drive']), '/driver')).toBe(true);
    expect(canOpen(user([]), '/driver')).toBe(false);
  });

  it('keeps the management web for employees and the administrator', () => {
    expect(canOpen(user([], 'admin'), '/app/users')).toBe(true);
    expect(canOpen(user([], 'collaborator', ['driver']), '/app')).toBe(false);
  });

  it('does not restrict other views', () => {
    expect(canOpen(user([], 'customer'), '/send/ABC123')).toBe(true);
  });
});
