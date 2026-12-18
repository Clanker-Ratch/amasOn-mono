import { StoreHeader } from './store-header';
import { StoreFooter } from './store-footer';
import { Component, effect, inject, input, numberAttribute, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { CatalogueProduct, CatalogueService, Category } from './catalogue.service';
import { ProductCard } from './product-card';

/**
 * Store catalogue (PUB-05): search by text and filter by category. Both live in
 * the address (`?q=&category=`), so a search can be shared and the back button works.
 */
@Component({
  selector: 'app-store-catalogue',
  imports: [FormsModule, RouterLink, ProductCard, StoreHeader, StoreFooter],
  templateUrl: './store-catalogue.html',
  styleUrl: './store.css',
  host: { class: 'brand-store' },
})
export class StoreCatalogue {
  private readonly catalogue = inject(CatalogueService);
  private readonly router = inject(Router);

  /** Query parameters, bound by the router. */
  readonly q = input<string | undefined>();
  readonly category = input<number | undefined, unknown>(undefined, {
    transform: optionalId,
  });

  protected readonly products = signal<CatalogueProduct[] | null>(null);
  protected readonly categories = signal<Category[]>([]);
  protected readonly error = signal<string | null>(null);
  protected text = '';
  protected readonly catalogueTitle = $localize`Catalogue`;

  /** Answers to older searches are ignored, so a slow one never hides the latest. */
  private request = 0;

  constructor() {
    this.catalogue.categories().then(
      (categories) => this.categories.set(categories),
      () => undefined,
    );
    effect(() => {
      const text = this.q() ?? '';
      const categoryId = this.category();
      this.text = text;
      void this.load(text, categoryId);
    });
  }

  protected search(): void {
    const q = this.text.trim();
    void this.router.navigate([], {
      queryParams: { q: q || null },
      queryParamsHandling: 'merge',
    });
  }

  protected categoryName(id: number): string | undefined {
    return this.categories().find((category) => category.id === id)?.name;
  }

  private async load(text: string, categoryId: number | undefined): Promise<void> {
    const request = ++this.request;
    this.products.set(null);
    this.error.set(null);
    try {
      const products = await this.catalogue.search({ text: text || undefined, categoryId });
      if (request === this.request) this.products.set(products);
    } catch {
      if (request === this.request)
        this.error.set($localize`Could not load the products. Try again later.`);
    }
  }
}

/** A category from the address: a positive whole number, or none. */
function optionalId(value: unknown): number | undefined {
  const id = numberAttribute(value, NaN);
  return Number.isInteger(id) && id > 0 ? id : undefined;
}
