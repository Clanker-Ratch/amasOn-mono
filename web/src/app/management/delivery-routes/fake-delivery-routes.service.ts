import { Injectable } from '@angular/core';
import { ApiError } from '../../api/api-error';
import {
  Assignment,
  DeliveryRoute,
  DeliveryRoutesService,
  RouteStop,
  ScanResult,
  UnknownQrCodeError,
  Vehicle,
  VehicleChoice,
} from './delivery-routes.service';

const VEHICLES: readonly Vehicle[] = [
  {
    id: 1,
    plate_number: '1234-ABC',
    type: 'van',
    warehouse_id: 1,
    max_load_kg: 800,
    status: 'active',
  },
  {
    id: 2,
    plate_number: '5678-DEF',
    type: 'van',
    warehouse_id: 1,
    max_load_kg: 800,
    status: 'active',
  },
  {
    id: 3,
    plate_number: '9012-GHI',
    type: 'motorbike',
    warehouse_id: 1,
    max_load_kg: 30,
    status: 'active',
  },
  {
    id: 4,
    plate_number: '3456-JKL',
    type: 'van',
    warehouse_id: 2,
    max_load_kg: 800,
    status: 'in_workshop',
  },
];

interface SampleParcel {
  readonly id: number;
  readonly tracking_code: string;
  readonly weight_grams: number;
  readonly recipient_name: string;
  readonly address: string;
  readonly city: string;
  vehicle_id: number | null;
  /** Still `paid`: its first scan receives it. */
  awaiting_reception?: boolean;
}

const DRIVERS = [
  { id: 11, name: 'Lucía Romero', email: 'lucia.romero@amason.com' },
  { id: 12, name: 'Pablo Ortega', email: 'pablo.ortega@amason.com' },
  { id: 13, name: 'Marta Gil', email: 'marta.gil@amason.com' },
];

/**
 * Sample warehouse in Seville, kept in memory for as long as the page is
 * open. Parcels are found by their tracking code, which is what their QR
 * code holds. The suggestion is the active vehicle that fits the parcel and
 * already carries the most parcels to the same city, as a stand-in for the
 * distance rule of the API.
 */
@Injectable()
export class FakeDeliveryRoutesService extends DeliveryRoutesService {
  private readonly parcels: SampleParcel[] = [
    parcel(101, 'AMS-100101', 2500, 'Ana García', 'Calle Feria 12', 'Sevilla', 1),
    parcel(102, 'AMS-100102', 1200, 'Jorge Martín', 'Avenida de la Palmera 40', 'Sevilla', 1),
    parcel(103, 'AMS-100103', 900, 'Luis Pérez', 'Calle Larga 8', 'Dos Hermanas', 2),
    parcel(104, 'AMS-100104', 4000, 'Carmen Díaz', 'Plaza de España 1', 'Alcalá de Guadaíra', null),
    parcel(105, 'AMS-100105', 45000, 'Bodegas Jerez', 'Calle Porvera 3', 'Jerez', null),
    {
      ...parcel(106, 'AMS-100106', 700, 'Rosa Vega', 'Calle Betis 5', 'Sevilla', null),
      awaiting_reception: true,
    },
  ];
  private routeList: DeliveryRoute[] = [];
  private fleet: Vehicle[] = [...VEHICLES];

  async scan(qrCode: string): Promise<ScanResult> {
    const found = this.parcels.find(
      (candidate) => candidate.tracking_code === qrCode.trim().toUpperCase(),
    );
    if (!found) throw new UnknownQrCodeError();
    const received = found.awaiting_reception === true;
    found.awaiting_reception = false;
    const fitting = this.fleet
      .filter(
        (vehicle) =>
          vehicle.status === 'active' && vehicle.max_load_kg * 1000 >= found.weight_grams,
      )
      .map((vehicle) => ({ vehicle, score: this.sameCity(vehicle.id, found.city) }))
      .sort((a, b) => b.score - a.score || a.vehicle.id - b.vehicle.id)
      .map(({ vehicle }) => choice(vehicle));
    return {
      shipment: {
        id: found.id,
        tracking_code: found.tracking_code,
        status: found.vehicle_id ? 'assigned' : 'in_warehouse',
        weight_grams: found.weight_grams,
        recipient_city: found.city,
        assigned_vehicle_id: found.vehicle_id,
      },
      received,
      suggested_vehicle: fitting[0] ?? null,
      alternatives: fitting.slice(1),
    };
  }

  async assign(shipmentId: number, vehicleId: number): Promise<Assignment> {
    const found = this.parcels.find((candidate) => candidate.id === shipmentId);
    const vehicle = this.fleet.find((candidate) => candidate.id === vehicleId);
    if (!found || !vehicle) throw new Error('Not found.');
    if (vehicle.status !== 'active') {
      throw new ApiError(
        409,
        'VEHICLE_NOT_AVAILABLE',
        'The vehicle is out of service or has no available driver today',
      );
    }
    if (vehicle.max_load_kg * 1000 < found.weight_grams) {
      throw new ApiError(409, 'VEHICLE_OVERLOADED', 'The parcel does not fit in the vehicle');
    }
    found.vehicle_id = vehicleId;
    return { shipment_id: shipmentId, status: 'assigned', vehicle: choice(vehicle) };
  }

  async routes(): Promise<DeliveryRoute[]> {
    return this.routeList;
  }

  /** One route per vehicle with parcels; routes already confirmed stay as they are. */
  async propose(): Promise<DeliveryRoute[]> {
    const vehicles = this.fleet.filter((vehicle) =>
      this.parcels.some((candidate) => candidate.vehicle_id === vehicle.id),
    );
    this.routeList = vehicles.map((vehicle, index) => {
      const kept = this.routeList.find((route) => route.vehicle.id === vehicle.id);
      if (kept && kept.status !== 'proposed') return kept;
      const stops = this.parcels
        .filter((candidate) => candidate.vehicle_id === vehicle.id)
        .map((candidate, order): RouteStop => ({
          id: candidate.id * 10,
          order: order + 1,
          type: 'delivery',
          status: 'pending',
          shipment_id: candidate.id,
          tracking_code: candidate.tracking_code,
          name: candidate.recipient_name,
          address: candidate.address,
          city: candidate.city,
        }));
      return {
        id: vehicle.id,
        status: 'proposed',
        date: new Date().toISOString().slice(0, 10),
        vehicle: { id: vehicle.id, plate_number: vehicle.plate_number },
        driver: DRIVERS[index % DRIVERS.length],
        stops,
      };
    });
    return this.routeList;
  }

  async reorder(routeId: number, stopIds: readonly number[]): Promise<DeliveryRoute> {
    const route = this.proposed(routeId);
    const stops = stopIds.map((id, index) => ({
      ...route.stops.find((stop) => stop.id === id)!,
      order: index + 1,
    }));
    return this.replace({ ...route, stops });
  }

  async confirm(routeId: number): Promise<DeliveryRoute> {
    const route = this.proposed(routeId);
    if (route.stops.length === 0) {
      throw new ApiError(409, 'ROUTE_WITHOUT_STOPS', 'A route without stops cannot be confirmed');
    }
    return this.replace({ ...route, status: 'confirmed' });
  }

  async vehicles(): Promise<Vehicle[]> {
    return [...this.fleet];
  }

  async setAvailable(vehicleId: number, available: boolean): Promise<Vehicle> {
    const vehicle = this.fleet.find((candidate) => candidate.id === vehicleId);
    if (!vehicle) throw new Error(`No vehicle ${vehicleId}.`);
    const changed: Vehicle = { ...vehicle, status: available ? 'active' : 'in_workshop' };
    this.fleet = this.fleet.map((candidate) => (candidate.id === vehicleId ? changed : candidate));
    return changed;
  }

  private proposed(routeId: number): DeliveryRoute {
    const route = this.routeList.find((candidate) => candidate.id === routeId);
    if (!route) throw new Error('Not found.');
    if (route.status !== 'proposed') {
      throw new ApiError(409, 'ROUTE_NOT_PROPOSED', 'Only a proposed route can be changed');
    }
    return route;
  }

  private replace(route: DeliveryRoute): DeliveryRoute {
    this.routeList = this.routeList.map((candidate) =>
      candidate.id === route.id ? route : candidate,
    );
    return route;
  }

  private sameCity(vehicleId: number, city: string): number {
    return this.parcels.filter(
      (candidate) => candidate.vehicle_id === vehicleId && candidate.city === city,
    ).length;
  }
}

function parcel(
  id: number,
  tracking_code: string,
  weight_grams: number,
  recipient_name: string,
  address: string,
  city: string,
  vehicle_id: number | null,
): SampleParcel {
  return { id, tracking_code, weight_grams, recipient_name, address, city, vehicle_id };
}

function choice(vehicle: Vehicle): VehicleChoice {
  return { id: vehicle.id, plate_number: vehicle.plate_number, type: vehicle.type };
}
