/**
 * The public store catalogue (PUB-05), browsed without logging in. It follows
 * the four public endpoints of MKT-04 (#237): featured products, search with
 * an optional category, the categories and one product. The API only returns
 * products of sellers with an agreement in force. Components depend on this
 * class only; `app.config.ts` decides which implementation runs.
 */
export abstract class CatalogueService {
  /** The products the store home shows. */
  abstract featured(): Promise<CatalogueProduct[]>;

  /** Products whose name or description contains `text`, in one category when it is given. */
  abstract search(query: CatalogueQuery): Promise<CatalogueProduct[]>;

  abstract categories(): Promise<Category[]>;

  /** Null when the product does not exist or is no longer for sale. */
  abstract product(id: number): Promise<CatalogueProduct | null>;
}

export interface CatalogueQuery {
  readonly text?: string;
  readonly categoryId?: number;
}

export interface Category {
  readonly id: number;
  readonly name: string;
}

/** The public fields of a marketplace product: never its stock, cost or commission. */
export interface CatalogueProduct {
  readonly id: number;
  readonly reference: string;
  readonly name: string;
  readonly description: string | null;
  /** Price before VAT, in cents, as `product.price_cents`. */
  readonly price_cents: number;
  /** As `product.vat_rate`, for example 21.00. */
  readonly vat_rate: number;
  readonly category: Category | null;
  /** The seller's public name. */
  readonly seller: string;
  readonly in_stock: boolean;
}

/** The price a visitor pays: the net price plus its VAT, rounded to the cent. */
export function priceWithVat(product: Pick<CatalogueProduct, 'price_cents' | 'vat_rate'>): number {
  return Math.round(product.price_cents * (1 + product.vat_rate / 100));
}
