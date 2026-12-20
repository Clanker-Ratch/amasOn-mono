import { Component, ElementRef, afterNextRender, input, output, viewChild } from '@angular/core';
import * as L from 'leaflet';

/** Madrid, where amaSón works, until the person marks their point. */
const INITIAL_CENTER: L.LatLngTuple = [40.4168, -3.7038];
const INITIAL_ZOOM = 12;

export interface Position {
  readonly latitude: number;
  readonly longitude: number;
}

/** A map where the person clicks to mark where their pickup point is. */
@Component({
  selector: 'app-location-picker',
  template: '<div #map class="map"></div>',
  styles: `
    .map {
      height: 280px;
      border: 1px solid var(--border);
      border-radius: 10px;
      cursor: crosshair;
    }
  `,
})
export class LocationPicker {
  private readonly container = viewChild.required<ElementRef<HTMLElement>>('map');

  readonly value = input<Position | null>(null);
  readonly picked = output<Position>();

  constructor() {
    // Leaflet needs the element in the DOM, so the map is created after the first render.
    afterNextRender(() => {
      const start = this.value();
      const map = L.map(this.container().nativeElement).setView(
        start ? [start.latitude, start.longitude] : INITIAL_CENTER,
        start ? 16 : INITIAL_ZOOM,
      );
      // OpenStreetMap requires this attribution on every map that uses its tiles.
      L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', {
        maxZoom: 19,
        attribution: '&copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a>',
      }).addTo(map);
      // A circle, as on the other maps: the default pin needs images the build does not copy.
      const marker = L.circleMarker(start ? [start.latitude, start.longitude] : INITIAL_CENTER, {
        radius: 9,
        color: '#1f4e79',
        fillOpacity: 0.9,
      });
      if (start) marker.addTo(map);
      map.on('click', (event: L.LeafletMouseEvent) => {
        marker.setLatLng(event.latlng).addTo(map);
        this.picked.emit({
          latitude: round(event.latlng.lat),
          longitude: round(event.latlng.lng),
        });
      });
    });
  }
}

/** Six decimals, the precision of `pickup_point.latitude` and `longitude`. */
function round(value: number): number {
  return Math.round(value * 1e6) / 1e6;
}
