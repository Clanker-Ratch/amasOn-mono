import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { AuthService } from '../../auth/auth.service';
import { ApiError } from '../../api/api-error';
import { ParcelReceipt, RECEIPT_POLL_MS } from './parcel-receipt';
import { PrepaidShipmentsService, Receipt } from './prepaid-shipments.service';

const RECEIPT: Receipt = {
  tracking_code: 'AMS-000123',
  drop_off_code: 'QR-AMS-000123',
  status: 'awaiting_drop_off',
  amount_cents: 650,
  paid_at: '2026-12-17T12:00:00+01:00',
  recipient_city: 'Sevilla',
  collect_at_sender: false,
  delivery_point: null,
  drop_off_point: {
    name: 'Papelería Teatinos',
    address: 'Bulevar Louis Pasteur 25',
    postal_code: '29010',
    city: 'Málaga',
  },
};

/** As the API answers it: it also sends the old `pickup_point`, a copy of the drop-off point. */
const API_RECEIPT = { ...RECEIPT, pickup_point: RECEIPT.drop_off_point };

describe('ParcelReceipt', () => {
  afterEach(() => vi.useRealTimers());

  function render(receipt: () => Promise<Receipt | null>) {
    const service = { quote: vi.fn(), prepay: vi.fn(), receipt: vi.fn(receipt) };
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AuthService, useValue: { user: () => null } },
        { provide: PrepaidShipmentsService, useValue: service },
      ],
    });
    const fixture = TestBed.createComponent(ParcelReceipt);
    fixture.componentRef.setInput('code', 'AMS-000123');
    return { fixture, service, page: fixture.nativeElement as HTMLElement };
  }

  it('shows the drop-off code, the amount, the drop-off point and the destination', async () => {
    const { fixture, service, page } = render(async () => API_RECEIPT);
    fixture.detectChanges();
    await vi.waitFor(() => expect(page.querySelector('.receipt')).not.toBeNull());
    await fixture.whenStable();

    expect(service.receipt).toHaveBeenCalledWith('AMS-000123');
    expect(page.querySelector('.tracking-code')!.textContent).toContain('QR-AMS-000123');
    expect(page.textContent).toContain('6.50');
    expect(page.textContent).toContain('when you drop the parcel');
    expect(page.textContent).toMatch(
      /Drop-off point\s*Papelería Teatinos, Bulevar Louis Pasteur 25/,
    );
    expect(page.textContent).toMatch(/Destination\s*Recipient's address, Sevilla/);
    expect(page.querySelector('img[alt^="QR code"]')!.getAttribute('src')).toMatch(
      /^data:image\/svg\+xml/,
    );
  });

  it('says that the parcel is collected and at which point it is delivered', async () => {
    const { fixture, page } = render(async () => ({
      ...RECEIPT,
      collect_at_sender: true,
      drop_off_point: null,
      delivery_point: RECEIPT.drop_off_point,
    }));
    fixture.detectChanges();
    await vi.waitFor(() => expect(page.querySelector('.receipt')).not.toBeNull());
    await fixture.whenStable();

    expect(page.textContent).toContain('to the driver who collects the parcel');
    expect(page.textContent).toMatch(/Collection\s*At the sender's address/);
    expect(page.textContent).toMatch(/Destination\s*Papelería Teatinos/);
    expect(page.textContent).not.toContain('Drop-off point');
  });

  it('waits for the payment and asks again until it is confirmed', async () => {
    vi.useFakeTimers();
    let paid = false;
    const { fixture, service, page } = render(async () => (paid ? RECEIPT : null));
    fixture.detectChanges();
    await vi.advanceTimersByTimeAsync(0);
    fixture.detectChanges();

    expect(page.textContent).toContain('Waiting for the payment');
    expect(service.receipt).toHaveBeenCalledTimes(1);

    paid = true;
    await vi.advanceTimersByTimeAsync(RECEIPT_POLL_MS);
    expect(service.receipt).toHaveBeenCalledTimes(2);
    vi.useRealTimers();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(page.querySelector('.receipt')).not.toBeNull();
    });
  });

  it('stops asking when the page is left', async () => {
    vi.useFakeTimers();
    const { fixture, service } = render(async () => null);
    fixture.detectChanges();
    await vi.advanceTimersByTimeAsync(0);
    fixture.destroy();
    await vi.advanceTimersByTimeAsync(RECEIPT_POLL_MS * 3);

    expect(service.receipt).toHaveBeenCalledTimes(1);
  });

  it('shows the API error, such as a shipment of another customer', async () => {
    const { fixture, page } = render(async () => {
      throw new ApiError(404, 'NOT_FOUND', 'Shipment not found');
    });
    fixture.detectChanges();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(page.querySelector('.error')!.textContent).toContain('It does not exist');
    });
  });
});
