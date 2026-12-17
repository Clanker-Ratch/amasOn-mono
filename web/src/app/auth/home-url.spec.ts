import { homeUrl } from './home-url';
import { SessionUser } from './session-user';

function user(permissions: string[], type: SessionUser['type'] = 'employee'): SessionUser {
  return {
    email: 'someone@amason.com',
    department: null,
    is_department_head: false,
    type,
    permissions,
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

  it('opens the customer area for a customer account', () => {
    expect(homeUrl(user([], 'customer'))).toBe('/customer');
  });
});
