/** The master-data collections of the API (MAE-01). */
export type MasterDataResource = 'customers' | 'vehicles' | 'pickup-points' | 'warehouses';

/**
 * One record as the API returns it: `id`, `active` and the fields of its
 * kind (see `docs/specification.md`, CRUD /customers, /vehicles, /pickup-points, /warehouses).
 */
export interface MasterRecord {
  readonly id: number;
  readonly active: boolean;
  readonly [field: string]: unknown;
}

export interface MasterDataFilters {
  /** Searches the name (the plate for vehicles), and the tax ID from its start. */
  readonly q?: string;
  readonly includeInactive?: boolean;
  readonly offset?: number;
}

/** Rows per page; the API returns at most 100. */
export const PAGE_SIZE = 50;

/**
 * Customers, vehicles, pickup points and bases. Deleting deactivates: the API keeps
 * the record. Components depend on this class only; `app.config.ts`
 * decides which implementation runs.
 */
export abstract class MasterDataService {
  abstract list(resource: MasterDataResource, filters: MasterDataFilters): Promise<MasterRecord[]>;
  abstract create(
    resource: MasterDataResource,
    fields: Record<string, unknown>,
  ): Promise<MasterRecord>;
  /** Changes only the fields sent. */
  abstract update(
    resource: MasterDataResource,
    id: number,
    fields: Record<string, unknown>,
  ): Promise<MasterRecord>;
  abstract deactivate(resource: MasterDataResource, id: number): Promise<void>;
}
