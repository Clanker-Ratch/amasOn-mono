import { TestBed } from '@angular/core/testing';
import { Router, provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { FakeMailService } from './fake-mail.service';
import { FakeTrustedContactsService } from './fake-trusted-contacts.service';
import { MailService } from './mail.service';
import { TrustedContactsService } from './trusted-contacts.service';

describe('External mail pages', () => {
  let harness: RouterTestingHarness;

  beforeEach(async () => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: MailService, useClass: FakeMailService },
        { provide: TrustedContactsService, useClass: FakeTrustedContactsService },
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

  it('offers only approved contacts', async () => {
    const page = await openAs('sales@amason.com', '/app/mail/new-external');
    const offered = Array.from(page.querySelectorAll('.colleagues label')).map(
      (label) => label.textContent,
    );

    expect(offered.join()).toContain('orders@ferreteria-lopez.es');
    expect(offered.join()).toContain('sales@cartonajes-sur.es');
    expect(offered.join()).not.toContain('admin@bodegas-jerez.es');
    expect(offered.join()).not.toContain('unknown-shop');
  });

  it.each([
    ['admin@bodegas-jerez.es', 'waiting for a manager'],
    ['offers@unknown-shop.example', 'rejected it'],
    ['someone@example.com', 'Ask a manager'],
  ])('warns that %s is not approved', async (address, reason) => {
    const page = await openAs('sales@amason.com', '/app/mail/new-external');

    await search(page, address);

    const warning = page.querySelector('.warning')!.textContent!;
    expect(warning).toContain(`${address} is not an approved contact`);
    expect(warning).toContain(reason);
  });

  it('sends to a picked contact and goes back to the inbox', async () => {
    const page = await openAs('sales@amason.com', '/app/mail/new-external');
    await search(page, 'Ferretería');
    page.querySelector<HTMLInputElement>('.colleagues input')!.click();
    type(page, 'input[formControlName=subject]', 'Your order');
    type(page, 'textarea', 'It leaves today.');
    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();

    await vi.waitFor(() => expect(TestBed.inject(Router).url).toBe('/app/mail?sent=1'));
  });

  it('lets the manager approve a request, which then appears to employees', async () => {
    let page = await openAs('administration@amason.com', '/app/mail');
    expect(page.querySelector('a[href="/app/mail/contacts"]')).not.toBeNull();

    page = await openAs('administration@amason.com', '/app/mail/contacts');
    const request = Array.from(page.querySelectorAll('[aria-label="Pending requests"] li')).find(
      (item) => item.textContent!.includes('admin@bodegas-jerez.es'),
    )!;
    request.querySelector<HTMLButtonElement>('button')!.click();
    await vi.waitFor(() =>
      expect(page.querySelector('[aria-label="Pending requests"]')!.textContent).not.toContain(
        'bodegas-jerez',
      ),
    );

    page = await openAs('sales@amason.com', '/app/mail/new-external');
    expect(page.querySelector('.colleagues')!.textContent).toContain('admin@bodegas-jerez.es');
  });

  it('keeps the contact requests away from other employees', async () => {
    const page = await openAs('sales@amason.com', '/app/mail');
    expect(page.querySelector('a[href="/app/mail/contacts"]')).toBeNull();

    await harness.navigateByUrl('/app/mail/contacts');
    expect(TestBed.inject(Router).url).toBe('/app');
  });
});

function type(page: HTMLElement, selector: string, value: string): void {
  const field = page.querySelector<HTMLInputElement | HTMLTextAreaElement>(selector)!;
  field.value = value;
  field.dispatchEvent(new Event('input'));
}
