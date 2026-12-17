import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { AuthService } from '../auth/auth.service';
import { FakeAuthService } from '../auth/fake-auth.service';
import { ManagementLayout } from './management-layout';

describe('ManagementLayout', () => {
  async function render(email: string) {
    sessionStorage.clear();
    await TestBed.configureTestingModule({
      imports: [ManagementLayout],
      providers: [provideRouter([]), { provide: AuthService, useClass: FakeAuthService }],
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

  it('shows the audit log only to a head of department', async () => {
    const { element } = await render('administration@amason.com');

    expect(menu(element)).toContain('Audit log');
  });

  it('logs out and goes to the login page', async () => {
    const { element, fixture } = await render('sales@amason.com');
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigateByUrl').mockResolvedValue(true);

    element.querySelector<HTMLButtonElement>('.account button')!.click();
    await fixture.whenStable();

    expect(TestBed.inject(AuthService).user()).toBeNull();
    expect(navigate).toHaveBeenCalledWith('/login');
  });
});
