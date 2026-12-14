import { TestBed } from '@angular/core/testing';
import { FakeTrustedContactsService } from './fake-trusted-contacts.service';

describe('FakeTrustedContactsService', () => {
  let contacts: FakeTrustedContactsService;

  beforeEach(() => {
    sessionStorage.clear();
    TestBed.configureTestingModule({ providers: [FakeTrustedContactsService] });
    contacts = TestBed.inject(FakeTrustedContactsService);
  });

  const statusOf = async (email: string) =>
    (await contacts.list()).find((contact) => contact.email === email)?.status;

  it('links every contact to a customer or a supplier', async () => {
    for (const contact of await contacts.list()) {
      expect(['customer', 'supplier']).toContain(contact.company.kind);
      expect(contact.company.name).not.toBe('');
    }
  });

  it('approves or rejects a pending request and keeps the decision', async () => {
    await contacts.review(3, 'approved');
    await contacts.review(4, 'rejected');

    const reloaded = TestBed.inject(FakeTrustedContactsService);
    expect(await statusOf('admin@bodegas-jerez.es')).toBe('approved');
    expect((await reloaded.list()).find((contact) => contact.id === 4)?.status).toBe('rejected');
  });

  it('does not review a contact twice', async () => {
    await expect(contacts.review(1, 'rejected')).rejects.toThrow('Already reviewed');
    expect(await statusOf('orders@ferreteria-lopez.es')).toBe('approved');
  });
});
