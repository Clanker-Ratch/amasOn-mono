import { TestBed } from '@angular/core/testing';
import { ApiError } from '../api/api-error';
import { SellerProducts, toCents } from './seller-products';
import { SellerProduct, SellerProductsService } from './seller-products.service';

const HONEY: SellerProduct = {
  id: 4,
  reference: 'HON-1',
  name: 'Honey',
  description: null,
  price_cents: 650,
  vat_rate: 10,
  weight_g: 500,
  length_cm: 15,
  width_cm: 10,
  height_cm: 12,
  stock: 12,
  active: true,
};

describe('toCents', () => {
  it('reads euros with a point or a comma', () => {
    expect(toCents('6.5')).toBe(650);
    expect(toCents('6,50')).toBe(650);
    expect(toCents('abc')).toBeNull();
    expect(toCents('1.234')).toBeNull();
  });
});

describe('SellerProducts', () => {
  let service: {
    list: ReturnType<typeof vi.fn>;
    create: ReturnType<typeof vi.fn>;
    update: ReturnType<typeof vi.fn>;
  };

  async function open() {
    const fixture = TestBed.createComponent(SellerProducts);
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture;
  }

  function type(root: HTMLElement, control: string, value: string) {
    const input = root.querySelector<HTMLInputElement>(`[formControlName="${control}"]`)!;
    input.value = value;
    input.dispatchEvent(new Event('input'));
  }

  function button(root: HTMLElement, text: string) {
    return Array.from(root.querySelectorAll('button')).find((b) => b.textContent!.includes(text))!;
  }

  beforeEach(() => {
    service = {
      list: vi.fn().mockResolvedValue([HONEY]),
      create: vi.fn().mockResolvedValue(HONEY),
      update: vi.fn().mockResolvedValue(HONEY),
    };
    TestBed.configureTestingModule({
      providers: [{ provide: SellerProductsService, useValue: service }],
    });
  });

  it('lists the products', async () => {
    const fixture = await open();
    expect(fixture.nativeElement.textContent).toContain('Honey');
    expect(fixture.nativeElement.textContent).toContain('On sale');
  });

  it('publishes a product with its price in cents', async () => {
    const fixture = await open();
    const root: HTMLElement = fixture.nativeElement;
    button(root, 'Publish a product').click();
    fixture.detectChanges();
    type(root, 'reference', 'JAM-1');
    type(root, 'name', 'Jam');
    type(root, 'price', '3,20');
    type(root, 'length_cm', '20');
    type(root, 'width_cm', '10');
    type(root, 'height_cm', '15');
    fixture.detectChanges();
    root.querySelector('form')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();

    expect(service.create).toHaveBeenCalledWith({
      reference: 'JAM-1',
      name: 'Jam',
      description: null,
      price_cents: 320,
      vat_rate: 21,
      weight_g: null,
      length_cm: 20,
      width_cm: 10,
      height_cm: 15,
      stock: null,
    });
    expect(service.list).toHaveBeenCalledTimes(2);
  });

  it('does not send an invalid form', async () => {
    const fixture = await open();
    const root: HTMLElement = fixture.nativeElement;
    button(root, 'Publish a product').click();
    fixture.detectChanges();
    root.querySelector('form')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(service.create).not.toHaveBeenCalled();
    expect(root.querySelector('[role="alert"]')).not.toBeNull();
  });

  it('explains when there is no agreement in force', async () => {
    service.update.mockRejectedValue(new ApiError(409, 'NO_AGREEMENT_IN_FORCE', 'x'));
    const fixture = await open();
    const root: HTMLElement = fixture.nativeElement;
    button(root, 'Edit').click();
    fixture.detectChanges();
    root.querySelector('form')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(root.querySelector('[role="alert"]')!.textContent).toContain('agreement in force');
    expect(service.update.mock.calls[0][0]).toBe(4);
  });

  it('chooses the VAT from the Spanish rates', async () => {
    const fixture = await open();
    const root: HTMLElement = fixture.nativeElement;
    button(root, 'Edit').click();
    fixture.detectChanges();
    const select = root.querySelector<HTMLSelectElement>('select[formControlName="vat_rate"]')!;
    expect(Array.from(select.options).map((o) => o.value)).toEqual(['21', '10', '4', '0']);
    expect(select.value).toBe('10');
    select.value = '4';
    select.dispatchEvent(new Event('change'));
    root.querySelector('form')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    expect(service.update.mock.calls[0][1]).toMatchObject({ vat_rate: 4 });
  });

  it('takes a product off sale', async () => {
    const fixture = await open();
    button(fixture.nativeElement, 'Take off sale').click();
    await fixture.whenStable();
    expect(service.update).toHaveBeenCalledWith(4, { active: false });
  });
});
