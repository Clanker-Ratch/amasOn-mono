import { StoreHeader } from './store-header';
import { StoreFooter } from './store-footer';
import { Component, computed, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { AuthService } from '../../auth/auth.service';
import { CatalogueProduct, CatalogueService, Category } from './catalogue.service';
import { ProductCard } from './product-card';
import { CartService } from './cart.service';

/** How many products the home shows when none is featured. */
const LATEST_COUNT = 8;

/**
 * Store home (PUB-05), without login: the shipping services, search, the
 * categories and the featured products, or the latest ones when none is.
 */
@Component({
  selector: 'app-store-home',
  imports: [FormsModule, RouterLink, ProductCard, StoreHeader, StoreFooter],
  templateUrl: './store-home.html',
  styleUrl: './store.css',
  host: { class: 'brand-store' },
})
export class StoreHome {
  private readonly router = inject(Router);
  protected readonly cart = inject(CartService);
  private readonly auth = inject(AuthService);

  /** A collaborator with no service yet opens the store, with this notice (specification, "Authentication and sessions"). */
  protected readonly pending = computed(() => {
    const user = this.auth.user();
    return user?.type === 'collaborator' && !(user.services ?? []).length;
  });

  protected readonly products = signal<CatalogueProduct[] | null>(null);
  protected readonly showsLatest = signal(false);
  protected readonly categories = signal<Category[]>([]);
  protected readonly error = signal<string | null>(null);
  protected text = '';

  constructor() {
    const catalogue = inject(CatalogueService);
    this.load(catalogue).catch(() =>
      this.error.set($localize`Could not load the store. Try again later.`),
    );
    // The home still works without the categories: search and featured stay.
    catalogue.categories().then(
      (categories) => this.categories.set(categories),
      () => undefined,
    );
  }

  private async load(catalogue: CatalogueService): Promise<void> {
    const featured = await catalogue.featured();
    if (featured.length > 0) {
      this.products.set(featured);
      return;
    }
    // The API sorts by name; ids grow with each new product.
    const all = await catalogue.search({});
    this.showsLatest.set(true);
    this.products.set([...all].sort((a, b) => b.id - a.id).slice(0, LATEST_COUNT));
  }

  protected search(): void {
    const q = this.text.trim();
    void this.router.navigate(['/store/catalogue'], { queryParams: q ? { q } : {} });
  }
}
