import { CurrencyPipe } from '@angular/common';
import { Component, inject, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { ApiError, errorMessage } from '../api/api-error';
import {
  NewProduct,
  ProductChanges,
  SellerProduct,
  SellerProductsService,
} from './seller-products.service';

// Our words for the API's conflicts; anything else shows the API's message.
const CONFLICTS: Record<string, string> = {
  NO_AGREEMENT_IN_FORCE: $localize`You need a sales agreement in force to publish or edit products.`,
  REFERENCE_TAKEN: $localize`Another product already uses this reference.`,
  PRODUCT_INACTIVE: $localize`This product is off the marketplace and cannot be put back on sale. Publish it anew.`,
};

/** Euros typed by the user to cents, or null if it is not an amount with up to two decimals. */
export function toCents(text: string): number | null {
  const value = text.trim().replace(',', '.');
  if (!/^\d+(\.\d{1,2})?$/.test(value)) return null;
  return Math.round(Number(value) * 100);
}

/**
 * The seller's products (SEL-01): list, publish and edit them. The API only
 * lets a seller with an agreement in force publish or edit.
 */
/** The Spanish VAT rates a product can have (PO, December 18, 2026). */
const VAT_RATES = [
  { value: '21', label: $localize`21 % (general)` },
  { value: '10', label: $localize`10 % (reduced)` },
  { value: '4', label: $localize`4 % (super-reduced)` },
  { value: '0', label: $localize`0 % (exempt)` },
] as const;

@Component({
  selector: 'app-seller-products',
  imports: [ReactiveFormsModule, CurrencyPipe],
  templateUrl: './seller-products.html',
  styleUrl: './seller-products.css',
  host: { class: 'brand-store' },
})
export class SellerProducts {
  private readonly products = inject(SellerProductsService);
  private readonly fb = inject(NonNullableFormBuilder);

  protected readonly list = signal<SellerProduct[] | null>(null);
  /** The product being edited, or `'new'` for the publish form. */
  protected readonly editing = signal<SellerProduct | 'new' | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly busy = signal(false);
  protected readonly vatRates = VAT_RATES;
  protected readonly onSale = $localize`On sale`;
  protected readonly offSale = $localize`Off sale`;

  // Limits of the product table, which the API checks again.
  protected readonly form = this.fb.group({
    reference: ['', [Validators.required, Validators.maxLength(40)]],
    name: ['', [Validators.required, Validators.maxLength(150)]],
    description: [''],
    price: ['', [Validators.required, Validators.pattern(/^\s*\d+([.,]\d{1,2})?\s*$/)]],
    vat_rate: ['21', Validators.required],
    weight_g: ['', Validators.pattern(/^[1-9]\d*$/)],
    length_cm: ['', [Validators.pattern(/^[1-9]\d*$/), Validators.max(32767)]],
    width_cm: ['', [Validators.pattern(/^[1-9]\d*$/), Validators.max(32767)]],
    height_cm: ['', [Validators.pattern(/^[1-9]\d*$/), Validators.max(32767)]],
    stock: ['', Validators.pattern(/^\d+$/)],
  });

  constructor() {
    void this.load();
  }

  protected startNew(): void {
    this.form.reset({ vat_rate: '21' });
    this.form.controls.reference.enable();
    this.editing.set('new');
    this.error.set(null);
  }

  protected edit(product: SellerProduct): void {
    this.form.reset({
      reference: product.reference,
      name: product.name,
      description: product.description ?? '',
      price: (product.price_cents / 100).toFixed(2),
      vat_rate: String(product.vat_rate),
      weight_g: product.weight_g?.toString() ?? '',
      length_cm: product.length_cm?.toString() ?? '',
      width_cm: product.width_cm?.toString() ?? '',
      height_cm: product.height_cm?.toString() ?? '',
      stock: product.stock?.toString() ?? '',
    });
    // The reference is fixed once published.
    this.form.controls.reference.disable();
    this.editing.set(product);
    this.error.set(null);
  }

  protected cancel(): void {
    this.editing.set(null);
    this.error.set(null);
  }

  protected async save(): Promise<void> {
    const target = this.editing();
    if (target === null) return;
    if (this.form.invalid || toCents(this.form.controls.price.value) === null) {
      this.form.markAllAsTouched();
      this.error.set($localize`Fill in the fields marked in red.`);
      return;
    }
    await this.run(async () => {
      const value = this.form.getRawValue();
      const common = {
        name: value.name.trim(),
        description: value.description.trim() || null,
        price_cents: toCents(value.price)!,
        vat_rate: Number(value.vat_rate),
        weight_g: value.weight_g ? Number(value.weight_g) : null,
        length_cm: value.length_cm ? Number(value.length_cm) : null,
        width_cm: value.width_cm ? Number(value.width_cm) : null,
        height_cm: value.height_cm ? Number(value.height_cm) : null,
        stock: value.stock ? Number(value.stock) : null,
      };
      if (target === 'new') {
        const product: NewProduct = { reference: value.reference.trim(), ...common };
        await this.products.create(product);
      } else {
        await this.products.update(target.id, common satisfies ProductChanges);
      }
      this.editing.set(null);
      await this.load();
    });
  }

  protected async takeOffSale(product: SellerProduct): Promise<void> {
    await this.run(async () => {
      await this.products.update(product.id, { active: false });
      await this.load();
    });
  }

  private async run(action: () => Promise<void>): Promise<void> {
    this.busy.set(true);
    this.error.set(null);
    try {
      await action();
    } catch (error) {
      const known = error instanceof ApiError ? CONFLICTS[error.code] : undefined;
      this.error.set(known ?? errorMessage(error, $localize`Something went wrong. Try again.`));
    } finally {
      this.busy.set(false);
    }
  }

  private async load(): Promise<void> {
    try {
      this.list.set(await this.products.list());
    } catch (error) {
      this.error.set(
        errorMessage(error, $localize`Could not load your products. Reload the page.`),
      );
    }
  }
}
