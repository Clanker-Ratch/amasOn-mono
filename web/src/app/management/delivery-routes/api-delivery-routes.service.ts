import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { apiCall, hasStatus } from '../../api/api-error';
import {
  Assignment,
  DeliveryRoute,
  DeliveryRoutesService,
  ScanResult,
  UnknownQrCodeError,
  Vehicle,
} from './delivery-routes.service';

const API_URL = '/api/v1';

/**
 * The product only knows available or not (spec, Vehicles). Of the statuses
 * the API keeps, `in_workshop` is the one that takes a vehicle out of routes
 * without saying it broke down on the road.
 */
const UNAVAILABLE = 'in_workshop';

/** The warehouse, routes and vehicles through the API (RUT-01, RUT-02, MAE-01). */
@Injectable()
export class ApiDeliveryRoutesService extends DeliveryRoutesService {
  private readonly http = inject(HttpClient);

  async scan(qrCode: string): Promise<ScanResult> {
    try {
      return await apiCall(
        this.http.post<ScanResult>(`${API_URL}/warehouse/scan`, { qr_code: qrCode }),
      );
    } catch (error) {
      if (hasStatus(error, 404)) throw new UnknownQrCodeError();
      throw error;
    }
  }

  assign(shipmentId: number, vehicleId: number): Promise<Assignment> {
    return apiCall(
      this.http.post<Assignment>(`${API_URL}/warehouse/shipments/${shipmentId}/assignment`, {
        vehicle_id: vehicleId,
      }),
    );
  }

  routes(): Promise<DeliveryRoute[]> {
    return apiCall(this.http.get<DeliveryRoute[]>(`${API_URL}/routes`));
  }

  propose(): Promise<DeliveryRoute[]> {
    return apiCall(this.http.post<DeliveryRoute[]>(`${API_URL}/routes/propose`, null));
  }

  reorder(routeId: number, stopIds: readonly number[]): Promise<DeliveryRoute> {
    return apiCall(
      this.http.patch<DeliveryRoute>(`${API_URL}/routes/${routeId}`, { stops: stopIds }),
    );
  }

  confirm(routeId: number): Promise<DeliveryRoute> {
    return apiCall(
      this.http.patch<DeliveryRoute>(`${API_URL}/routes/${routeId}`, { status: 'confirmed' }),
    );
  }

  /** One page of 100 is the whole fleet of a company this size. */
  vehicles(): Promise<Vehicle[]> {
    return apiCall(this.http.get<Vehicle[]>(`${API_URL}/vehicles`, { params: { limit: 100 } }));
  }

  setAvailable(vehicleId: number, available: boolean): Promise<Vehicle> {
    return apiCall(
      this.http.patch<Vehicle>(`${API_URL}/vehicles/${vehicleId}`, {
        status: available ? 'active' : UNAVAILABLE,
      }),
    );
  }
}
