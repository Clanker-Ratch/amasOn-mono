import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { ApiError } from '../api/api-error';
import { StoreOrdersService } from '../public/store/store-orders.service';
import { AccountService, CustomerInvoice, CustomerOrder } from './account.service';
import { MyDetails } from './my-details';
import { MyInvoices } from './my-invoices';
import { MyOrders } from './my-orders';

const ORDERS: CustomerOrder[] = [
  {
    id: 7,
    number: 'W-1',
    date: '2026-12-20',
    channel: 'web',
    status: 'in_logistics',
    total_cents: 1234,
    tracking_code: 'AM1',
  },
  {
    id: 6,
    number: 'M-1',
    date: '2026-12-19',
    channel: 'phone',
    status: 'registered',
    total_cents: 500,
    tracking_code: null,
  },
];

const INVOICE: CustomerInvoice = {
  id: 9,
  number: 'F26-0001',
  date: '2026-12-20',
  due_date: null,
  total_cents: 500,
  order_id: 6,
  status: null,
};

const PROFILE = {
  email: 'ana@customer.test',
  name: 'Ana',
  last_name: null,
  phone: null,
  tax_id: 'X1',
  type: 'individual',
};

const account = {
  orders: vi.fn(),
  invoices: vi.fn(),
  invoicePdf: vi.fn(),
  profile: vi.fn(),
  saveProfile: vi.fn(),
};
const store = { address: vi.fn(), saveAddress: vi.fn() };

async function render<T>(component: new () => T) {
  const fixture = TestBed.createComponent(component);
  await fixture.whenStable();
  fixture.detectChanges();
  const page = fixture.nativeElement as HTMLElement;
  return { fixture, page };
}

function write(page: HTMLElement, control: string, value: string) {
  const input = page.querySelector<HTMLInputElement>(`[formControlName="${control}"]`)!;
  input.value = value;
  input.dispatchEvent(new Event('input'));
}

describe('My account sections', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    account.orders.mockResolvedValue(ORDERS);
    account.invoices.mockResolvedValue([INVOICE]);
    account.profile.mockResolvedValue(PROFILE);
    store.address.mockResolvedValue({
      address: null,
      postal_code: null,
      city: null,
      complete: false,
    });
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AccountService, useValue: account },
        { provide: StoreOrdersService, useValue: store },
      ],
    });
  });

  it('lists the orders with their state, and a receipt only for web orders', async () => {
    const { page } = await render(MyOrders);
    const [web, phone] = [...page.querySelectorAll('li')];

    expect(web.textContent).toContain('In logistics');
    expect(web.textContent).toContain('€12.34');
    expect([...web.querySelectorAll('a')].map((a) => a.getAttribute('href'))).toEqual([
      '/store/orders/7',
      'track/?code=AM1',
    ]);
    expect(phone.querySelectorAll('a')).toHaveLength(0);
  });

  it('says when the orders cannot be loaded', async () => {
    account.orders.mockRejectedValue(new Error('offline'));
    const { page } = await render(MyOrders);

    expect(page.querySelector('[role="alert"]')?.textContent).toContain('Could not load');
  });

  it('downloads an invoice as a file named after its number', async () => {
    account.invoicePdf.mockResolvedValue(new Blob(['%PDF-']));
    URL.createObjectURL = vi.fn(() => 'blob:invoice');
    URL.revokeObjectURL = vi.fn();
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    const { fixture, page } = await render(MyInvoices);

    page.querySelector('button')!.click();
    await fixture.whenStable();

    expect(account.invoicePdf).toHaveBeenCalledWith(9);
    expect((click.mock.contexts[0] as HTMLAnchorElement).download).toBe('F26-0001.pdf');
    click.mockRestore();
  });

  it('saves the details, with blank optional fields as no value', async () => {
    account.saveProfile.mockResolvedValue({ ...PROFILE, name: 'Eva' });
    const { fixture, page } = await render(MyDetails);

    write(page, 'name', ' Eva ');
    write(page, 'phone', '  ');
    page.querySelector('form.details')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    fixture.detectChanges();

    expect(account.saveProfile).toHaveBeenCalledWith({ name: 'Eva', last_name: null, phone: null });
    expect(page.querySelector('[role="status"]')?.textContent).toContain('saved');
  });

  it('saves the address only when it is complete', async () => {
    const { fixture, page } = await render(MyDetails);
    const submit = async () => {
      page.querySelector('form.address')!.dispatchEvent(new Event('submit'));
      await fixture.whenStable();
      fixture.detectChanges();
    };

    write(page, 'address', 'Calle Mayor 1');
    write(page, 'postal_code', '2900');
    write(page, 'city', 'Malaga');
    await submit();
    expect(store.saveAddress).not.toHaveBeenCalled();
    expect(page.querySelector('[role="alert"]')?.textContent).toContain('postal code');

    store.saveAddress.mockRejectedValue(new ApiError(500, 'INTERNAL', 'failed'));
    write(page, 'postal_code', '29001');
    await submit();
    expect(store.saveAddress).toHaveBeenCalledWith({
      address: 'Calle Mayor 1',
      postal_code: '29001',
      city: 'Malaga',
    });
    expect(page.querySelector('[role="status"]')).toBeNull();
    expect(page.querySelector('[role="alert"]')).not.toBeNull();
  });
});
