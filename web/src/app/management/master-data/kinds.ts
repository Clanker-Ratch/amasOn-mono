import { MasterDataResource, MasterRecord } from './master-data.service';

/** What the form holds while typing: every input as text. */
export type FormValues = Readonly<Record<string, string>>;

export interface Option {
  readonly value: string;
  readonly label: string;
}

/** One input of the create and edit form, named as the API field. */
export interface Field {
  readonly key: string;
  readonly label: string;
  readonly input: 'text' | 'email' | 'number' | 'select';
  readonly required?: boolean;
  readonly maxlength?: number;
  readonly min?: number;
  readonly max?: number;
  readonly step?: string;
  readonly placeholder?: string;
  readonly options?: readonly Option[];
  /** Selects whose values are numbers. */
  readonly numeric?: boolean;
  /** Selects between 'true' and 'false'; hidden means false. */
  readonly boolean?: boolean;
  /** Shown only when this holds; otherwise the API gets null. */
  readonly when?: (values: FormValues) => boolean;
}

export interface Column {
  readonly label: string;
  readonly value: (record: MasterRecord) => string;
}

/** One kind of master data and how its page shows it. */
export interface MasterDataKind {
  readonly resource: MasterDataResource;
  readonly title: string;
  /** "customer", for the buttons and messages. */
  readonly singular: string;
  /** The code of the catalogue that lets an employee change it. */
  readonly permission: string;
  readonly searchLabel: string;
  readonly columns: readonly Column[];
  readonly fields: readonly Field[];
  /** Sent on create only: required by the API but not asked in the form. */
  readonly createDefaults?: Readonly<Record<string, unknown>>;
  /** Only the administrator creates, activates and deactivates (MAE-01). */
  readonly adminControlsAvailability?: boolean;
  readonly deactivateLabel: string;
  readonly inactiveLabel: string;
}

function text(field: string): (record: MasterRecord) => string {
  return (record) => {
    const value = record[field];
    return value === null || value === undefined ? '' : String(value);
  };
}

function labelled(options: readonly Option[], field: string): (record: MasterRecord) => string {
  return (record) => options.find((option) => option.value === record[field])?.label ?? '';
}

const CUSTOMER_TYPES: readonly Option[] = [
  { value: 'individual', label: $localize`Individual` },
  { value: 'company', label: $localize`Company` },
];

const BILLING_MODES: readonly Option[] = [
  { value: 'immediate', label: $localize`Pay at once` },
  { value: 'fixed_date', label: $localize`Fixed day of the month` },
];

const BILLING_APPROVAL: readonly Option[] = [
  { value: 'false', label: $localize`Not approved` },
  { value: 'true', label: $localize`Approved` },
];

const PICKUP_TYPES: readonly Option[] = [
  { value: 'own', label: $localize`Own` },
  { value: 'external', label: $localize`External` },
];

const contact: readonly Field[] = [
  { key: 'email', label: $localize`Email`, input: 'email', maxlength: 150 },
  { key: 'phone', label: $localize`Phone`, input: 'text', maxlength: 20 },
];

const coordinates = (required: boolean): readonly Field[] => [
  {
    key: 'latitude',
    label: $localize`Latitude`,
    input: 'number',
    required,
    min: -90,
    max: 90,
    step: 'any',
  },
  {
    key: 'longitude',
    label: $localize`Longitude`,
    input: 'number',
    required,
    min: -180,
    max: 180,
    step: 'any',
  },
];

export const CUSTOMERS: MasterDataKind = {
  resource: 'customers',
  title: $localize`Customers`,
  singular: $localize`customer`,
  permission: 'customers.manage',
  searchLabel: $localize`Name or tax ID`,
  columns: [
    { label: $localize`Name`, value: text('name') },
    { label: $localize`Tax ID`, value: text('tax_id') },
    { label: $localize`Type`, value: labelled(CUSTOMER_TYPES, 'type') },
    { label: $localize`City`, value: text('city') },
    { label: $localize`Email`, value: text('email') },
    {
      label: $localize`API shipments`,
      value: (record) =>
        record['type'] !== 'company'
          ? ''
          : record['billing_approved']
            ? $localize`Approved`
            : $localize`Not approved`,
    },
  ],
  fields: [
    {
      key: 'type',
      label: $localize`Type`,
      input: 'select',
      required: true,
      options: CUSTOMER_TYPES,
    },
    { key: 'name', label: $localize`Name`, input: 'text', required: true, maxlength: 150 },
    { key: 'tax_id', label: $localize`Tax ID`, input: 'text', required: true, maxlength: 15 },
    ...contact,
    { key: 'address', label: $localize`Address`, input: 'text', maxlength: 200 },
    {
      key: 'postal_code',
      label: $localize`Postal code`,
      input: 'text',
      maxlength: 5,
      placeholder: '28001',
    },
    { key: 'city', label: $localize`City`, input: 'text', maxlength: 80 },
    ...coordinates(false),
    {
      key: 'billing_mode',
      label: $localize`Payment`,
      input: 'select',
      required: true,
      options: BILLING_MODES,
    },
    {
      key: 'billing_day',
      label: $localize`Payment day`,
      input: 'number',
      required: true,
      min: 1,
      max: 31,
      step: '1',
      when: (values) => values['billing_mode'] === 'fixed_date',
    },
    {
      key: 'max_installments',
      label: $localize`Maximum instalments`,
      input: 'select',
      required: true,
      numeric: true,
      options: ['1', '2', '3'].map((value) => ({ value, label: value })),
    },
    {
      key: 'billing_approved',
      label: $localize`API shipments, paid by invoice`,
      input: 'select',
      required: true,
      boolean: true,
      options: BILLING_APPROVAL,
      when: (values) => values['type'] === 'company',
    },
  ],
  deactivateLabel: $localize`Deactivate`,
  inactiveLabel: $localize`Inactive`,
};

const VEHICLE_TYPES: readonly Option[] = [
  { value: 'van', label: $localize`Van` },
  { value: 'minivan', label: $localize`Minivan` },
  { value: 'motorbike', label: $localize`Motorbike` },
  { value: 'truck', label: $localize`Truck` },
];

/** The types a vehicle can be given; the others stay on the vehicles that have them (#555). */
const OFFERED_VEHICLE_TYPES: readonly string[] = ['van', 'minivan'];

export function vehicleTypeLabel(type: string): string {
  return VEHICLE_TYPES.find((option) => option.value === type)?.label ?? type;
}

/**
 * A vehicle is a plate with its load and volume, available or not
 * (specification, Vehicles). It lives in Routes › Vehicles, which switches
 * its availability, so the form only has the vehicle itself.
 */
export const VEHICLES: MasterDataKind = {
  resource: 'vehicles',
  title: $localize`Vehicles`,
  singular: $localize`vehicle`,
  permission: 'fleet.manage',
  searchLabel: $localize`Plate`,
  columns: [],
  fields: [
    { key: 'plate_number', label: $localize`Plate`, input: 'text', required: true, maxlength: 10 },
    {
      key: 'type',
      label: $localize`Type`,
      input: 'select',
      required: true,
      options: VEHICLE_TYPES,
    },
    { key: 'warehouse_id', label: $localize`Base`, input: 'select', required: true, numeric: true },
    { key: 'make_model', label: $localize`Make and model`, input: 'text', maxlength: 80 },
    {
      key: 'max_load_kg',
      label: $localize`Maximum load (kg)`,
      input: 'number',
      required: true,
      min: 0,
      max: 99999.99,
      step: '0.01',
    },
    {
      key: 'max_volume_m3',
      label: $localize`Volume (m³)`,
      input: 'number',
      min: 0,
      max: 9999.99,
      step: '0.01',
    },
  ],
  // Mileage is out of scope (specification, Vehicles); a new vehicle is available.
  createDefaults: { mileage: 0, status: 'active' },
  deactivateLabel: $localize`Retire`,
  inactiveLabel: $localize`Retired`,
};

/**
 * The vehicle form for one vehicle, or for a new one: it offers the active
 * bases, and keeps the type and the base the vehicle already has.
 */
export function vehicleForm(
  bases: readonly MasterRecord[],
  vehicle: MasterRecord | null,
): MasterDataKind {
  const offered = bases.filter((base) => base.active || base.id === vehicle?.['warehouse_id']);
  const options: Readonly<Record<string, readonly Option[]>> = {
    type: VEHICLE_TYPES.filter(
      ({ value }) => OFFERED_VEHICLE_TYPES.includes(value) || value === vehicle?.['type'],
    ),
    warehouse_id: [
      // Nothing is chosen for the user: the empty option does not pass `required`.
      {
        value: '',
        label: offered.length ? $localize`Choose a base` : $localize`Create a base first`,
      },
      ...offered.map((base) => ({ value: String(base.id), label: String(base['name']) })),
    ],
  };
  return {
    ...VEHICLES,
    fields: VEHICLES.fields.map((field) =>
      options[field.key] ? { ...field, options: options[field.key] } : field,
    ),
  };
}

/** The bases (warehouses) the vehicles belong to (#555). */
export const BASES: MasterDataKind = {
  resource: 'warehouses',
  title: $localize`Bases`,
  singular: $localize`base`,
  permission: 'fleet.manage',
  searchLabel: $localize`Name`,
  columns: [
    { label: $localize`Name`, value: text('name') },
    { label: $localize`Address`, value: text('address') },
    { label: $localize`Postal code`, value: text('postal_code') },
    { label: $localize`City`, value: text('city') },
  ],
  fields: [
    { key: 'name', label: $localize`Name`, input: 'text', required: true, maxlength: 150 },
    { key: 'address', label: $localize`Address`, input: 'text', required: true, maxlength: 200 },
    {
      key: 'postal_code',
      label: $localize`Postal code`,
      input: 'text',
      required: true,
      maxlength: 5,
      placeholder: '28001',
    },
    { key: 'city', label: $localize`City`, input: 'text', required: true, maxlength: 80 },
    ...coordinates(false),
  ],
  deactivateLabel: $localize`Remove`,
  inactiveLabel: $localize`Removed`,
};

export const PICKUP_POINTS: MasterDataKind = {
  resource: 'pickup-points',
  title: $localize`Pickup points`,
  singular: $localize`pickup point`,
  permission: 'settings.manage',
  searchLabel: $localize`Name`,
  columns: [
    { label: $localize`Code`, value: text('code') },
    { label: $localize`Name`, value: text('name') },
    { label: $localize`Type`, value: labelled(PICKUP_TYPES, 'type') },
    { label: $localize`Address`, value: text('address') },
    { label: $localize`City`, value: text('city') },
    { label: $localize`Opening hours`, value: text('opening_hours') },
    { label: $localize`Services`, value: text('shipments') },
    { label: $localize`Orders delivered`, value: text('orders_delivered') },
    { label: $localize`Orders picked up`, value: text('orders_picked_up') },
    { label: $localize`Last shipment number`, value: text('last_shipment_number') },
  ],
  fields: [
    { key: 'name', label: $localize`Name`, input: 'text', required: true, maxlength: 150 },
    { key: 'type', label: $localize`Type`, input: 'select', required: true, options: PICKUP_TYPES },
    { key: 'tax_id', label: $localize`Tax ID`, input: 'text', maxlength: 15 },
    ...contact,
    { key: 'address', label: $localize`Address`, input: 'text', required: true, maxlength: 200 },
    {
      key: 'postal_code',
      label: $localize`Postal code`,
      input: 'text',
      required: true,
      maxlength: 5,
      placeholder: '28001',
    },
    { key: 'city', label: $localize`City`, input: 'text', required: true, maxlength: 80 },
    ...coordinates(true),
    {
      key: 'opening_hours',
      label: $localize`Opening hours`,
      input: 'text',
      placeholder: $localize`Mon-Fri 9:00-20:00, Sat 10:00-14:00`,
    },
    {
      key: 'commission_pct',
      label: $localize`Commission %`,
      input: 'number',
      required: true,
      min: 0,
      max: 100,
      step: '0.01',
    },
  ],
  adminControlsAvailability: true,
  deactivateLabel: $localize`Disable`,
  inactiveLabel: $localize`Disabled`,
};

/** The form of a new record: the first choice of each select, the rest empty. */
export function emptyValues(kind: MasterDataKind): FormValues {
  return Object.fromEntries(
    kind.fields.map((field) => [field.key, field.options?.[0]?.value ?? '']),
  );
}

/** The form of a record being edited. */
export function recordValues(kind: MasterDataKind, record: MasterRecord): FormValues {
  return Object.fromEntries(
    kind.fields.map((field) => {
      const value = record[field.key];
      return [field.key, value === null || value === undefined ? '' : String(value)];
    }),
  );
}

export function isShown(field: Field, values: FormValues): boolean {
  return !field.when || field.when(values);
}

/**
 * The body for the API: empty and hidden inputs are null, numbers are
 * numbers. The API validates every field again.
 */
export function toBody(kind: MasterDataKind, values: FormValues): Record<string, unknown> {
  return Object.fromEntries(
    kind.fields.map((field) => {
      const value = (values[field.key] ?? '').trim();
      if (field.boolean) return [field.key, isShown(field, values) && value === 'true'];
      if (!value || !isShown(field, values)) return [field.key, null];
      const numeric = field.input === 'number' || field.numeric;
      return [field.key, numeric ? Number(value.replace(',', '.')) : value];
    }),
  );
}
