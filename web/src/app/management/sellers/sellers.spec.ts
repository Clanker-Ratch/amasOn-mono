import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { ApiError } from '../../api/api-error';
import { routes } from '../../app.routes';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import {
  AgreementDetail,
  AgreementStatus,
  ClosingAction,
  Proposer,
  SellerOption,
  SellersService,
  Terms,
  termsError,
} from './sellers.service';
import { DashboardService } from '../home/dashboard.service';
import { FakeDashboardService } from '../home/fake-dashboard.service';
import { AlertsService } from '../alerts/alerts.service';
import { MarketplaceService } from '../marketplace/marketplace.service';
import { FakeAlertsService } from '../alerts/fake-alerts.service';
import { DocumentsService } from '../documents/documents.service';

function agreement(id: number, status: AgreementStatus): AgreementDetail {
  return {
    id,
    collaborator_id: 3,
    status,
    accepted_sequence: status === 'negotiating' ? null : 1,
    end_date: null,
    contract_document_id: status === 'negotiating' ? null : 40,
    status_reason: null,
    commission_pct: 12.5,
    payout_day: 10,
    start_date: '2027-01-01',
    in_force: status === 'agreed',
    steps: [
      {
        sequence: 1,
        proposed_by: 'amason',
        commission_pct: 12.5,
        payout_day: 10,
        start_date: '2027-01-01',
        comment: 'First offer',
        created_at: '2026-12-17T10:00:00+01:00',
      },
    ],
  };
}

/** Keeps agreements in memory and records the requests. */
class StubSellers extends SellersService {
  all: AgreementDetail[] = [];
  readonly listed: (AgreementStatus | undefined)[] = [];
  readonly calls: unknown[][] = [];
  failure: Error | null = null;

  async agreements(status?: AgreementStatus): Promise<AgreementDetail[]> {
    this.listed.push(status);
    return this.all.filter((item) => !status || item.status === status);
  }

  async agreement(id: number): Promise<AgreementDetail> {
    const found = this.all.find((item) => item.id === id);
    if (!found) throw new ApiError(404, 'NOT_FOUND', 'Agreement not found');
    return found;
  }

  async sellers(): Promise<SellerOption[]> {
    return [{ id: 3, name: 'Senda Textil', tax_id: 'B10' }];
  }

  async open(collaboratorId: number, terms: Terms): Promise<AgreementDetail> {
    this.calls.push(['open', collaboratorId, terms]);
    const created = { ...agreement(9, 'negotiating'), collaborator_id: collaboratorId };
    this.all.push(created);
    return created;
  }

  async propose(id: number, proposedBy: Proposer, terms: Terms): Promise<AgreementDetail> {
    this.calls.push(['propose', id, proposedBy, terms]);
    const current = await this.agreement(id);
    return this.replace({
      ...current,
      steps: [
        ...current.steps,
        {
          ...terms,
          sequence: 2,
          proposed_by: proposedBy,
          comment: terms.comment ?? null,
          created_at: '2026-12-17T11:00:00+01:00',
        },
      ],
    });
  }

  async agree(id: number, contractDocumentId: number | null): Promise<AgreementDetail> {
    this.calls.push(['agree', id, contractDocumentId]);
    return this.replace({ ...(await this.agreement(id)), status: 'agreed', in_force: true });
  }

  async close(id: number, action: ClosingAction, reason: string): Promise<AgreementDetail> {
    this.calls.push(['close', id, action, reason]);
    if (this.failure) throw this.failure;
    const status = { reject: 'rejected', suspend: 'suspended', terminate: 'terminated' } as const;
    return this.replace({
      ...(await this.agreement(id)),
      status: status[action],
      status_reason: reason,
      in_force: false,
    });
  }

  private replace(next: AgreementDetail): AgreementDetail {
    this.all = this.all.map((item) => (item.id === next.id ? next : item));
    return next;
  }
}

describe('Sellers pages', () => {
  let harness: RouterTestingHarness;
  let stub: StubSellers;
  let marketplace: { products: ReturnType<typeof vi.fn> };

  beforeEach(async () => {
    sessionStorage.clear();
    stub = new StubSellers();
    marketplace = { products: vi.fn().mockResolvedValue([]) };
    TestBed.configureTestingModule({
      providers: [
        provideRouter(routes, withComponentInputBinding()),
        { provide: AuthService, useClass: FakeAuthService },
        { provide: DashboardService, useClass: FakeDashboardService },
        { provide: AlertsService, useClass: FakeAlertsService },
        { provide: SellersService, useValue: stub },
        { provide: MarketplaceService, useValue: marketplace },
        {
          provide: DocumentsService,
          useValue: {
            folders: async () => [{ id: 7, name: 'Contracts', owner: null }],
            documents: async (folderId: number) =>
              folderId === 7 ? [{ id: 40, name: 'senda-signed.pdf' }] : [],
          },
        },
      ],
    });
    harness = await RouterTestingHarness.create();
  });

  async function open(url: string, email = 'administration@amason.com'): Promise<HTMLElement> {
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

  function type(page: HTMLElement, selector: string, value: string): void {
    const field = page.querySelector<HTMLInputElement | HTMLSelectElement>(selector)!;
    field.value = value;
    field.dispatchEvent(new Event(field instanceof HTMLSelectElement ? 'change' : 'input'));
  }

  function click(page: HTMLElement, text: string): void {
    const button = [...page.querySelectorAll('button')].find(
      (item) => item.textContent?.trim() === text,
    );
    if (!button) throw new Error(`No button "${text}"`);
    button.click();
  }

  it('shows the products on the marketplace under the agreements', async () => {
    const page = await open('/app/sellers');

    expect(page.querySelector('h1')!.textContent).toContain('Sellers');
    expect(page.querySelector('app-marketplace h2')!.textContent).toContain('Marketplace');
    expect(marketplace.products).toHaveBeenCalled();
  });

  it('shows the pending negotiations first', async () => {
    stub.all = [agreement(1, 'negotiating'), agreement(2, 'agreed')];
    const page = await open('/app/sellers');

    expect(stub.listed).toEqual(['negotiating']);
    expect(page.querySelectorAll('tbody tr').length).toBe(1);
    expect(page.textContent).toContain('#1');
  });

  it('lists every agreement with its status', async () => {
    stub.all = [agreement(1, 'negotiating'), agreement(2, 'suspended')];
    const page = await open('/app/sellers');

    type(page, 'select[name="status"]', '');
    await settle();

    expect(stub.listed.at(-1)).toBeUndefined();
    expect(page.querySelectorAll('tbody tr').length).toBe(2);
    expect(page.textContent).toContain('Suspended');
  });

  it('opens a negotiation and goes to it', async () => {
    const page = await open('/app/sellers');
    click(page, 'New negotiation');
    await harness.fixture.whenStable();

    await vi.waitFor(() => expect(page.textContent).toContain('Senda Textil (B10)'));
    type(page, 'select[name="collaborator_id"]', '3');
    type(page, 'input[name="commission_pct"]', '12.5');
    type(page, 'input[name="payout_day"]', '10');
    type(page, 'input[name="start_date"]', '2027-01-01');
    click(page, 'Open negotiation');
    await vi.waitFor(() =>
      expect(harness.routeNativeElement?.textContent).toContain('Agreement #9'),
    );

    expect(stub.calls[0]).toEqual([
      'open',
      3,
      { commission_pct: 12.5, payout_day: 10, start_date: '2027-01-01', comment: '' },
    ]);
  });

  it('records a counter-proposal from the seller', async () => {
    stub.all = [agreement(1, 'negotiating')];
    const page = await open('/app/sellers/1');

    expect(page.textContent).toContain('First offer');
    type(page, 'input[name="commission_pct"]', '10');
    click(page, 'Add proposal');
    await settle();

    expect(stub.calls[0]).toEqual([
      'propose',
      1,
      'collaborator',
      { commission_pct: 10, payout_day: 10, start_date: '2027-01-01', comment: '' },
    ]);
    expect(page.querySelectorAll('.steps li').length).toBe(2);
  });

  it('agrees with the signed contract', async () => {
    stub.all = [agreement(1, 'negotiating')];
    const page = await open('/app/sellers/1');

    await vi.waitFor(() => expect(page.textContent).toContain('Contracts'));
    type(page, 'select[name="contract_folder"]', '7');
    await vi.waitFor(() => expect(page.textContent).toContain('senda-signed.pdf'));
    type(page, 'select[name="contract_document_id"]', '40');
    click(page, 'Agree');
    await settle();

    expect(stub.calls[0]).toEqual(['agree', 1, 40]);
    expect(page.querySelector('.page-header .badge')?.textContent).toContain('Agreed');
    expect(page.querySelector('form[class*="agreement-form"] select')).toBeNull();
  });

  it('agrees without a contract', async () => {
    stub.all = [agreement(1, 'negotiating')];
    const page = await open('/app/sellers/1');

    click(page, 'Agree');
    await settle();

    expect(stub.calls[0]).toEqual(['agree', 1, null]);
  });

  it('suspends an agreement only with a reason', async () => {
    stub.all = [agreement(2, 'agreed')];
    const page = await open('/app/sellers/2');

    expect(
      [...page.querySelectorAll('[data-action]')].map((b) => b.getAttribute('data-action')),
    ).toEqual(['suspend', 'terminate']);
    click(page, 'Suspend');
    await harness.fixture.whenStable();
    type(page, 'input[name="reason"]', '   ');
    click(page, 'Suspend agreement');
    await settle();
    expect(page.textContent).toContain('A reason is required.');
    expect(stub.calls).toEqual([]);

    type(page, 'input[name="reason"]', 'Late deliveries');
    click(page, 'Suspend agreement');
    await settle();

    expect(stub.calls[0]).toEqual(['close', 2, 'suspend', 'Late deliveries']);
    expect(page.textContent).toContain('Late deliveries');
    expect(
      [...page.querySelectorAll('[data-action]')].map((b) => b.getAttribute('data-action')),
    ).toEqual(['terminate']);
  });

  it("shows the API's message when a change is refused", async () => {
    stub.all = [agreement(1, 'negotiating')];
    stub.failure = new ApiError(409, 'AGREEMENT_STATUS', 'The agreement status does not allow it');
    const page = await open('/app/sellers/1');

    click(page, 'Reject');
    await harness.fixture.whenStable();
    type(page, 'input[name="reason"]', 'No');
    click(page, 'Reject agreement');
    await settle();

    expect(page.querySelector('[role="alert"]')?.textContent).toContain(
      'The agreement is not in a status that allows this action',
    );
  });

  it('is only in the menu of who manages agreements', async () => {
    const page = await open('/app', 'logistics@amason.com');
    expect(page.ownerDocument.body.textContent).not.toContain('Sellers');
  });
});

describe('termsError', () => {
  const valid: Terms = { commission_pct: 12.5, payout_day: 10, start_date: '2027-01-01' };

  it('accepts terms the API accepts', () => {
    expect(termsError(valid)).toBeNull();
    expect(termsError({ ...valid, commission_pct: 0 })).toBeNull();
    expect(termsError({ ...valid, commission_pct: 100, payout_day: 31 })).toBeNull();
  });

  it('refuses what the API would refuse', () => {
    expect(termsError({ ...valid, commission_pct: 12.345 })).toMatch(/two decimals/);
    expect(termsError({ ...valid, commission_pct: 101 })).toMatch(/0 to 100/);
    expect(termsError({ ...valid, payout_day: 0 })).toMatch(/payout day/);
    expect(termsError({ ...valid, payout_day: 32 })).toMatch(/payout day/);
    expect(termsError({ ...valid, start_date: '' })).toMatch(/start date/);
  });
});
