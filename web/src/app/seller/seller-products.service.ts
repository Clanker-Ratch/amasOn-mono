/**
 * A seller's own products (SEL-01): `GET/POST /api/v1/seller/products` and
 * `PATCH .../{id}` in `docs/specification.md`. Components depend on this
 * class only; `app.config.ts` decides which implementation runs.
 */
export abstract class SellerProductsService {
  /** Every product of the seller, on sale or not, by name. */
  abstract list(): Promise<SellerProduct[]>;
  /** Publishes a product; it is on sale at once. Needs an agreement in force. */
  abstract create(product: NewProduct): Promise<SellerProduct>;
  /** Changes only the fields sent; `null` clears the optional ones. */
  abstract update(id: number, changes: ProductChanges): Promise<SellerProduct>;
}

export interface SellerProduct {
  readonly id: number;
  readonly reference: string;
  readonly name: string;
  readonly description: string | null;
  readonly price_cents: number;
  readonly vat_rate: number;
  readonly weight_g: number | null;
  readonly length_cm: number | null;
  readonly width_cm: number | null;
  readonly height_cm: number | null;
  readonly stock: number | null;
  readonly active: boolean;
}

export interface NewProduct {
  readonly reference: string;
  readonly name: string;
  readonly price_cents: number;
  readonly description?: string | null;
  readonly vat_rate?: number;
  readonly weight_g?: number | null;
  readonly length_cm?: number | null;
  readonly width_cm?: number | null;
  readonly height_cm?: number | null;
  readonly stock?: number | null;
}

export type ProductChanges = Partial<Omit<SellerProduct, 'id' | 'reference'>>;
