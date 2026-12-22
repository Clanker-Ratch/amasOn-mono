import { TestBed } from '@angular/core/testing';
import { provideRouter, Router } from '@angular/router';
import { AuthService } from '../../auth/auth.service';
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
  function render(stub = catalogueStub(), user: object | null = null) {
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: CatalogueService, useValue: stub },
        { provide: AuthService, useValue: { user: () => user } },
      ],
    });
    const fixture = TestBed.createComponent(StoreHome);
    return { fixture, page: fixture.nativeElement as HTMLElement };
  }

  it.each([
    [{ type: 'collaborator', services: [], permissions: [] }, true],
    [{ type: 'collaborator', services: ['driver'], permissions: [] }, false],
    [{ type: 'customer', services: [], permissions: [] }, false],
    [null, false],
  ])(
    'shows the pending application notice only for a collaborator with no service',
    (user, shown) => {
      const { fixture, page } = render(catalogueStub(), user);
      fixture.detectChanges();

      expect(page.querySelector('.pending')?.textContent?.trim() ?? null).toBe(
        shown ? 'Your application is pending.' : null,
      );
    },
  );

  it('shows the featured products with their price with VAT and the categories', async () => {
    const { fixture, page } = render();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(page.querySelector('app-product-card')!.textContent).toContain('Olive oil');
    expect(page.textContent).toContain('€12.10');
    const food = [...page.querySelectorAll('.categories a')].find((a) => a.textContent === 'Food');
    expect(food!.getAttribute('href')).toBe('/store/catalogue?category=3');
  });

  it('shows the latest products when none is featured', async () => {
    const all = Array.from({ length: 10 }, (_, i) => ({ ...OIL, id: i + 1, name: `P${i + 1}` }));
    const { fixture, page } = render(
      catalogueStub({ featured: async () => [], search: async () => all }),
    );
    await fixture.whenStable();
    fixture.detectChanges();

    expect(page.querySelector('h2')!.textContent).toBe('Latest products');
    const names = [...page.querySelectorAll('app-product-card .name')].map((n) => n.textContent);
    expect(names).toEqual(['P10', 'P9', 'P8', 'P7', 'P6', 'P5', 'P4', 'P3']);
  });

  it('opens the shipping services, with a tracking box that needs no account', () => {
    const { fixture, page } = render();
    fixture.detectChanges();

    const form = page.querySelector('.services form')!;
    expect(form.getAttribute('action')).toBe('track/');
    expect(form.getAttribute('method')).toBe('get');
    expect(form.querySelector('input')!.name).toBe('code');
    const links = [...page.querySelectorAll('.services a')].map((a) => a.getAttribute('href'));
    expect(links).toEqual(['/send', '/collaborate']);
  });

  it('sends a search to the catalogue', async () => {
    const { fixture, page } = render();
    await fixture.whenStable();
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);
    const input = page.querySelector<HTMLInputElement>('input[type=search]')!;
    input.value = '  oil ';
    input.dispatchEvent(new Event('input'));
    page.querySelector('form[role=search]')!.dispatchEvent(new Event('submit'));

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
