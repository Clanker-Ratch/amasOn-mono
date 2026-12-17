import { TestBed } from '@angular/core/testing';
import { Router, provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { FakeMailService } from './fake-mail.service';
import { MailService } from './mail.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';

describe('External mail pages', () => {
  let harness: RouterTestingHarness;

  beforeEach(async () => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: MailService, useClass: FakeMailService },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function openAs(email: string, url: string): Promise<HTMLElement> {
    await TestBed.inject(AuthService).logout();
    await harness.navigateByUrl('/login');
    await TestBed.inject(AuthService).login(email, 'secret');
    await harness.navigateByUrl(url);
    return settle();
  }

  async function settle(): Promise<HTMLElement> {
    await vi.waitFor(() => {
      expect(harness.routeNativeElement?.textContent).not.toMatch(/Loading/);
    });
    await harness.fixture.whenStable();
    return harness.routeNativeElement!;
  }

  function search(page: HTMLElement, text: string): Promise<void> {
    type(page, 'input[type=search]', text);
    return harness.fixture.whenStable();
  }

  async function add(page: HTMLElement, address: string): Promise<void> {
    await search(page, address);
    page.querySelector<HTMLButtonElement>('fieldset button.secondary')!.click();
    await harness.fixture.whenStable();
  }

  async function sendTo(page: HTMLElement, address: string): Promise<void> {
    await add(page, address);
    type(page, 'input[formControlName=subject]', 'Your route');
    type(page, 'textarea', 'It starts at 8.');
    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();
  }

  it('sends to a registered collaborator and goes back to the inbox', async () => {
    const page = await openAs('sales@amason.com', '/app/mail/new-external');

    await sendTo(page, 'Driver@Transportes-Ruiz.es');

    await vi.waitFor(() => expect(TestBed.inject(Router).url).toBe('/app/mail?sent=1'));
  });

  it('sends attachments to a collaborator', async () => {
    const send = vi.spyOn(TestBed.inject(MailService), 'sendExternal');
    const page = await openAs('sales@amason.com', '/app/mail/new-external');
    const input = page.querySelector<HTMLInputElement>('input[type=file]')!;
    const file = new File(['%PDF'], 'route.pdf', { type: 'application/pdf' });
    Object.defineProperty(input, 'files', { value: [file] });
    input.dispatchEvent(new Event('change'));
    await harness.fixture.whenStable();

    await sendTo(page, 'driver@transportes-ruiz.es');

    await vi.waitFor(() => expect(TestBed.inject(Router).url).toBe('/app/mail?sent=1'));
    expect(send.mock.calls[0][0].attachments).toEqual([file]);
  });

  it('says why an address that is not a collaborator was refused', async () => {
    const page = await openAs('sales@amason.com', '/app/mail/new-external');

    await sendTo(page, 'someone@example.com');

    await vi.waitFor(() =>
      expect(page.querySelector('.warning')?.textContent).toContain(
        'Only registered collaborators can receive external email',
      ),
    );
    expect(page.querySelector('.warning')!.textContent).toContain('someone@example.com');
    expect(TestBed.inject(Router).url).toBe('/app/mail/new-external');
  });

  it('sends colleagues to the internal compose page', async () => {
    const page = await openAs('sales@amason.com', '/app/mail/new-external');

    await search(page, 'logistics@amason.com');

    expect(page.querySelector('fieldset button.secondary')).toBeNull();
    expect(page.querySelector('a[href="/app/mail/new"]')).not.toBeNull();
  });

  it('has no contact requests page', async () => {
    const page = await openAs('administration@amason.com', '/app/mail');
    expect(page.textContent).not.toContain('Contact requests');
  });
});

function type(page: HTMLElement, selector: string, value: string): void {
  const field = page.querySelector<HTMLInputElement | HTMLTextAreaElement>(selector)!;
  field.value = value;
  field.dispatchEvent(new Event('input'));
}
