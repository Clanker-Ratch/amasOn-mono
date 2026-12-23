/**
 * Sales agreements with sellers and their negotiation (MKT-05), in the shape
 * of `/api/v1/agreements` in `docs/specification.md` ("Agreement API").
 * Components depend on this class only; `app.config.ts` decides which
 * implementation runs.
 */
export abstract class SellersService {
  /** Agreements, newest first, optionally of one status. */
  abstract agreements(status?: AgreementStatus): Promise<Agreement[]>;

  /** One agreement with its whole negotiation. */
  abstract agreement(id: number): Promise<AgreementDetail>;

  /** The collaborators a negotiation can be opened with, by name. */
  abstract sellers(): Promise<SellerOption[]>;

  /** Opens a negotiation with amaSón's first proposal. */
  abstract open(collaboratorId: number, terms: Terms): Promise<AgreementDetail>;

  /** Records a proposal from amaSón or a counter-proposal from the seller. */
  abstract propose(id: number, proposedBy: Proposer, terms: Terms): Promise<AgreementDetail>;

  /** Accepts the last proposal with the signed contract, already in Documents. */
  abstract agree(id: number, contractDocumentId: number): Promise<AgreementDetail>;

  /** Rejects, suspends or terminates an agreement. The reason is required. */
  abstract close(id: number, action: ClosingAction, reason: string): Promise<AgreementDetail>;
}

export const AGREEMENT_STATUSES = [
  'negotiating',
  'agreed',
  'rejected',
  'suspended',
  'terminated',
] as const;

export type AgreementStatus = (typeof AGREEMENT_STATUSES)[number];

export const STATUS_LABELS: Readonly<Record<AgreementStatus, string>> = {
  negotiating: $localize`Pending`,
  agreed: $localize`Agreed`,
  rejected: $localize`Rejected`,
  suspended: $localize`Suspended`,
  terminated: $localize`Terminated`,
};

export type Proposer = 'amason' | 'collaborator';

export type ClosingAction = 'reject' | 'suspend' | 'terminate';

/**
 * Which closing actions each status allows, as the API checks them: reject
 * while negotiating, suspend an agreed one, terminate an agreed or suspended one.
 */
export const CLOSING_ACTIONS: Readonly<Record<AgreementStatus, readonly ClosingAction[]>> = {
  negotiating: ['reject'],
  agreed: ['suspend', 'terminate'],
  suspended: ['terminate'],
  rejected: [],
  terminated: [],
};

export interface SellerOption {
  readonly id: number;
  /** The trade name, or the legal one. */
  readonly name: string;
  readonly tax_id: string;
}

export interface Terms {
  /** From 0 to 100, at most two decimals. */
  readonly commission_pct: number;
  /** Day of the month, from 1 to 31. */
  readonly payout_day: number;
  /** `YYYY-MM-DD`. */
  readonly start_date: string;
  readonly comment?: string;
}

export interface Agreement {
  readonly id: number;
  readonly collaborator_id: number;
  readonly status: AgreementStatus;
  readonly accepted_sequence: number | null;
  readonly end_date: string | null;
  readonly contract_document_id: number | null;
  readonly status_reason: string | null;
  /** Terms of the accepted proposal, or of the last one while negotiating. */
  readonly commission_pct: number | null;
  readonly payout_day: number | null;
  readonly start_date: string | null;
  /** Whether the seller can sell today under this agreement. */
  readonly in_force: boolean;
}

export interface NegotiationStep {
  readonly sequence: number;
  readonly proposed_by: Proposer;
  readonly commission_pct: number;
  readonly payout_day: number;
  readonly start_date: string;
  readonly comment: string | null;
  readonly created_at: string;
}

export interface AgreementDetail extends Agreement {
  /** Every proposal, oldest first. */
  readonly steps: readonly NegotiationStep[];
}

/** Checks the terms as the API does, so the user sees the problem at once. */
export function termsError(terms: Terms): string | null {
  const cents = terms.commission_pct * 100;
  if (
    !Number.isFinite(terms.commission_pct) ||
    terms.commission_pct < 0 ||
    terms.commission_pct > 100 ||
    Math.abs(cents - Math.round(cents)) > 1e-6
  ) {
    return $localize`The commission is a percentage from 0 to 100 with at most two decimals.`;
  }
  if (!Number.isInteger(terms.payout_day) || terms.payout_day < 1 || terms.payout_day > 31) {
    return $localize`The payout day is a day of the month, from 1 to 31.`;
  }
  if (!/^\d{4}-\d{2}-\d{2}$/.test(terms.start_date)) {
    return $localize`Choose a start date.`;
  }
  return null;
}
