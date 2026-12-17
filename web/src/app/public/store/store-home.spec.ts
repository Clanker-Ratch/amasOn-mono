import { TestBed } from '@angular/core/testing';
import { provideRouter, Router } from '@angular/router';
import { CatalogueProduct, CatalogueService, Category } from './catalogue.service';
import { StoreHome } from './store-home';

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

describe('StoreHome', () => {
  function render(stub = catalogueStub()) {
    TestBed.configureTestingModule({
      providers: [provideRouter([]), { provide: CatalogueService, useValue: stub }],
    });
    const fixture = TestBed.createComponent(StoreHome);
    return { fixture, page: fixture.nativeElement as HTMLElement };
  }

  it('shows the featured products with their price with VAT and the categories', async () => {
    const { fixture, page } = render();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(page.querySelector('app-product-card')!.textContent).toContain('Olive oil');
    expect(page.textContent).toContain('€12.10');
    const food = [...page.querySelectorAll('.categories a')].find((a) => a.textContent === 'Food');
    expect(food!.getAttribute('href')).toBe('/store/catalogue?category=3');
  });

  it('sends a search to the catalogue', async () => {
    const { fixture, page } = render();
    await fixture.whenStable();
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);
    const input = page.querySelector<HTMLInputElement>('input[type=search]')!;
    input.value = '  oil ';
    input.dispatchEvent(new Event('input'));
    page.querySelector('form')!.dispatchEvent(new Event('submit'));

    expect(navigate).toHaveBeenCalledWith(['/store/catalogue'], { queryParams: { q: 'oil' } });
  });

  it('shows an error when the store cannot load', async () => {
    const { fixture, page } = render(
      catalogueStub({ featured: () => Promise.reject(new Error()) }),
    );
    await fixture.whenStable();
    fixture.detectChanges();

    expect(page.querySelector('[role=alert]')!.textContent).toContain('Could not load the store');
  });
});
