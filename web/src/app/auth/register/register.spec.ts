import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { ApiError } from '../../api/api-error';
import { AuthService } from '../auth.service';
import { FakeAuthService } from '../fake-auth.service';
import { Register } from './register';

describe('Register', () => {
  async function render(returnUrl?: string) {
    sessionStorage.clear();
    await TestBed.configureTestingModule({
      imports: [Register],
      providers: [provideRouter([]), { provide: AuthService, useClass: FakeAuthService }],
    }).compileComponents();
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigateByUrl').mockResolvedValue(true);
    const fixture = TestBed.createComponent(Register);
    fixture.componentRef.setInput('returnUrl', returnUrl);
    await fixture.whenStable();
    return { element: fixture.nativeElement as HTMLElement, fixture, navigate };
  }

  function fill(element: HTMLElement, name: string, value: string) {
    const input = element.querySelector<HTMLInputElement>(`[formcontrolname="${name}"]`)!;
    input.value = value;
    input.dispatchEvent(new Event('input'));
  }

  async function submit(fixture: { whenStable(): Promise<unknown> }, element: HTMLElement) {
    element.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    await fixture.whenStable();
  }

  function fillValid(element: HTMLElement) {
    fill(element, 'name', 'Ana');
    fill(element, 'tax_id', 'B12345678');
    fill(element, 'email', 'ana@example.com');
    fill(element, 'password', 'a-long-password');
  }

  it('creates the account, logs in and opens the customer area', async () => {
    const { element, fixture, navigate } = await render();
    fillValid(element);

    await submit(fixture, element);

    expect(TestBed.inject(AuthService).user()?.type).toBe('customer');
    expect(navigate).toHaveBeenCalledWith('/account');
  });

  it('goes back to the page that asked for the account', async () => {
    const { element, fixture, navigate } = await render('/send');
    fillValid(element);

    await submit(fixture, element);

    expect(navigate).toHaveBeenCalledWith('/send');
  });

  it('does not send a password shorter than 10 characters', async () => {
    const { element, fixture, navigate } = await render();
    fillValid(element);
    fill(element, 'password', 'short');
    const register = vi.spyOn(TestBed.inject(AuthService), 'register');

    await submit(fixture, element);

    expect(register).not.toHaveBeenCalled();
    expect(navigate).not.toHaveBeenCalled();
    expect(element.querySelector('[role="alert"]')).not.toBeNull();
  });

  it('says so when the account already exists', async () => {
    const { element, fixture } = await render();
    fillValid(element);
    vi.spyOn(TestBed.inject(AuthService), 'register').mockRejectedValue(
      new ApiError(409, 'ACCOUNT_ALREADY_EXISTS', 'An account with these details already exists'),
    );

    await submit(fixture, element);

    expect(element.querySelector('[role="alert"]')?.textContent).toContain('already exists');
  });
});
