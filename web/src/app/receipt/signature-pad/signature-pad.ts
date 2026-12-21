import { Component, ElementRef, afterNextRender, output, signal, viewChild } from '@angular/core';

/** Size of the picture sent to the API, whatever the size on screen. */
export const SIGNATURE_WIDTH = 600;
export const SIGNATURE_HEIGHT = 240;

/**
 * A box where the customer signs with a finger or a stylus. It reports the
 * signature as a JPEG data URL after every stroke, and null when it is empty.
 * JPEG on a white background, because the PDF of the delivery note can embed
 * it as it is, without decoding it.
 */
@Component({
  selector: 'app-signature-pad',
  template: `
    <canvas
      #canvas
      [width]="width"
      [height]="height"
      role="img"
      aria-label="Signature box"
      i18n-aria-label
      (pointerdown)="down($event)"
      (pointermove)="move($event)"
      (pointerup)="up()"
      (pointercancel)="up()"
      (pointerleave)="up()"
    ></canvas>
    <button type="button" class="secondary" [disabled]="empty()" (click)="clear()" i18n>
      Clear signature
    </button>
  `,
  styles: `
    canvas {
      display: block;
      width: 100%;
      aspect-ratio: 5 / 2;
      border: 2px dashed #8a8f98;
      border-radius: 10px;
      background: #fff;
      /* The finger draws instead of scrolling the page. */
      touch-action: none;
    }
  `,
})
export class SignaturePad {
  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>('canvas');
  private last: { x: number; y: number } | null = null;

  protected readonly width = SIGNATURE_WIDTH;
  protected readonly height = SIGNATURE_HEIGHT;
  protected readonly empty = signal(true);

  /** The signature as `data:image/jpeg;base64,...`, or null once cleared. */
  readonly signed = output<string | null>();

  constructor() {
    afterNextRender(() => this.paintBackground());
  }

  protected down(event: PointerEvent): void {
    event.preventDefault();
    this.canvas().nativeElement.setPointerCapture?.(event.pointerId);
    this.last = this.point(event);
    // A tap leaves a dot, like a pen would.
    this.line(this.last, { x: this.last.x + 0.1, y: this.last.y });
  }

  protected move(event: PointerEvent): void {
    if (!this.last) return;
    const next = this.point(event);
    this.line(this.last, next);
    this.last = next;
  }

  protected up(): void {
    if (!this.last) return;
    this.last = null;
    this.empty.set(false);
    this.signed.emit(this.canvas().nativeElement.toDataURL('image/jpeg', 0.8));
  }

  clear(): void {
    this.last = null;
    this.paintBackground();
    if (!this.empty()) {
      this.empty.set(true);
      this.signed.emit(null);
    }
  }

  private paintBackground(): void {
    const context = this.context();
    if (!context) return;
    context.fillStyle = '#fff';
    context.fillRect(0, 0, this.width, this.height);
  }

  /** Where the pointer is, in the canvas's own pixels. */
  private point(event: PointerEvent): { x: number; y: number } {
    const box = this.canvas().nativeElement.getBoundingClientRect();
    return {
      x: ((event.clientX - box.left) * this.width) / (box.width || this.width),
      y: ((event.clientY - box.top) * this.height) / (box.height || this.height),
    };
  }

  private line(from: { x: number; y: number }, to: { x: number; y: number }): void {
    const context = this.context();
    if (!context) return;
    context.strokeStyle = '#000';
    context.lineWidth = 3;
    context.lineCap = 'round';
    context.lineJoin = 'round';
    context.beginPath();
    context.moveTo(from.x, from.y);
    context.lineTo(to.x, to.y);
    context.stroke();
  }

  private context(): CanvasRenderingContext2D | null {
    return this.canvas().nativeElement.getContext('2d');
  }
}
