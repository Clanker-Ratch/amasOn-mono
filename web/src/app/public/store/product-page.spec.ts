import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { AuthService } from '../../auth/auth.service';
import { CatalogueProduct, CatalogueService, Category } from './catalogue.service';
import { CartService } from './cart.service';
import { ProductPage } from './product-page';

const FOOD: Category = { id: 3, name: 'Food' };

const OIL: CatalogueProduct = {
  id: 3,
  reference: 'OIL-500',
  name: 'Olive oil',
  description: 'Cold-pressed.',
  price_cents: 1000,
  vat_rate: 21,
  category: FOOD,
  seller: 'Almazara del Sur',
  in_stock: true,
};

/** A stand-in for the catalogue with every method mocked. */
function catalogueStub(overrides: Partial<Record<string, () => Promise<unknown>>> = {}) {
  return {
    featured: vi.fn(async () => [OIL]),
    search: vi.fn(async () => [OIL]),
    categories: vi.fn(async () => [FOOD]),
    product: vi.fn(async () => OIL),
    ...overrides,
  };
}

describe('ProductPage', () => {
  function render(id: string, stub = catalogueStub()) {
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AuthService, useValue: { user: () => null } },
        { provide: CatalogueService, useValue: stub },
      ],
    });
    const fixture = TestBed.createComponent(ProductPage);
    fixture.componentRef.setInput('id', id);
    return { fixture, stub, page: fixture.nativeElement as HTMLElement };
  }

  it('shows the product with its seller, price with VAT and category', async () => {
    const { fixture, stub, page } = render('3');
    await fixture.whenStable();
    fixture.detectChanges();

    expect(stub.product).toHaveBeenCalledWith(3);
    expect(page.querySelector('h1')!.textContent).toBe('Olive oil');
    expect(page.textContent).toContain('Sold by Almazara del Sur');
    expect(page.querySelector('.price')!.textContent).toBe('€12.10');
    expect(page.textContent).toContain('In stock');
    expect(page.querySelector('a[href="/store/catalogue?category=3"]')).not.toBeNull();
  });

  it('adds the product to the cart', async () => {
    localStorage.clear();
    const { fixture, page } = render('3');
    await fixture.whenStable();
    fixture.detectChanges();

    page.querySelector<HTMLButtonElement>('article button')!.click();
    fixture.detectChanges();

    expect(TestBed.inject(CartService).count()).toBe(1);
    expect(page.querySelector('[role="status"] a')!.textContent).toContain('See the cart (1)');
    localStorage.clear();
  });

  it('says the product is not for sale when the catalogue does not have it', async () => {
    const { fixture, page } = render('9', catalogueStub({ product: async () => null }));
    await fixture.whenStable();
    fixture.detectChanges();

    expect(page.querySelector('h1')!.textContent).toBe('Product not found');
  });

  it('does not ask the catalogue for a malformed id', async () => {
    const { fixture, stub, page } = render('abc');
    await fixture.whenStable();
    fixture.detectChanges();

    expect(stub.product).not.toHaveBeenCalled();
    expect(page.querySelector('h1')!.textContent).toBe('Product not found');
  });
});
