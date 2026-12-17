import { Injectable } from '@angular/core';
import { CatalogueProduct, CatalogueQuery, CatalogueService, Category } from './catalogue.service';

const CATEGORIES: readonly Category[] = [
  { id: 1, name: 'Home' },
  { id: 2, name: 'Electronics' },
  { id: 3, name: 'Food' },
];

const [HOME, ELECTRONICS, FOOD] = CATEGORIES;

/**
 * Made-up products, with the flags the API filters on: `active`, whether the
 * seller's agreement is in force, and whether the product is featured.
 */
const SAMPLE_PRODUCTS: readonly (CatalogueProduct & {
  readonly active: boolean;
  readonly agreement_in_force: boolean;
  readonly featured: boolean;
})[] = [
  {
    id: 1,
    reference: 'CER-001',
    name: 'Handmade ceramic mug',
    description: 'A 350 ml mug glazed by hand in Málaga. Dishwasher safe.',
    price_cents: 1200,
    vat_rate: 21,
    category: HOME,
    seller: 'Cerámica Larios',
    in_stock: true,
    active: true,
    agreement_in_force: true,
    featured: true,
  },
  {
    id: 2,
    reference: 'AUD-010',
    name: 'Wireless earphones',
    description: 'Bluetooth earphones with a charging case and 20 hours of battery.',
    price_cents: 3990,
    vat_rate: 21,
    category: ELECTRONICS,
    seller: 'Tecno Teatinos',
    in_stock: true,
    active: true,
    agreement_in_force: true,
    featured: true,
  },
  {
    id: 3,
    reference: 'OIL-500',
    name: 'Extra virgin olive oil 500 ml',
    description: 'Cold-pressed oil from the Axarquía.',
    price_cents: 850,
    vat_rate: 4,
    category: FOOD,
    seller: 'Almazara del Sur',
    in_stock: true,
    active: true,
    agreement_in_force: true,
    featured: true,
  },
  {
    id: 4,
    reference: 'CAB-USB',
    name: 'USB-C cable 2 m',
    description: null,
    price_cents: 790,
    vat_rate: 21,
    category: ELECTRONICS,
    seller: 'Tecno Teatinos',
    in_stock: false,
    active: true,
    agreement_in_force: true,
    featured: false,
  },
  {
    id: 5,
    reference: 'LIN-TBL',
    name: 'Linen tablecloth',
    description: 'A 150 x 250 cm tablecloth in natural linen.',
    price_cents: 2900,
    vat_rate: 21,
    category: HOME,
    seller: 'Cerámica Larios',
    in_stock: true,
    active: true,
    agreement_in_force: true,
    featured: false,
  },
  {
    id: 6,
    reference: 'OLD-001',
    name: 'Withdrawn lamp',
    description: 'Taken off the marketplace.',
    price_cents: 4500,
    vat_rate: 21,
    category: HOME,
    seller: 'Cerámica Larios',
    in_stock: true,
    active: false,
    agreement_in_force: true,
    featured: true,
  },
  {
    id: 7,
    reference: 'SUS-001',
    name: 'Honey from a suspended seller',
    description: 'Its seller has no agreement in force.',
    price_cents: 600,
    vat_rate: 4,
    category: FOOD,
    seller: 'Miel Suspendida',
    in_stock: true,
    active: true,
    agreement_in_force: false,
    featured: true,
  },
];

// TODO: add the API implementation once the API has the public catalogue endpoints (#237).
/** Sample products until the public catalogue routes exist in the API. */
@Injectable()
export class FakeCatalogueService extends CatalogueService {
  async featured(): Promise<CatalogueProduct[]> {
    return forSale()
      .filter((product) => product.featured)
      .map(publicFields);
  }

  async search({ text, categoryId }: CatalogueQuery): Promise<CatalogueProduct[]> {
    const needle = text?.trim().toLocaleLowerCase() ?? '';
    return forSale()
      .filter((product) => categoryId === undefined || product.category?.id === categoryId)
      .filter(
        (product) =>
          !needle ||
          product.name.toLocaleLowerCase().includes(needle) ||
          (product.description?.toLocaleLowerCase().includes(needle) ?? false),
      )
      .map(publicFields);
  }

  async categories(): Promise<Category[]> {
    return [...CATEGORIES];
  }

  async product(id: number): Promise<CatalogueProduct | null> {
    const product = forSale().find((candidate) => candidate.id === id);
    return product ? publicFields(product) : null;
  }
}

function forSale() {
  return SAMPLE_PRODUCTS.filter((product) => product.active && product.agreement_in_force);
}

function publicFields({
  active: _active,
  agreement_in_force: _agreement,
  featured: _featured,
  ...product
}: (typeof SAMPLE_PRODUCTS)[number]): CatalogueProduct {
  return product;
}
