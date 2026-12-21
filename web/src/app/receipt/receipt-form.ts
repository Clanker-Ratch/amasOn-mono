import { Component, computed, output, signal } from '@angular/core';
import { Receipt, normalizeIdNumber, validIdNumber } from './receipt';
import { SignaturePad } from './signature-pad/signature-pad';

/**
 * The receiver types a DNI or NIE and signs. It reports the receipt once both
 * are there and the ID is valid, and null otherwise.
 */
@Component({
  selector: 'app-receipt-form',
  imports: [SignaturePad],
  template: `
    <label>
      <span i18n>Receiver's DNI or NIE</span>
      <input
        type="text"
        autocomplete="off"
        autocapitalize="characters"
        maxlength="12"
        [value]="idNumber()"
        [attr.aria-invalid]="wrongId()"
        (input)="setId($event)"
      />
    </label>
    @if (wrongId()) {
      <p class="error" role="alert" i18n>Check the DNI or NIE: the letter does not match.</p>
    }
    <p class="hint" i18n>Receiver's signature</p>
    <app-signature-pad (signed)="setSignature($event)" />
  `,
  styles: `
    :host {
      display: grid;
      gap: 0.5rem;
    }

    label {
      display: grid;
      gap: 0.25rem;
    }
  `,
})
export class ReceiptForm {
  protected readonly idNumber = signal('');
  private readonly signature = signal<string | null>(null);

  /** Shown once the ID is long enough to be judged. */
  protected readonly wrongId = computed(() => {
    const id = normalizeIdNumber(this.idNumber());
    return id.length >= 9 && !validIdNumber(id);
  });

  readonly changed = output<Receipt | null>();

  protected setId(event: Event): void {
    this.idNumber.set((event.target as HTMLInputElement).value);
    this.report();
  }

  protected setSignature(signature: string | null): void {
    this.signature.set(signature);
    this.report();
  }

  private report(): void {
    const id = normalizeIdNumber(this.idNumber());
    const signature = this.signature();
    this.changed.emit(validIdNumber(id) && signature ? { id_number: id, signature } : null);
  }
}
