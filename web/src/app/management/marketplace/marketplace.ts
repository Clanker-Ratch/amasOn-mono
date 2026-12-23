import { Component, computed, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import {
  MAX_REASON,
  MarketplaceProduct,
  MarketplaceSeller,
  MarketplaceService,
} from './marketplace.service';
import { StackedTable } from '../stacked-table/stacked-table';

/** The products of one seller, as the page shows them. */
interface SellerGroup {
  readonly seller: MarketplaceSeller;
  readonly products: readonly MarketplaceProduct[];
}

/** A withdrawal waiting for the user to confirm it. */
type Pending =
  | { readonly kind: 'product'; readonly product: MarketplaceProduct }
  | { readonly kind: 'seller'; readonly seller: MarketplaceSeller };

type StatusFilter = 'all' | 'active' | 'withdrawn';

/**
 * Marketplace supervision (MKT-06): administration searches the published
 * products by seller and takes a product off the marketplace or withdraws a
 * seller's permission to sell. Every withdrawal asks for confirmation, and
 * the API audits it.
 */
@Component({
  selector: 'app-marketplace',
  imports: [StackedTable],
  templateUrl: './marketplace.html',
  styleUrl: './marketplace.css',
})
export class Marketplace {
  private readonly service = inject(MarketplaceService);

  protected readonly products = signal<MarketplaceProduct[] | null>(null);
  /** Every seller seen so far, for the seller filter. */
  protected readonly sellers = signal<MarketplaceSeller[]>([]);
  protected readonly error = signal<string | null>(null);
  protected readonly notice = signal<string | null>(null);
  protected readonly search = signal('');
  protected readonly sellerId = signal<number | null>(null);
  protected readonly status = signal<StatusFilter>('active');
  protected readonly pending = signal<Pending | null>(null);
  protected readonly reason = signal('');
  protected readonly saving = signal(false);
  protected readonly maxReason = MAX_REASON;

  protected readonly groups = computed<SellerGroup[]>(() => {
    const groups = new Map<number, { seller: MarketplaceSeller; products: MarketplaceProduct[] }>();
    for (const product of this.products() ?? []) {
      const group = groups.get(product.seller.id);
      if (group) group.products.push(product);
      else groups.set(product.seller.id, { seller: product.seller, products: [product] });
    }
    return [...groups.values()];
  });

  /** A seller's permission can only be withdrawn with a reason. */
  protected readonly canConfirm = computed(() => {
    const pending = this.pending();
    if (!pending || this.saving()) return false;
    return pending.kind === 'product' || this.reason().trim().length > 0;
  });

  constructor() {
    void this.load();
  }

  protected async load(): Promise<void> {
    this.products.set(null);
    this.error.set(null);
    const status = this.status();
    try {
      const products = await this.service.products({
        sellerId: this.sellerId() ?? undefined,
        q: this.search().trim() || undefined,
        active: status === 'all' ? undefined : status === 'active',
      });
      this.products.set(products);
      this.rememberSellers(products);
    } catch (error) {
      this.error.set(
        errorMessage(error, $localize`Could not load the marketplace products. Try again.`),
      );
      this.products.set([]);
    }
  }

  protected clearFilters(): void {
    this.search.set('');
    this.sellerId.set(null);
    this.status.set('active');
    void this.load();
  }

  protected selectSeller(value: string): void {
    this.sellerId.set(value ? Number(value) : null);
    void this.load();
  }

  protected selectStatus(value: string): void {
    this.status.set(value as StatusFilter);
    void this.load();
  }

  protected askProduct(product: MarketplaceProduct): void {
    this.ask({ kind: 'product', product });
  }

  protected askSeller(seller: MarketplaceSeller): void {
    this.ask({ kind: 'seller', seller });
  }

  protected cancel(): void {
    this.pending.set(null);
    this.reason.set('');
  }

  protected async confirm(): Promise<void> {
    const pending = this.pending();
    if (!pending || !this.canConfirm()) return;
    this.saving.set(true);
    this.error.set(null);
    try {
      if (pending.kind === 'product') {
        await this.service.withdrawProduct(pending.product.id, this.reason());
        this.notice.set($localize`${pending.product.name} is off the marketplace.`);
      } else {
        const result = await this.service.withdrawSeller(pending.seller.id, this.reason());
        const count = result.withdrawn_product_ids.length;
        this.notice.set(
          count === 1
            ? $localize`${pending.seller.name} can no longer sell: its agreement is suspended and 1 product left the marketplace.`
            : $localize`${pending.seller.name} can no longer sell: its agreement is suspended and ${count} products left the marketplace.`,
        );
      }
      this.cancel();
      await this.load();
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not complete the withdrawal. Try again.`));
    } finally {
      this.saving.set(false);
    }
  }

  protected price(cents: number | null): string {
    return cents === null
      ? '—'
      : (cents / 100).toLocaleString('es-ES', { style: 'currency', currency: 'EUR' });
  }

  private ask(pending: Pending): void {
    this.notice.set(null);
    this.reason.set('');
    this.pending.set(pending);
  }

  private rememberSellers(products: readonly MarketplaceProduct[]): void {
    const known = new Map(this.sellers().map((seller) => [seller.id, seller]));
    for (const product of products) known.set(product.seller.id, product.seller);
    this.sellers.set([...known.values()].sort((a, b) => a.name.localeCompare(b.name, 'es')));
  }
}
