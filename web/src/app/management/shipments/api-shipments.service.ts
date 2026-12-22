import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall, hasStatus } from '../../api/api-error';
import {
  Customer,
  CustomersNotAllowedError,
  NewShipment,
  Rate,
  Shipment,
  ShipmentNotFoundError,
  ShipmentsService,
  ShipmentStatus,
  ShipmentSummary,
} from './shipments.service';

const API_URL = '/api/v1';
/** The most rows the API returns in one page of `/shipments` and `/customers`. */
const PAGE = 100;

/** Shipments through `/api/v1/rates`, `/api/v1/shipments` and `/api/v1/customers` (ENV-01, ENV-02). */
@Injectable()
export class ApiShipmentsService extends ShipmentsService {
  private readonly http = inject(HttpClient);

  rates(): Promise<Rate[]> {
    return apiCall(this.http.get<Rate[]>(`${API_URL}/rates`));
  }

  /** Every active customer: the form needs all of them, and the API pages them. */
  async customers(): Promise<Customer[]> {
    const customers: Customer[] = [];
    try {
      for (let offset = 0; ; offset += PAGE) {
        const page = await apiCall(
          this.http.get<Customer[]>(`${API_URL}/customers`, { params: { limit: PAGE, offset } }),
        );
        customers.push(...page.map(({ id, name }) => ({ id, name })));
        if (page.length < PAGE) return customers;
      }
    } catch (error) {
      if (hasStatus(error, 403)) throw new CustomersNotAllowedError();
      throw error;
    }
  }

  /** The newest page only; the list has no paging yet. */
  list(status?: ShipmentStatus): Promise<ShipmentSummary[]> {
    const params: Record<string, string | number> = { limit: PAGE };
    if (status) params['status'] = status;
    return apiCall(this.http.get<ShipmentSummary[]>(`${API_URL}/shipments`, { params }));
  }

  async shipment(id: number): Promise<Shipment> {
    try {
      return await apiCall(this.http.get<Shipment>(`${API_URL}/shipments/${id}`));
    } catch (error) {
      if (hasStatus(error, 404)) throw new ShipmentNotFoundError();
      throw error;
    }
  }

  create(shipment: NewShipment): Promise<Shipment> {
    return apiCall(this.http.post<Shipment>(`${API_URL}/shipments`, shipment));
  }

  changeStatus(id: number, status: ShipmentStatus, comment?: string): Promise<Shipment> {
    return apiCall(
      this.http.patch<Shipment>(`${API_URL}/shipments/${id}/status`, { status, comment }),
    );
  }
}
