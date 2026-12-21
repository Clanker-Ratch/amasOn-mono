/** The receiver's ID and signature, taken when a parcel is handed over (APP-03). */
export interface Receipt {
  /** DNI or NIE, such as `12345678Z` or `X1234567L`. */
  readonly id_number: string;
  /** `data:image/jpeg;base64,...` from the signature box. */
  readonly signature: string;
}

const ID_LETTERS = 'TRWAGMYFPDXBNJZSQVHLCKE';

/** Upper case, without spaces or dashes, as the API stores it. */
export function normalizeIdNumber(value: string): string {
  return value.replace(/[\s-]/g, '').toUpperCase();
}

/**
 * Whether it is a DNI (eight digits) or NIE (X, Y or Z and seven digits)
 * with the right control letter. The API checks it again.
 */
export function validIdNumber(value: string): boolean {
  const id = normalizeIdNumber(value);
  if (!/^[0-9XYZ][0-9]{7}[A-Z]$/.test(id)) return false;
  const number = Number(
    id[0].replace('X', '0').replace('Y', '1').replace('Z', '2') + id.slice(1, 8),
  );
  return ID_LETTERS[number % 23] === id[8];
}
