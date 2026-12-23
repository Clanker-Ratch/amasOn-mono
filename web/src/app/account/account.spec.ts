import { TestBed } from '@angular/core/testing';
import { provideRouter, Router } from '@angular/router';
import { AuthService } from '../auth/auth.service';
import { PrepaidShipmentsService } from '../public/send-parcel/prepaid-shipments.service';
import { Account } from './account';
import { AccountService } from './account.service';
import { StoreOrdersService } from '../public/store/store-orders.service';

describe('Account', () => {
  const logout = vi.fn().mockResolvedValue(undefined);

  beforeEach(() => {
    logout.mockClear();
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        {
          provide: AuthService,
          useValue: { user: () => ({ email: 'a@b.test', type: 'customer' }), logout },
        },
        { provide: PrepaidShipmentsService, useValue: { mine: async () => [] } },
        {
          provide: AccountService,
          useValue: {
            orders: async () => [],
            invoices: async () => [],
            profile: async () => ({ email: 'a@b.test', tax_id: 'X', name: 'Ana' }),
          },
        },
        { provide: StoreOrdersService, useValue: { address: async () => ({}) } },
      ],
    });
  });

  it('links the customer to what they can do', () => {
    const fixture = TestBed.createComponent(Account);
    fixture.detectChanges();
    const links = [...(fixture.nativeElement as HTMLElement).querySelectorAll('a')].map((a) =>
      a.getAttribute('href'),
    );

    expect(links).toEqual([
      '/es/',
      '/it/',
      '/send',
      '/store',
      '/store/cart',
      '/pickup-points',
      '/help',
      '/password',
      '/collaborate',
    ]);
  });

  it('uses the public brand and identifies the account', () => {
    const fixture = TestBed.createComponent(Account);
    fixture.detectChanges();
    const page = fixture.nativeElement as HTMLElement;

    expect(page.classList.contains('brand-store')).toBe(true);
    expect(page.querySelector('h1')?.textContent).toBe('My account');
    expect(page.querySelector('.account-banner strong')?.textContent).toBe('a@b.test');
    expect(page.querySelectorAll('.account-actions .action-link')).toHaveLength(7);
    for (const section of ['orders', 'shipments', 'invoices', 'details']) {
      expect(page.querySelector(`app-my-${section}`)).not.toBeNull();
    }
    expect(page.querySelector('.account-actions')?.getAttribute('aria-labelledby')).toBe(
      'account-actions-heading',
    );
  });

  it('clears the session and navigates to login when the customer logs out', async () => {
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigateByUrl').mockResolvedValue(true);
    const fixture = TestBed.createComponent(Account);
    fixture.detectChanges();
    (fixture.nativeElement as HTMLElement).querySelector('button')?.click();
    await fixture.whenStable();

    expect(logout).toHaveBeenCalledOnce();
    expect(navigate).toHaveBeenCalledWith('/login');
  });
});
