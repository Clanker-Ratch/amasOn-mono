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

describe('Mail pages', () => {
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

  /** Logs in as someone else, going through the login page as the app does. */
  async function openAs(email: string, url: string) {
    await TestBed.inject(AuthService).logout();
    await harness.navigateByUrl('/login');
    await TestBed.inject(AuthService).login(email, 'secret');
    await harness.navigateByUrl(url);
    return settle();
  }

  /** Waits for the service promises and the re-render they cause. */
  async function settle(): Promise<HTMLElement> {
    await vi.waitFor(() => {
      expect(harness.routeNativeElement?.textContent).not.toMatch(/Loading/);
    });
    await harness.fixture.whenStable();
    return harness.routeNativeElement!;
  }

  function inboxLink(page: HTMLElement, subject: string): HTMLAnchorElement {
    const link = Array.from(page.querySelectorAll<HTMLAnchorElement>('.inbox a')).find((a) =>
      a.textContent!.includes(subject),
    );
    if (!link) throw new Error(`No message "${subject}" in the inbox`);
    return link;
  }

  it('highlights unread messages and marks one read once it is opened', async () => {
    let page = await openAs('sales@amason.com', '/app/mail');
    const unread = inboxLink(page, 'Welcome');
    expect(unread.classList).toContain('unread');
    expect(unread.textContent).toContain('New');

    unread.click();
    await vi.waitFor(() => expect(TestBed.inject(Router).url).toBe('/app/mail/1'));
    page = await settle();
    expect(page.querySelector('.message-body')!.textContent).toContain('internal messages');

    await harness.navigateByUrl('/app/mail');
    page = await settle();
    expect(inboxLink(page, 'Welcome').classList).not.toContain('unread');
  });

  it('sends a message only to the colleagues picked', async () => {
    const page = await openAs('sales@amason.com', '/app/mail/new');
    const checkbox = (address: string) =>
      Array.from(page.querySelectorAll('.colleagues label'))
        .find((label) => label.textContent!.trim() === address)
        ?.querySelector('input');

    expect(checkbox('sales@amason.com')).toBeUndefined();
    checkbox('logistics@amason.com')!.click();
    type(page, 'input[formControlName=subject]', 'Urgent order');
    type(page, 'textarea', 'It leaves today.');
    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();

    await vi.waitFor(() => expect(TestBed.inject(Router).url).toBe('/app/mail?sent=1'));

    const logistics = await openAs('logistics@amason.com', '/app/mail');
    expect(inboxLink(logistics, 'Urgent order').textContent).toContain('sales@amason.com');

    const accounting = await openAs('accounting@amason.com', '/app/mail');
    expect(accounting.textContent).not.toContain('Urgent order');
  });

  it('does not send a message without recipients', async () => {
    const page = await openAs('sales@amason.com', '/app/mail/new');
    type(page, 'input[formControlName=subject]', 'Hello');
    type(page, 'textarea', 'Anyone?');
    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();
    await harness.fixture.whenStable();

    expect(page.querySelector('[role=alert]')!.textContent).toContain('Pick at least one');
    expect(await TestBed.inject(MailService).inbox()).toHaveLength(1);
  });

  it("does not open another person's message", async () => {
    const page = await openAs('sales@amason.com', '/app/mail/2');

    expect(page.querySelector('[role=alert]')!.textContent).toContain('does not exist');
  });
});

function type(page: HTMLElement, selector: string, value: string): void {
  const field = page.querySelector<HTMLInputElement | HTMLTextAreaElement>(selector)!;
  field.value = value;
  field.dispatchEvent(new Event('input'));
}
