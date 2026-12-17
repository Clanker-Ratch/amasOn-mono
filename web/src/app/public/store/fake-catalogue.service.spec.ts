import { FakeCatalogueService } from './fake-catalogue.service';

describe('FakeCatalogueService', () => {
  const catalogue = new FakeCatalogueService();

  it('features only products for sale, without the internal flags', async () => {
    const featured = await catalogue.featured();

    const names = featured.map((product) => product.name);
    expect(names).toContain('Handmade ceramic mug');
    expect(names).not.toContain('Withdrawn lamp');
    expect(names).not.toContain('Honey from a suspended seller');
    expect(featured.every((product) => !('featured' in product) && !('active' in product))).toBe(
      true,
    );
  });

  it('searches by text in the name or description, ignoring case', async () => {
    const byName = await catalogue.search({ text: 'MUG' });
    const byDescription = await catalogue.search({ text: 'axarquía' });

    expect(byName.map((product) => product.id)).toEqual([1]);
    expect(byDescription.map((product) => product.id)).toEqual([3]);
  });

  it('filters by category and never returns a seller without an agreement in force', async () => {
    const food = await catalogue.search({ categoryId: 3 });

    expect(food.map((product) => product.name)).toEqual(['Extra virgin olive oil 500 ml']);
  });

  it('returns null for a product that is not for sale', async () => {
    expect(await catalogue.product(6)).toBeNull();
    expect(await catalogue.product(999)).toBeNull();
    expect((await catalogue.product(2))?.name).toBe('Wireless earphones');
  });
});
