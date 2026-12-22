import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall } from '../../api/api-error';
import {
  Agreement,
  AgreementDetail,
  AgreementStatus,
  ClosingAction,
  Proposer,
  SellerOption,
  SellersService,
  Terms,
} from './sellers.service';

const BASE = '/api/v1/agreements';

/** Sales agreements through `/api/v1/agreements` (MKT-02). */
@Injectable()
export class ApiSellersService extends SellersService {
  private readonly http = inject(HttpClient);

  agreements(status?: AgreementStatus): Promise<Agreement[]> {
    const params: Record<string, string> = status ? { status } : {};
    return apiCall(this.http.get<Agreement[]>(BASE, { params }));
  }

  agreement(id: number): Promise<AgreementDetail> {
    return apiCall(this.http.get<AgreementDetail>(`${BASE}/${id}`));
  }

  sellers(): Promise<SellerOption[]> {
    return apiCall(this.http.get<SellerOption[]>(`${BASE}/sellers`));
  }

  open(collaboratorId: number, terms: Terms): Promise<AgreementDetail> {
    return apiCall(
      this.http.post<AgreementDetail>(BASE, { collaborator_id: collaboratorId, ...body(terms) }),
    );
  }

  propose(id: number, proposedBy: Proposer, terms: Terms): Promise<AgreementDetail> {
    return apiCall(
      this.http.post<AgreementDetail>(`${BASE}/${id}/proposals`, {
        proposed_by: proposedBy,
        ...body(terms),
      }),
    );
  }

  agree(id: number, contractDocumentId: number | null): Promise<AgreementDetail> {
    return apiCall(
      this.http.post<AgreementDetail>(`${BASE}/${id}/agree`, {
        contract_document_id: contractDocumentId,
      }),
    );
  }

  close(id: number, action: ClosingAction, reason: string): Promise<AgreementDetail> {
    return apiCall(this.http.post<AgreementDetail>(`${BASE}/${id}/${action}`, { reason }));
  }
}

/** The API denies unknown fields, so an empty comment is left out. */
function body(terms: Terms): Terms {
  const { comment, ...rest } = terms;
  const text = comment?.trim();
  return text ? { ...rest, comment: text } : rest;
}
