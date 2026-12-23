import { TestBed } from '@angular/core/testing';
import { Component } from '@angular/core';
import { Router, provideRouter } from '@angular/router';
import { AuthService } from '../auth/auth.service';
import { FakeAdminAuthService, FakeAuthService } from '../auth/fake-auth.service';
import { AlertsService } from './alerts/alerts.service';
import { FakeAlertsService } from './alerts/fake-alerts.service';
import { ManagementLayout } from './management-layout';
import { SECTIONS } from './sections';

@Component({ template: '' })
class Blank {}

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
    return Array.from(element.querySelectorAll('nav.sections a')).map((link) =>
      link.textContent!.trim(),
    );
  }

  it('shows only the sections of the user permissions', async () => {
    const { element } = await render('accounting@amason.com');

    // Mail and documents are open to every employee (permission catalogue).
    expect(menu(element)).toEqual(['Home', 'Mail', 'Documents']);
  });

  it('shows more sections to a user with more permissions', async () => {
    const { element } = await render('logistics@amason.com');

    expect(menu(element)).toEqual(['Home', 'Mail', 'Documents', 'Logistics']);
  });

  it('hides the audit log from a head of department, who still sees users', async () => {
    const { element } = await render('administration@amason.com');

    expect(menu(element)).toContain('Administration');
    expect(menu(element)).not.toContain('Log');
  });

  it('shows the five entries to the administrator', async () => {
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

    const roleSection = SECTIONS.find((section) => section.path === 'roles')!;
    expect(TestBed.inject(AuthService).allowsAny(roleSection.access)).toBe(true);
    expect(menu(fixture.nativeElement)).toEqual([
      'Home',
      'Mail',
      'Documents',
      'Logistics',
      'Administration',
    ]);
  });

  it('only lets administrators open the roles section', async () => {
    const roleSection = SECTIONS.find((section) => section.path === 'roles')!;
    await render('administration@amason.com');
    const auth = TestBed.inject(AuthService);
    expect(auth.allowsAny(roleSection.access)).toBe(false);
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

  describe('tabs', () => {
    async function open(email: string, url: string) {
      sessionStorage.clear();
      await TestBed.configureTestingModule({
        imports: [ManagementLayout],
        providers: [
          provideRouter([
            {
              path: 'app',
              children: SECTIONS.map((section) => ({ path: section.path, component: Blank })),
            },
          ]),
          { provide: AuthService, useClass: FakeAuthService },
          { provide: AlertsService, useClass: FakeAlertsService },
        ],
      }).compileComponents();
      await TestBed.inject(AuthService).login(email, 'secret');
      const fixture = TestBed.createComponent(ManagementLayout);
      await TestBed.inject(Router).navigateByUrl(url);
      await fixture.whenStable();
      fixture.detectChanges();
      return fixture.nativeElement as HTMLElement;
    }

    function tabs(element: HTMLElement): string[] {
      return Array.from(element.querySelectorAll('nav.tabs a')).map((link) =>
        link.textContent!.trim(),
      );
    }

    it('shows the tabs of the area of the current page and marks the area', async () => {
      const element = await open('logistics@amason.com', '/app/routes');

      expect(tabs(element)).toEqual(['Shipments', 'Routes', 'Map', 'Drivers and points']);
      expect(element.querySelector('nav.tabs a.active')!.textContent!.trim()).toBe('Routes');
      expect(element.querySelector('nav.sections a.active')!.textContent!.trim()).toBe('Logistics');
    });

    it('opens an area on its first tab the user may open', async () => {
      const element = await open('administration@amason.com', '/app');

      const link = Array.from(element.querySelectorAll<HTMLAnchorElement>('nav.sections a')).find(
        (candidate) => candidate.textContent!.trim() === 'Administration',
      )!;
      expect(link.getAttribute('href')).toBe('/app/billing');
    });

    it('shows only the tabs of the user permissions', async () => {
      const element = await open('administration@amason.com', '/app/users');

      expect(tabs(element)).toEqual(['Invoices', 'Invoice list', 'Sellers', 'Payouts', 'Users']);
      expect(tabs(element)).not.toContain('Roles');
    });

    it('shows no tabs outside an area', async () => {
      const element = await open('logistics@amason.com', '/app/mail');

      expect(element.querySelector('nav.tabs')).toBeNull();
    });

    it('keeps the customers out of the menu', async () => {
      const element = await open('administration@amason.com', '/app/customers');

      expect(element.textContent).not.toContain('Customers');
    });
  });
});
