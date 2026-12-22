import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { AuthService } from '../auth.service';
import { FakeAuthService } from '../fake-auth.service';
import { Login } from './login';

describe('Login', () => {
  async function render(returnUrl?: string) {
    sessionStorage.clear();
    await TestBed.configureTestingModule({
      imports: [Login],
      providers: [provideRouter([]), { provide: AuthService, useClass: FakeAuthService }],
    }).compileComponents();
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigateByUrl').mockResolvedValue(true);
    const fixture = TestBed.createComponent(Login);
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

  it('logs in and opens the page that was asked for', async () => {
    const { element, fixture, navigate } = await render('/app/mail');
    fill(element, 'email', 'sales@amason.com');
    fill(element, 'password', 'secret');

    await submit(fixture, element);

    expect(TestBed.inject(AuthService).user()?.email).toBe('sales@amason.com');
    expect(navigate).toHaveBeenCalledWith('/app/mail');
  });

  it('opens the page a customer was sent from', async () => {
    const { element, fixture, navigate } = await render('/send');
    fill(element, 'email', 'sales@amason.com');
    fill(element, 'password', 'secret');

    await submit(fixture, element);

    expect(navigate).toHaveBeenCalledWith('/send');
  });

  it('never redirects outside the management web', async () => {
    const { element, fixture, navigate } = await render('https://evil.example');
    fill(element, 'email', 'sales@amason.com');
    fill(element, 'password', 'secret');

    await submit(fixture, element);

    expect(navigate).toHaveBeenCalledWith('/app');
  });

  it.each([
    ['delivery@amason.com', '/driver'],
    ['logistics@amason.com', '/app/shipments'],
    ['sales@amason.com', '/app'],
  ])('without a returnUrl, %s opens %s', async (email, area) => {
    const { element, fixture, navigate } = await render();
    fill(element, 'email', email);
    fill(element, 'password', 'secret');

    await submit(fixture, element);

    expect(navigate).toHaveBeenCalledWith(area);
  });

  it('opens the home area when the returnUrl is not allowed', async () => {
    const { element, fixture, navigate } = await render('https://evil.example');
    fill(element, 'email', 'logistics@amason.com');
    fill(element, 'password', 'secret');

    await submit(fixture, element);

    expect(navigate).toHaveBeenCalledWith('/app/shipments');
  });

  it('goes back to the driver app for a driver', async () => {
    const { element, fixture, navigate } = await render('/driver');
    fill(element, 'email', 'delivery@amason.com');
    fill(element, 'password', 'secret');

    await submit(fixture, element);

    expect(navigate).toHaveBeenCalledWith('/driver');
  });

  it.each(['/driver', '/pickup-point', '/seller'])(
    'ignores %s, left by another account, when this one cannot open it',
    async (returnUrl) => {
      const { element, fixture, navigate } = await render(returnUrl);
      fill(element, 'email', 'sales@amason.com');
      fill(element, 'password', 'secret');

      await submit(fixture, element);

      expect(navigate).toHaveBeenCalledWith('/app');
    },
  );

  it.each(['/customer', '/send/ABC123', '/collaborate'])('goes back to %s', async (returnUrl) => {
    const { element, fixture, navigate } = await render(returnUrl);
    fill(element, 'email', 'sales@amason.com');
    fill(element, 'password', 'secret');

    await submit(fixture, element);

    expect(navigate).toHaveBeenCalledWith(returnUrl);
  });

  it.each(['//evil.example/driver', '/driverx', '/preview/driver'])(
    'does not treat %s as the driver app',
    async (returnUrl) => {
      const { element, fixture, navigate } = await render(returnUrl);
      fill(element, 'email', 'sales@amason.com');
      fill(element, 'password', 'secret');

      await submit(fixture, element);

      expect(navigate).toHaveBeenCalledWith('/app');
    },
  );

  it('shows an error for a wrong email or password', async () => {
    const { element, fixture, navigate } = await render();
    fill(element, 'email', 'nobody@amason.com');
    fill(element, 'password', 'secret');

    await submit(fixture, element);

    expect(element.querySelector('[role="alert"]')?.textContent).toContain(
      'Wrong user name, email or password',
    );
    expect(navigate).not.toHaveBeenCalled();
  });
});
