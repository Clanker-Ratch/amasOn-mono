import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { ApiError } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { SessionUser } from '../../auth/session-user';
import { HelpPage } from './help-page';
import { HelpTicketsService } from './help-tickets.service';

const CUSTOMER: SessionUser = {
  email: 'ana@example.com',
  department: null,
  is_department_head: false,
  type: 'customer',
  permissions: [],
};

describe('HelpPage', () => {
  async function setUp(user: SessionUser | null = CUSTOMER) {
    const tickets = {
      open: vi
        .fn()
        .mockResolvedValue({ number: 12, created_at: '2026-12-20T13:30:00+01:00', attachments: 1 }),
    };
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AuthService, useValue: { user: signal(user) } },
        { provide: HelpTicketsService, useValue: tickets },
      ],
    });
    const fixture = TestBed.createComponent(HelpPage);
    const page = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
    const write = async (text: string) => {
      const area = page.querySelector('textarea')!;
      area.value = text;
      area.dispatchEvent(new Event('input'));
      await fixture.whenStable();
    };
    const attach = async (...files: File[]) => {
      const input = page.querySelector<HTMLInputElement>('input[type="file"]')!;
      Object.defineProperty(input, 'files', { value: files, configurable: true });
      input.dispatchEvent(new Event('change'));
      await fixture.whenStable();
    };
    const send = async () => {
      page.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
      await fixture.whenStable();
    };
    return { fixture, page, tickets, write, attach, send };
  }

  it('shows the FAQ to everyone and asks visitors to log in to open a ticket', async () => {
    const { page } = await setUp(null);

    expect(page.querySelectorAll('details').length).toBe(6);
    expect(page.textContent).toContain('How do I track a shipment?');
    expect(page.querySelector('textarea')).toBeNull();
    expect(page.querySelector('a[href="/login?returnUrl=%2Fhelp"]')).not.toBeNull();
  });

  it('sends the message with the files and shows the ticket number', async () => {
    const { page, tickets, write, attach, send } = await setUp();
    const photo = new File(['x'], 'photo.jpg');

    await write('  The box arrived broken  ');
    await attach(photo);
    expect(page.textContent).toContain('photo.jpg');
    await send();

    expect(tickets.open).toHaveBeenCalledWith('The box arrived broken', [photo]);
    expect(page.textContent).toContain('#12');
    expect(page.querySelector('textarea')).toBeNull();
  });

  it('needs a message', async () => {
    const { page, tickets, send } = await setUp();

    await send();

    expect(tickets.open).not.toHaveBeenCalled();
    expect(page.querySelector('[role="alert"]')!.textContent).toContain('Write what happened');
  });

  it('refuses more than 5 files or a file over 10 MB, and lets me remove one', async () => {
    const { page, attach } = await setUp();
    const file = (name: string) => new File(['x'], name);

    await attach(file('a'), file('b'), file('c'), file('d'), file('e'), file('f'));
    expect(page.textContent).toContain('at most 5 files');
    expect(page.querySelectorAll('.files li').length).toBe(0);

    const big = new File(['x'], 'big.zip');
    Object.defineProperty(big, 'size', { value: 11 * 1024 * 1024 });
    await attach(big);
    expect(page.textContent).toContain('at most 10 MB');

    await attach(file('a'), file('b'));
    page.querySelector<HTMLButtonElement>('.files button')!.click();
    await new Promise((resolve) => setTimeout(resolve));
    expect(page.querySelectorAll('.files li').length).toBe(1);
    expect(page.textContent).toContain('b');
  });

  it("shows the API's message when the ticket is refused", async () => {
    const { page, tickets, write, send } = await setUp();
    tickets.open.mockRejectedValue(
      new ApiError(400, 'INVALID_REQUEST', 'A ticket takes at most 5 files'),
    );

    await write('Help');
    await send();

    expect(page.querySelector('[role="alert"]')!.textContent).toContain('at most 5 files');
  });
});
