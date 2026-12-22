import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { ApiBillingService } from './api-billing.service';

describe('ApiBillingService', () => {
  let billing: ApiBillingService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [provideHttpClient(), provideHttpClientTesting(), ApiBillingService],
    });
    billing = TestBed.inject(ApiBillingService);
    http = TestBed.inject(HttpTestingController);
  });

  const flushMicrotasks = () => new Promise((resolve) => setTimeout(resolve));
  const customers = () => http.expectOne((request) => request.url === '/api/v1/orders/customers');

  it('offers the orders of the customer that can still get a delivery note', async () => {
    const found = billing.ordersOf(' b1 ');

    const search = customers();
    expect(search.request.params.get('q')).toBe('B1');
    search.flush([
      { id: 8, tax_id: 'B12' },
      { id: 7, tax_id: 'B1' },
    ]);
    await flushMicrotasks();
    const orders = http.expectOne((request) => request.url === '/api/v1/orders');
    expect(orders.request.params.get('customer_id')).toBe('7');
    orders.flush([
      { id: 1, status: 'registered', delivery_note_id: null },
      { id: 2, status: 'cancelled', delivery_note_id: null },
      { id: 3, status: 'delivered', delivery_note_id: 4 },
    ]);

    expect((await found).map((order) => order.id)).toEqual([1]);
  });

  it('asks for no order when no customer has that tax ID', async () => {
    const found = billing.ordersOf('B1');

    customers().flush([{ id: 8, tax_id: 'B12' }]);

    expect(await found).toEqual([]);
    http.verify();
  });
});
