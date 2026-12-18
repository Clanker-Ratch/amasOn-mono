import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import {
  MarketplaceProduct,
  MarketplaceService,
  ProductFilters,
  SellerWithdrawal,
} from './marketplace.service';
import { DashboardService } from '../home/dashboard.service';
import { FakeDashboardService } from '../home/fake-dashboard.service';
import { AlertsService } from '../alerts/alerts.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';

const SOL = {
  id: 20,
  name: 'Ópticas Sol',
  tax_id: 'B11111111',
  agreement_status: 'agreed',
} as const;
const NORTE = {
  id: 21,
  name: 'Cerámica Norte',
  tax_id: 'B22222222',
  agreement_status: null,
} as const;

/** Keeps the products in memory and records every request. */
class StubMarketplace extends MarketplaceService {
  readonly queries: ProductFilters[] = [];
  readonly withdrawals: { kind: string; id: number; reason?: string }[] = [];
  items: MarketplaceProduct[] = [
    product(40, 'Gafas de sol', SOL),
    product(41, 'Funda', SOL),
    product(42, 'Jarrón', NORTE),
  ];

  async products(filters: ProductFilters): Promise<MarketplaceProduct[]> {
    this.queries.push(filters);
    return this.items.filter(
      (item) =>
        (filters.sellerId === undefined || item.seller.id === filters.sellerId) &&
        (filters.active === undefined || item.active === filters.active),
    );
  }

  async withdrawProduct(id: number, reason?: string): Promise<MarketplaceProduct> {
    this.withdrawals.push({ kind: 'product', id, reason });
    this.items = this.items.map((item) => (item.id === id ? { ...item, active: false } : item));
    return this.items.find((item) => item.id === id)!;
  }

  async withdrawSeller(sellerId: number, reason: string): Promise<SellerWithdrawal> {
    this.withdrawals.push({ kind: 'seller', id: sellerId, reason });
    const ids = this.items.filter((i) => i.seller.id === sellerId && i.active).map((i) => i.id);
    this.items = this.items.map((item) =>
      item.seller.id === sellerId
        ? { ...item, active: false, seller: { ...item.seller, agreement_status: 'suspended' } }
        : item,
    );
    return {
      seller_id: sellerId,
      agreement_id: 30,
      agreement_status: 'suspended',
      withdrawn_product_ids: ids,
    };
  }
}

function product(
  id: number,
  name: string,
  seller: MarketplaceProduct['seller'],
): MarketplaceProduct {
  return { id, reference: `REF-${id}`, name, price_cents: 1250, stock: 3, active: true, seller };
}

describe('Marketplace supervision page', () => {
  let harness: RouterTestingHarness;
  let stub: StubMarketplace;

  beforeEach(async () => {
    sessionStorage.clear();
    stub = new StubMarketplace();
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: DashboardService, useClass: FakeDashboardService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: MarketplaceService, useValue: stub },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function openAs(email: string): Promise<HTMLElement> {
    await harness.navigateByUrl('/login');
    await TestBed.inject(AuthService).login(email, 'secret');
    await harness.navigateByUrl('/app/marketplace');
    await settle();
    return harness.routeNativeElement!;
  }

  async function settle(): Promise<void> {
    await harness.fixture.whenStable();
    harness.fixture.detectChanges();
  }

  function button(page: HTMLElement, scope: string, text: string): HTMLButtonElement {
    return [...page.querySelectorAll<HTMLButtonElement>(`${scope} button`)].find(
      (b) => b.textContent!.trim() === text,
    )!;
  }

  it('is closed to employees without marketplace.agreements.manage', async () => {
    const page = await openAs('sales@amason.com');

    expect(page.querySelector('h2')?.textContent).not.toBe('Marketplace');
    expect(stub.queries).toEqual([]);
  });

  it('lists the products on the marketplace grouped by seller', async () => {
    const page = await openAs('administration@amason.com');

    expect(stub.queries[0]).toEqual({ sellerId: undefined, q: undefined, active: true });
    const sellers = page.querySelectorAll('[data-seller]');
    expect(sellers.length).toBe(2);
    expect(sellers[0].textContent).toContain('Ópticas Sol');
    expect(sellers[0].querySelectorAll('[data-product]').length).toBe(2);
    // Only a seller with an agreement in force can lose it.
    expect(button(page, '[data-seller="20"] header', 'Withdraw permissions')).toBeDefined();
    expect(button(page, '[data-seller="21"] header', 'Withdraw permissions')).toBeUndefined();
  });

  it('filters by seller', async () => {
    const page = await openAs('administration@amason.com');

    const select = page.querySelector<HTMLSelectElement>('select[name=seller]')!;
    select.value = '21';
    select.dispatchEvent(new Event('change'));
    await settle();

    expect(stub.queries.at(-1)?.sellerId).toBe(21);
    expect(page.querySelectorAll('[data-seller]').length).toBe(1);
  });

  it('withdraws a product after confirming', async () => {
    const page = await openAs('administration@amason.com');

    button(page, '[data-product="42"]', 'Withdraw').click();
    await settle();
    expect(stub.withdrawals).toEqual([]);
    button(page, 'form.confirm', 'Cancel').click();
    await settle();
    expect(page.querySelector('form.confirm')).toBeNull();

    button(page, '[data-product="42"]', 'Withdraw').click();
    await settle();
    button(page, 'form.confirm', 'Withdraw').click();
    await settle();

    expect(stub.withdrawals).toEqual([{ kind: 'product', id: 42, reason: '' }]);
    expect(page.textContent).toContain('Jarrón is off the marketplace.');
    expect(page.querySelector('[data-product="42"]')).toBeNull();
  });

  it('needs a reason to withdraw a seller', async () => {
    const page = await openAs('administration@amason.com');

    button(page, '[data-seller="20"] header', 'Withdraw permissions').click();
    await settle();
    const confirm = button(page, 'form.confirm', 'Withdraw');
    expect(confirm.disabled).toBe(true);

    const reason = page.querySelector<HTMLTextAreaElement>('textarea[name=reason]')!;
    reason.value = 'Breach of the agreement';
    reason.dispatchEvent(new Event('input'));
    await settle();
    expect(confirm.disabled).toBe(false);
    confirm.click();
    await settle();

    expect(stub.withdrawals).toEqual([
      { kind: 'seller', id: 20, reason: 'Breach of the agreement' },
    ]);
    expect(page.textContent).toContain(
      'agreement is suspended and 2 products left the marketplace',
    );
    expect(page.querySelector('[data-seller="20"]')).toBeNull();
  });
});
