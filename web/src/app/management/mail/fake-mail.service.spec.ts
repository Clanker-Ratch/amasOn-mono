import { TestBed } from '@angular/core/testing';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { FakeMailService } from './fake-mail.service';
import { FakeTrustedContactsService } from './fake-trusted-contacts.service';
import { MessageNotFoundError, RecipientNotApprovedError } from './mail.service';
import { TrustedContactsService } from './trusted-contacts.service';

describe('FakeMailService', () => {
  let auth: AuthService;
  let mail: FakeMailService;

  beforeEach(() => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [
        { provide: AuthService, useClass: FakeAuthService },
        { provide: TrustedContactsService, useClass: FakeTrustedContactsService },
        FakeMailService,
      ],
    });
    auth = TestBed.inject(AuthService);
    mail = TestBed.inject(FakeMailService);
  });

  it('lists only the messages the user received, newest first', async () => {
    await auth.login('delivery@amason.com', 'secret');

    const subjects = (await mail.inbox()).map((message) => message.subject);

    expect(subjects).toEqual(['Van 3 in the workshop', 'Welcome to internal mail']);
  });

  it('keeps the read state of each recipient apart', async () => {
    await auth.login('sales@amason.com', 'secret');
    await mail.markAsRead(1);
    expect((await mail.message(1)).read).toBe(true);

    await auth.login('accounting@amason.com', 'secret');
    expect((await mail.message(1)).read).toBe(false);
  });

  it('shows the sender their message without a read flag', async () => {
    await auth.login('logistics@amason.com', 'secret');

    expect((await mail.message(2)).read).toBeUndefined();
  });

  it('answers as if it did not exist when the message is someone else', async () => {
    await auth.login('sales@amason.com', 'secret');

    await expect(mail.message(2)).rejects.toBeInstanceOf(MessageNotFoundError);
    await expect(mail.markAsRead(2)).rejects.toBeInstanceOf(MessageNotFoundError);
  });

  it('offers every colleague except the user', async () => {
    await auth.login('sales@amason.com', 'secret');

    const colleagues = await mail.colleagues();

    expect(colleagues).toContain('logistics@amason.com');
    expect(colleagues).not.toContain('sales@amason.com');
  });

  it('sends external email only to approved contacts', async () => {
    await auth.login('sales@amason.com', 'secret');
    const email = { subject: 'Your order', body: 'It leaves today.' };

    await expect(
      mail.sendExternal({ ...email, to: ['orders@ferreteria-lopez.es', 'admin@bodegas-jerez.es'] }),
    ).rejects.toEqual(new RecipientNotApprovedError(['admin@bodegas-jerez.es']));

    await mail.sendExternal({ ...email, to: ['orders@ferreteria-lopez.es'] });
    await auth.login('administration@amason.com', 'secret');
    expect((await mail.inbox()).map((message) => message.subject)).not.toContain('Your order');
  });
});
