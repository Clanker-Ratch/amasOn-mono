import { TestBed } from '@angular/core/testing';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { FakeMailService } from './fake-mail.service';
import { MessageNotFoundError, RecipientNotCollaboratorError } from './mail.service';

describe('FakeMailService', () => {
  let auth: AuthService;
  let mail: FakeMailService;

  beforeEach(() => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [{ provide: AuthService, useClass: FakeAuthService }, FakeMailService],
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

  it('finds colleagues by name, never the user or by address', async () => {
    await auth.login('sales@amason.com', 'secret');

    expect(await mail.findColleagues('jose nu')).toEqual([
      { name: 'José Núñez', email: 'delivery@amason.com' },
    ]);
    expect(await mail.findColleagues('sara')).toEqual([]);
    expect(await mail.findColleagues('logistics')).toEqual([]);
    expect(await mail.findColleagues('  ')).toEqual([]);
  });

  it('sends external email only to registered collaborators', async () => {
    await auth.login('sales@amason.com', 'secret');
    const email = { subject: 'Your order', body: 'It leaves today.' };

    await expect(
      mail.sendExternal({ ...email, to: ['orders@ferreteria-lopez.es', 'someone@example.com'] }),
    ).rejects.toEqual(new RecipientNotCollaboratorError(['someone@example.com']));

    await mail.sendExternal({ ...email, to: ['orders@ferreteria-lopez.es'] });
    await auth.login('administration@amason.com', 'secret');
    expect((await mail.inbox()).map((message) => message.subject)).not.toContain('Your order');
  });
});
