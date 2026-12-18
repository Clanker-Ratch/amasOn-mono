import { ComponentFixture, TestBed } from '@angular/core/testing';
import { ApiError } from '../api/api-error';
import {
  NegotiationStep,
  PayoutFilters,
  Sale,
  SaleFilters,
  SellerAgreement as AgreementData,
  SellerPanelService,
  SellerPayouts as PayoutsData,
} from './seller-panel.service';
import { SellerAgreement } from './seller-agreement';
import { SellerPayouts } from './seller-payouts';
import { nextDay, SellerSales } from './seller-sales';

function sale(line_id: number, over: Partial<Sale> = {}): Sale {
  return {
    line_id,
    order_number: `P-${line_id}`,
    order_date: '2026-12-01',
    order_status: 'delivered',
    reference: 'HON-1',
    product_name: 'Honey',
    quantity: 2,
    unit_price_cents: 1000,
    sales_cents: 2000,
    commission_pct: 12.5,
    commission_cents: 250,
    amount_cents: 1750,
    payout_id: null,
    ...over,
  };
}

const PAYOUTS: PayoutsData = {
  pending: {
    sales_count: 2,
    sales_cents: 2333,
    commission_cents: 292,
    amount_cents: 2041,
    first_sale_date: '2026-12-01',
    last_sale_date: '2026-12-01',
    payout_day: 5,
    next_payout_date: '2027-01-05',
  },
  payouts: [
    {
      id: 1,
      paid_at: '2026-11-15T11:00:00+01:00',
      transfer_reference: 'TR-1',
      sales_count: 1,
      sales_cents: 3000,
      commission_cents: 450,
      amount_cents: 2550,
      first_sale_date: '2026-11-10',
      last_sale_date: '2026-11-10',
    },
  ],
};

const STEP: NegotiationStep = {
  sequence: 1,
  proposed_by: 'amason',
  commission_pct: 15,
  payout_day: 5,
  start_date: '2026-01-01',
  comment: 'First offer',
};

const AGREEMENT: AgreementData = {
  id: 30,
  status: 'agreed',
  in_force: true,
  commission_pct: 12.5,
  payout_day: 5,
  start_date: '2026-01-01',
  end_date: null,
  status_reason: null,
  contract_document_id: 77,
  steps: [STEP, { ...STEP, sequence: 2, proposed_by: 'collaborator', comment: null }],
};

class StubPanel extends SellerPanelService {
  salesRows: Sale[] = [];
  payoutData: PayoutsData = PAYOUTS;
  agreementData: AgreementData | Error = AGREEMENT;
  failSales = false;
  failPayouts = false;
  readonly saleRequests: SaleFilters[] = [];
  readonly payoutRequests: PayoutFilters[] = [];

  async sales(filters: SaleFilters): Promise<Sale[]> {
    this.saleRequests.push(filters);
    if (this.failSales) throw new ApiError(500, 'INTERNAL', 'boom');
    return this.salesRows.slice(filters.offset, filters.offset + filters.limit);
  }

  async payouts(filters: PayoutFilters): Promise<PayoutsData> {
    this.payoutRequests.push(filters);
    if (this.failPayouts) throw new ApiError(500, 'INTERNAL', 'boom');
    return this.payoutData;
  }

  async agreement(): Promise<AgreementData> {
    if (this.agreementData instanceof Error) throw this.agreementData;
    return this.agreementData;
  }
}

describe('seller panel', () => {
  let panel: StubPanel;
  let fixture: ComponentFixture<unknown>;

  beforeEach(() => {
    panel = new StubPanel();
    TestBed.configureTestingModule({
      providers: [{ provide: SellerPanelService, useValue: panel }],
    });
  });

  async function open<T>(component: new () => T) {
    fixture = TestBed.createComponent(component);
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture.nativeElement as HTMLElement;
  }

  describe('sales', () => {
    it('lists each sale with its commission and whether it was paid', async () => {
      panel.salesRows = [
        sale(1),
        sale(2, { order_status: 'in_logistics' }),
        sale(3, { payout_id: 4 }),
      ];
      const root = await open(SellerSales);
      const rows = Array.from(root.querySelectorAll('tbody tr')).map((r) => r.textContent!);
      expect(rows).toHaveLength(3);
      expect(rows[0]).toContain('P-1');
      expect(rows[0]).toContain('12.5 %');
      expect(rows[0]).toContain('Delivered');
      expect(rows[1]).toContain('On its way');
      expect(rows[2]).toContain('Paid');
    });

    it('says when there are no sales', async () => {
      const root = await open(SellerSales);
      expect(root.textContent).toContain('No sales found.');
    });

    it('shows the error instead of an empty list', async () => {
      panel.failSales = true;
      const root = await open(SellerSales);
      expect(root.querySelector('[role="alert"]')).not.toBeNull();
    });

    it('makes the end date inclusive and loads more pages', async () => {
      panel.salesRows = Array.from({ length: 51 }, (_, i) => sale(i + 1));
      const root = await open(SellerSales);
      expect(root.querySelectorAll('tbody tr')).toHaveLength(50);
      const input = (name: string, value: string) => {
        const field = root.querySelector<HTMLInputElement>(`input[name="${name}"]`)!;
        field.value = value;
        field.dispatchEvent(new Event('input'));
      };
      input('from', '2026-12-01');
      input('to', '2026-12-31');
      root.querySelector<HTMLFormElement>('form')!.dispatchEvent(new Event('submit'));
      await fixture.whenStable();
      const last = panel.saleRequests.at(-1)!;
      expect(last).toMatchObject({ from: '2026-12-01', before: '2027-01-01', offset: 0 });
    });

    it('moves a date to the next day', () => {
      expect(nextDay('2026-12-31')).toBe('2027-01-01');
      expect(nextDay('2028-02-28')).toBe('2028-02-29');
    });
  });

  describe('payouts', () => {
    it('shows what is owed and the payouts made', async () => {
      const root = await open(SellerPayouts);
      const owed = root.querySelector('.summary')!.textContent!;
      expect(owed).toContain('20.41');
      expect(owed).toContain('2027-01-05');
      expect(owed).toContain('Payout day: 5');
      const rows = root.querySelectorAll('tbody tr');
      expect(rows).toHaveLength(1);
      expect(rows[0].textContent).toContain('TR-1');
    });

    it('shows a dash when there is no next payout', async () => {
      panel.payoutData = {
        pending: { ...PAYOUTS.pending, sales_count: 0, payout_day: null, next_payout_date: null },
        payouts: [],
      };
      const root = await open(SellerPayouts);
      expect(root.querySelector('.summary')!.textContent).toContain('—');
      expect(root.textContent).toContain('No payouts found.');
    });
    async function typeDates(root: HTMLElement, from: string, to: string) {
      for (const [name, value] of [
        ['from', from],
        ['to', to],
      ]) {
        const field = root.querySelector<HTMLInputElement>(`input[name="${name}"]`)!;
        field.value = value;
        field.dispatchEvent(new Event('input'));
      }
    }

    it('makes the end date inclusive when it filters', async () => {
      const root = await open(SellerPayouts);
      await typeDates(root, '2026-12-01', '2026-12-31');
      root.querySelector<HTMLFormElement>('form')!.dispatchEvent(new Event('submit'));
      await fixture.whenStable();
      const { from, before, offset } = panel.payoutRequests.at(-1)!;
      expect(offset).toBe(0);
      // The form's last day (31 December) is included: the API gets 1 January.
      const day = 24 * 60 * 60 * 1000;
      expect(new Date(before!).getTime() - new Date(from!).getTime()).toBe(31 * day);
    });

    it('refuses a start date after the end date without asking the API', async () => {
      const root = await open(SellerPayouts);
      const requests = panel.payoutRequests.length;
      await typeDates(root, '2026-12-31', '2026-12-01');
      root.querySelector<HTMLFormElement>('form')!.dispatchEvent(new Event('submit'));
      await fixture.whenStable();
      fixture.detectChanges();
      expect(root.querySelector('[role="alert"]')!.textContent).toContain('start date');
      expect(panel.payoutRequests).toHaveLength(requests);
    });

    it('clears the dates and searches again', async () => {
      const root = await open(SellerPayouts);
      await typeDates(root, '2026-12-01', '2026-12-31');
      root.querySelector<HTMLButtonElement>('button.secondary')!.click();
      await fixture.whenStable();
      expect(panel.payoutRequests.at(-1)!.from).toBeUndefined();
      expect(panel.payoutRequests.at(-1)!.before).toBeUndefined();
    });

    it('loads the next page after a full one', async () => {
      panel.payoutData = {
        ...PAYOUTS,
        payouts: Array.from({ length: 50 }, (_, i) => ({ ...PAYOUTS.payouts[0], id: i + 1 })),
      };
      const root = await open(SellerPayouts);
      expect(root.querySelectorAll('tbody tr')).toHaveLength(50);
      const more = Array.from(root.querySelectorAll<HTMLButtonElement>('button')).find((button) =>
        button.textContent!.includes('Load more'),
      )!;
      more.click();
      await fixture.whenStable();
      fixture.detectChanges();
      expect(panel.payoutRequests.at(-1)!.offset).toBe(50);
      expect(root.querySelectorAll('tbody tr')).toHaveLength(100);
    });

    it('does not offer more when the page is not full', async () => {
      const root = await open(SellerPayouts);
      expect(root.textContent).not.toContain('Load more');
    });

    it('shows the error instead of an empty list', async () => {
      panel.failPayouts = true;
      const root = await open(SellerPayouts);
      expect(root.querySelector('[role="alert"]')).not.toBeNull();
    });
  });

  describe('agreement', () => {
    it('shows the terms and the negotiation', async () => {
      const root = await open(SellerAgreement);
      const summary = root.querySelector('.summary')!.textContent!;
      expect(summary).toContain('Agreed');
      expect(summary).toContain('In force today');
      expect(summary).toContain('12.5 %');
      const rows = Array.from(root.querySelectorAll('tbody tr')).map((r) => r.textContent!);
      expect(rows).toHaveLength(2);
      expect(rows[0]).toContain('amaSón');
      expect(rows[1]).toContain('You');
    });

    it('explains that the seller has no agreement yet', async () => {
      panel.agreementData = new ApiError(404, 'NOT_FOUND', 'Agreement not found');
      const root = await open(SellerAgreement);
      expect(root.textContent).toContain('no sales agreement yet');
      expect(root.querySelector('[role="alert"]')).toBeNull();
    });
  });
});
