import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  inject,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { OPEN_QR_CAMERA } from './qr-camera';

/** A code must leave the picture this long before it counts as a new scan. */
const SAME_SCAN_MS = 1_500;

/** The phone's camera reading QR codes. It is open while the component exists. */
@Component({
  selector: 'app-qr-scanner',
  template: `
    @if (error(); as text) {
      <p class="error" role="alert">{{ text }}</p>
      <button type="button" class="secondary" (click)="open()" i18n>Try again</button>
    }
    <video #video [hidden]="error()" aria-label="Camera" i18n-aria-label></video>
  `,
  styles: `
    video {
      display: block;
      width: 100%;
      aspect-ratio: 1;
      border-radius: 10px;
      background: #000;
      object-fit: cover;
    }

    video[hidden] {
      display: none;
    }
  `,
})
export class QrScanner {
  private readonly openCamera = inject(OPEN_QR_CAMERA);
  private readonly video = viewChild.required<ElementRef<HTMLVideoElement>>('video');
  private close?: () => void;
  private destroyed = false;
  private last = { code: '', seenAt: 0 };

  /** Text of each code, once per time it is shown to the camera. */
  readonly scanned = output<string>();

  protected readonly error = signal<string | null>(null);

  constructor() {
    afterNextRender(() => this.open());
    inject(DestroyRef).onDestroy(() => {
      this.destroyed = true;
      this.close?.();
    });
  }

  protected async open(): Promise<void> {
    this.error.set(null);
    try {
      const close = await this.openCamera(this.video().nativeElement, (code) => this.read(code));
      // The driver may have closed the scanner while the phone asked for permission.
      if (this.destroyed) close();
      else this.close = close;
    } catch (error) {
      this.error.set(cameraError(error));
    }
  }

  private read(code: string): void {
    const now = Date.now();
    const repeated = code === this.last.code && now - this.last.seenAt < SAME_SCAN_MS;
    this.last = { code, seenAt: now };
    if (!repeated && !this.destroyed) this.scanned.emit(code);
  }
}

/** What the driver can do, by the error of `getUserMedia`. */
function cameraError(error: unknown): string {
  const name = error instanceof DOMException ? error.name : '';
  if (name === 'NotAllowedError') {
    return $localize`The camera is blocked. Allow it for this site in the browser settings.`;
  }
  if (name === 'NotFoundError') return $localize`This device has no camera.`;
  return $localize`The camera could not be opened. Close other apps that use it.`;
}
