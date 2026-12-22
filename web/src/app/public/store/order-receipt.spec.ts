import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { ApiError } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { OrderReceipt, StoreOrdersService } from './store-orders.service';
import { ORDER_POLL_MS, StoreOrderReceipt } from './order-receipt';

const ORDER: OrderReceipt = {
  order: { id: 5, number: 'W-ABC', status: 'registered', total_cents: 2420 },
  shipment: { tracking_code: 'AMS-1', amount_cents: 290 },
  shipping_cents: 351,
  total_cents: 2771,
  payment_status: 'pending',
  payment_matches_total: true,
};
const URL = 'https://demo.example/api/v1/payments/redsys/checkout/123?proof=fixture';

describe('StoreOrderReceipt', () => {
  afterEach(() => vi.useRealTimers());

  function render(
    receipt = vi.fn().mockResolvedValue(ORDER),
    paymentLink = vi.fn().mockResolvedValue(URL),
  ) {
    const service = { place: vi.fn(), receipt, paymentLink };
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AuthService, useValue: { user: signal({ type: 'customer', permissions: [] }) } },
        { provide: StoreOrdersService, useValue: service },
      ],
    });
    const fixture = TestBed.createComponent(StoreOrderReceipt);
    fixture.componentRef.setInput('id', '5');
    fixture.detectChanges();
    return { fixture, service, page: fixture.nativeElement as HTMLElement };
  }

  it('shows the shipping-inclusive amount and a payment link without claiming the order was paid', async () => {
    const { fixture, service, page } = render();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(page.textContent).toContain('Pay with Redsys');
    });
    expect(service.paymentLink).toHaveBeenCalledWith(5);
    expect(page.textContent).toContain('W-ABC');
    expect(page.textContent).toContain('€3.51');
    expect(page.textContent).toContain('€27.71');
    expect(page.textContent).toContain('AMS-1');
    expect(page.textContent).toContain('Waiting for payment');
    expect(page.textContent).not.toContain('Payment confirmed');
    const link = [...page.querySelectorAll('a')].find((item) =>
      item.textContent?.includes('Pay with Redsys'),
    );
    expect(link?.href).toBe(URL);
    expect(link?.target).toBe('_blank');
    expect(service.place).not.toHaveBeenCalled();
  });

  it('displays the tracking code of every seller shipment', async () => {
    const receipt = vi.fn().mockResolvedValue({
      ...ORDER,
      shipments: [ORDER.shipment!, { tracking_code: 'AMS-2', amount_cents: 590 }],
      shipping_cents: 1065,
      total_cents: 3485,
    });
    const { fixture, page } = render(receipt);
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(page.textContent).toContain('AMS-1');
      expect(page.textContent).toContain('AMS-2');
      expect(page.textContent).toContain('€34.85');
    });
  });

  it('polls until payment and then the deferred tracking code are confirmed', async () => {
    vi.useFakeTimers();
    const receipt = vi
      .fn()
      .mockResolvedValueOnce({ ...ORDER, shipment: null })
      .mockResolvedValueOnce({
        ...ORDER,
        payment_status: 'collected',
        shipment: null,
      })
      .mockResolvedValueOnce({
        ...ORDER,
        order: { ...ORDER.order, status: 'in_logistics' },
        payment_status: 'collected',
        shipment: null,
      })
      .mockResolvedValue({
        ...ORDER,
        order: { ...ORDER.order, status: 'in_logistics' },
        payment_status: 'collected',
      });
    const { fixture, page, service } = render(receipt);
    await vi.advanceTimersByTimeAsync(0);
    fixture.detectChanges();
    expect(page.textContent).toContain('Waiting for payment');
    expect(page.textContent).not.toContain('AMS-1');

    await vi.advanceTimersByTimeAsync(ORDER_POLL_MS);
    fixture.detectChanges();
    expect(page.textContent).toContain('Payment confirmed');
    expect(page.textContent).toContain('tracking code will appear');
    expect(page.textContent).not.toContain('Pay with Redsys');

    await vi.advanceTimersByTimeAsync(ORDER_POLL_MS);
    fixture.detectChanges();
    expect(page.textContent).toContain('Your order has been accepted.');
    expect(page.textContent).toContain('tracking code will appear');
    expect(page.textContent).not.toContain('AMS-1');

    await vi.advanceTimersByTimeAsync(ORDER_POLL_MS);
    fixture.detectChanges();
    expect(page.textContent).toContain('AMS-1');
    await vi.advanceTimersByTimeAsync(ORDER_POLL_MS);
    expect(service.receipt).toHaveBeenCalledTimes(4);
    expect(service.paymentLink).toHaveBeenCalledTimes(1);
  });

  it('retries payment-link creation without creating a duplicate order', async () => {
    const paymentLink = vi
      .fn()
      .mockRejectedValueOnce(new ApiError(503, 'UNAVAILABLE', 'Redsys unavailable'))
      .mockResolvedValue(URL);
    const { fixture, service, page } = render(undefined, paymentLink);
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(page.textContent).toContain('Redsys unavailable');
    });
    [...page.querySelectorAll('button')]
      .find((button) => button.textContent?.includes('Prepare payment'))!
      .click();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(page.textContent).toContain('Pay with Redsys');
    });
    expect(service.paymentLink).toHaveBeenCalledTimes(2);
    expect(service.place).not.toHaveBeenCalled();
  });

  it('does not trust an unsafe URL', async () => {
    const paymentLink = vi.fn().mockResolvedValue('javascript:alert(1)');
    const { fixture, page } = render(undefined, paymentLink);
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(page.textContent).toContain('Could not open Redsys');
    });
    expect(page.textContent).not.toContain('Pay with Redsys');
  });

  it('does not confirm or retry a collected payment for a different amount', async () => {
    const { fixture, page, service } = render(
      vi
        .fn()
        .mockResolvedValue({ ...ORDER, payment_status: 'collected', payment_matches_total: false }),
    );
    await fixture.whenStable();
    fixture.detectChanges();
    expect(page.textContent).toContain('does not match the order total');
    expect(page.textContent).not.toContain('Payment confirmed');
    expect(service.paymentLink).not.toHaveBeenCalled();
  });

  it('stops polling when the receipt page is closed', async () => {
    vi.useFakeTimers();
    const { fixture, service } = render();
    await vi.advanceTimersByTimeAsync(0);
    fixture.destroy();
    await vi.advanceTimersByTimeAsync(ORDER_POLL_MS * 3);
    expect(service.receipt).toHaveBeenCalledTimes(1);
  });

  it('does not start a payment for an order that belongs to another customer', async () => {
    const { fixture, page, service } = render(
      vi.fn().mockRejectedValue(new ApiError(404, 'NOT_FOUND', 'Order not found')),
    );
    await fixture.whenStable();
    fixture.detectChanges();
    expect(page.textContent).toContain('It does not exist');
    expect(service.paymentLink).not.toHaveBeenCalled();
  });
});
