import { StoreHeader } from './store-header';
import { StoreFooter } from './store-footer';
import { Component, computed, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { AuthService } from '../../auth/auth.service';
import { CatalogueProduct, CatalogueService, Category } from './catalogue.service';
import { ProductCard } from './product-card';
import { CartService } from './cart.service';

/** Store home (PUB-05): search, the categories and the featured products, without login. */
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

  protected readonly featured = signal<CatalogueProduct[] | null>(null);
  protected readonly categories = signal<Category[]>([]);
  protected readonly error = signal<string | null>(null);
  protected text = '';

  constructor() {
    const catalogue = inject(CatalogueService);
    catalogue.featured().then(
      (products) => this.featured.set(products),
      () => this.error.set($localize`Could not load the store. Try again later.`),
    );
    // The home still works without the categories: search and featured stay.
    catalogue.categories().then(
      (categories) => this.categories.set(categories),
      () => undefined,
    );
  }

  protected search(): void {
    const q = this.text.trim();
    void this.router.navigate(['/store/catalogue'], { queryParams: q ? { q } : {} });
  }
}
