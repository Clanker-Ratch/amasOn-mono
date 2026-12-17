import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { AuthService } from '../auth/auth.service';
import { FakeAdminAuthService, FakeAuthService } from '../auth/fake-auth.service';
import { AlertsService } from './alerts/alerts.service';
import { FakeAlertsService } from './alerts/fake-alerts.service';
import { ManagementLayout } from './management-layout';

describe('ManagementLayout', () => {
  async function render(email: string) {
    sessionStorage.clear();
    await TestBed.configureTestingModule({
      imports: [ManagementLayout],
      providers: [
        provideRouter([]),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: AlertsService, useClass: FakeAlertsService },
      ],
    }).compileComponents();
    await TestBed.inject(AuthService).login(email, 'secret');
    const fixture = TestBed.createComponent(ManagementLayout);
    await fixture.whenStable();
    return { element: fixture.nativeElement as HTMLElement, fixture };
  }

  function menu(element: HTMLElement): string[] {
    return Array.from(element.querySelectorAll('nav a')).map((link) => link.textContent!.trim());
  }

  it('shows only the sections of the user permissions', async () => {
    const { element } = await render('accounting@amason.com');

    // Mail and documents are open to every employee (permission catalogue).
    expect(menu(element)).toEqual(['Home', 'Mail', 'Documents']);
  });

  it('shows more sections to a user with more permissions', async () => {
    const { element } = await render('logistics@amason.com');

    expect(menu(element)).toEqual([
      'Home',
      'Mail',
      'Live map',
      'Shipments',
      'Routes',
      'Collaborators',
      'Documents',
      'Fleet',
    ]);
  });

  it('hides the audit log from a head of department, who still sees users', async () => {
    const { element } = await render('administration@amason.com');

    expect(menu(element)).toContain('Users');
    expect(menu(element)).not.toContain('Audit log');
  });

  it('shows the audit log to the administrator', async () => {
    await TestBed.configureTestingModule({
      imports: [ManagementLayout],
      providers: [
        provideRouter([]),
        { provide: AuthService, useClass: FakeAdminAuthService },
        { provide: AlertsService, useClass: FakeAlertsService },
      ],
    }).compileComponents();
    const fixture = TestBed.createComponent(ManagementLayout);
    await fixture.whenStable();

    expect(menu(fixture.nativeElement)).toContain('Audit log');
  });

  it('shows the alerts bell in the header', async () => {
    const { element } = await render('logistics@amason.com');

    expect(element.querySelector('.topbar app-notification-bell')).not.toBeNull();
  });

  it('logs out and goes to the login page', async () => {
    const { element, fixture } = await render('sales@amason.com');
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigateByUrl').mockResolvedValue(true);

    element.querySelector<HTMLButtonElement>('.account > button')!.click();
    await fixture.whenStable();

    expect(TestBed.inject(AuthService).user()).toBeNull();
    expect(navigate).toHaveBeenCalledWith('/login');
  });
});
