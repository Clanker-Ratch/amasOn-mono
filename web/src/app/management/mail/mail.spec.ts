import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { Router, provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { FakeMailService } from './fake-mail.service';
import { MailService } from './mail.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';

describe('Mail pages', () => {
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

  it('keeps the external and unverified labels on the message detail', async () => {
    vi.spyOn(TestBed.inject(MailService), 'message').mockResolvedValue({
      id: 1,
      from: 'logistics@amason.com',
      to: ['sales@amason.com'],
      subject: 'Unverified sender',
      body: 'Test fixture',
      attachments: [],
      sent_at: '2026-12-17T10:00:00Z',
      inbound_origin: 'unverified_identity',
      read: true,
    });
    const page = await openAs('sales@amason.com', '/app/mail/1');
    expect(page.querySelector('.mail-origin')?.textContent?.trim()).toBe('External');
    expect(page.querySelector('.mail-unverified')?.textContent?.trim()).toBe('Unverified');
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

  it('sends to an address typed by hand when there is no list of colleagues', async () => {
    vi.spyOn(TestBed.inject(MailService), 'colleagues').mockResolvedValue([]);
    const page = await openAs('sales@amason.com', '/app/mail/new');

    type(page, 'input[type=search]', 'Logistics@amason.com ');
    await harness.fixture.whenStable();
    const add = page.querySelector<HTMLButtonElement>('fieldset button')!;
    expect(add.textContent).toContain('Add logistics@amason.com');
    add.click();
    await harness.fixture.whenStable();
    expect(page.querySelector<HTMLInputElement>('.colleagues input')!.checked).toBe(true);
    type(page, 'input[formControlName=subject]', 'Typed');
    type(page, 'textarea', 'By hand.');
    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();
    await vi.waitFor(() => expect(TestBed.inject(Router).url).toBe('/app/mail?sent=1'));

    const logistics = await openAs('logistics@amason.com', '/app/mail');
    expect(inboxLink(logistics, 'Typed')).toBeTruthy();
  });

  it('shows the reason the API gives when sending fails', async () => {
    vi.spyOn(TestBed.inject(MailService), 'send').mockRejectedValue(
      new ApiError(422, 'UNKNOWN_RECIPIENT', 'Unknown recipient: ghost@amason.com'),
    );
    const page = await openAs('sales@amason.com', '/app/mail/new');
    Array.from(page.querySelectorAll('.colleagues label'))
      .find((label) => label.textContent!.trim() === 'logistics@amason.com')!
      .querySelector('input')!
      .click();
    type(page, 'input[formControlName=subject]', 'Hello');
    type(page, 'textarea', 'Hi');
    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();

    await vi.waitFor(() =>
      expect(page.querySelector('[role=alert]')?.textContent).toContain(
        'Unknown recipient: ghost@amason.com',
      ),
    );
  });

  it('sends attachments and lets the recipient download them', async () => {
    const page = await openAs('sales@amason.com', '/app/mail/new');
    pickColleague(page, 'logistics@amason.com');
    await attach(page, [
      new File(['%PDF'], 'label.pdf', { type: 'application/pdf' }),
      new File(['a,b'], 'stock.csv', { type: 'text/csv' }),
    ]);
    page.querySelector<HTMLButtonElement>('button[aria-label="Remove stock.csv"]')!.click();
    await harness.fixture.whenStable();
    expect(page.querySelector('.attachments ul')!.textContent).not.toContain('stock.csv');
    type(page, 'input[formControlName=subject]', 'Label');
    type(page, 'textarea', 'Attached.');
    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();
    await vi.waitFor(() => expect(TestBed.inject(Router).url).toBe('/app/mail?sent=1'));

    const logistics = await openAs('logistics@amason.com', '/app/mail');
    inboxLink(logistics, 'Label').click();
    await vi.waitFor(() => expect(TestBed.inject(Router).url).toMatch(/^\/app\/mail\/\d+$/));
    const message = await settle();
    expect(message.querySelector('.attachments')!.textContent).toContain('label.pdf (4 bytes)');

    const saved = vi.fn();
    vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (
      this: HTMLAnchorElement,
    ) {
      saved(this.download);
    });
    vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:label');
    vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => undefined);
    const download = vi.spyOn(TestBed.inject(MailService), 'downloadAttachment');
    message.querySelector<HTMLButtonElement>('button[aria-label="Download label.pdf"]')!.click();

    await vi.waitFor(() => expect(saved).toHaveBeenCalledWith('label.pdf'));
    expect(await (await download.mock.results[0].value).text()).toBe('%PDF');
  });

  it('does not send files over the size limit and says why', async () => {
    const send = vi.spyOn(TestBed.inject(MailService), 'send');
    const page = await openAs('sales@amason.com', '/app/mail/new');
    pickColleague(page, 'logistics@amason.com');
    const huge = new File(['x'], 'scan.pdf', { type: 'application/pdf' });
    Object.defineProperty(huge, 'size', { value: 11 * 1024 * 1024 });
    await attach(page, [huge]);

    expect(page.querySelector('.attachments [role=alert]')!.textContent).toContain(
      'scan.pdf is larger than 10 MB',
    );
    type(page, 'input[formControlName=subject]', 'Scan');
    type(page, 'textarea', 'Too big.');
    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();
    await harness.fixture.whenStable();
    expect(send).not.toHaveBeenCalled();
  });

  it('shows the reason the API gives when it refuses an attachment', async () => {
    vi.spyOn(TestBed.inject(MailService), 'send').mockRejectedValue(
      new ApiError(413, 'ATTACHMENTS_TOO_LARGE', 'The attachments add up to more than 15 MiB'),
    );
    const page = await openAs('sales@amason.com', '/app/mail/new');
    pickColleague(page, 'logistics@amason.com');
    await attach(page, [new File(['hi'], 'note.txt', { type: 'text/plain' })]);
    type(page, 'input[formControlName=subject]', 'Note');
    type(page, 'textarea', 'Hi');
    page.querySelector<HTMLButtonElement>('button[type=submit]')!.click();

    await vi.waitFor(() =>
      expect(page.querySelector('.actions')!.previousElementSibling!.textContent).toContain(
        'more than 15 MiB',
      ),
    );
  });

  function pickColleague(page: HTMLElement, address: string): void {
    Array.from(page.querySelectorAll('.colleagues label'))
      .find((label) => label.textContent!.trim() === address)!
      .querySelector('input')!
      .click();
  }

  async function attach(page: HTMLElement, files: File[]): Promise<void> {
    const input = page.querySelector<HTMLInputElement>('input[type=file]')!;
    Object.defineProperty(input, 'files', { value: files, configurable: true });
    input.dispatchEvent(new Event('change'));
    await harness.fixture.whenStable();
  }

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
