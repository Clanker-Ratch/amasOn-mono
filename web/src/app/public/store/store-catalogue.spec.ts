import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { AuthService } from '../../auth/auth.service';
import { CatalogueProduct, CatalogueService, Category } from './catalogue.service';
import { StoreCatalogue } from './store-catalogue';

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

describe('StoreCatalogue', () => {
  function render(stub = catalogueStub()) {
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AuthService, useValue: { user: () => null } },
        { provide: CatalogueService, useValue: stub },
      ],
    });
    const fixture = TestBed.createComponent(StoreCatalogue);
    return { fixture, stub, page: fixture.nativeElement as HTMLElement };
  }

  it('searches with the text and the category of the address', async () => {
    const { fixture, stub, page } = render();
    fixture.componentRef.setInput('q', 'oil');
    fixture.componentRef.setInput('category', '3');
    await fixture.whenStable();
    fixture.detectChanges();

    expect(stub.search).toHaveBeenLastCalledWith({ text: 'oil', categoryId: 3 });
    expect(page.querySelector('h1')!.textContent).toContain('Food');
    expect(page.querySelector('[role=status]')!.textContent).toContain('1 product');
    expect(page.querySelector('.categories a.selected')!.textContent).toBe('Food');
  });

  it('ignores a category that is not a valid id', async () => {
    const { fixture, stub } = render();
    fixture.componentRef.setInput('category', 'abc');
    await fixture.whenStable();

    expect(stub.search).toHaveBeenLastCalledWith({ text: undefined, categoryId: undefined });
  });

  it('says so when nothing matches', async () => {
    const { fixture, page } = render(catalogueStub({ search: async () => [] }));
    await fixture.whenStable();
    fixture.detectChanges();

    expect(page.textContent).toContain('No products match your search.');
  });

  it('keeps the latest search when an older one answers last', async () => {
    let answerFirst!: (products: CatalogueProduct[]) => void;
    const first = new Promise<CatalogueProduct[]>((resolve) => (answerFirst = resolve));
    const stub = catalogueStub();
    stub.search.mockImplementationOnce(() => first).mockImplementationOnce(async () => []);
    const { fixture, page } = render(stub);
    fixture.componentRef.setInput('q', 'a');
    fixture.detectChanges();
    fixture.componentRef.setInput('q', 'b');
    await fixture.whenStable();
    answerFirst([OIL]);
    await fixture.whenStable();
    fixture.detectChanges();

    expect(page.textContent).toContain('No products match your search.');
  });
});
