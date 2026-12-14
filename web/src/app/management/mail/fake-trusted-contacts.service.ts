import { Injectable } from '@angular/core';
import { TrustedContact, TrustedContactsService } from './trusted-contacts.service';

// TODO(#26): replace with an implementation that calls
// /api/v1/trusted-contacts once COM-02 is merged.

const STORAGE_KEY = 'amason.fake-trusted-contacts';

const SAMPLE_CONTACTS: readonly TrustedContact[] = [
  {
    id: 1,
    email: 'orders@ferreteria-lopez.es',
    name: 'Marta López',
    company: { kind: 'customer', name: 'Ferretería López' },
    status: 'approved',
  },
  {
    id: 2,
    email: 'sales@cartonajes-sur.es',
    name: 'Javier Ruiz',
    company: { kind: 'supplier', name: 'Cartonajes del Sur' },
    status: 'approved',
  },
  {
    id: 3,
    email: 'admin@bodegas-jerez.es',
    name: 'Lucía Moreno',
    company: { kind: 'customer', name: 'Bodegas Jerez' },
    status: 'pending',
  },
  {
    id: 4,
    email: 'info@etiquetas-malaga.es',
    name: 'Pedro Gil',
    company: { kind: 'supplier', name: 'Etiquetas Málaga' },
    status: 'pending',
  },
  {
    id: 5,
    email: 'offers@unknown-shop.example',
    name: 'Unknown shop',
    company: { kind: 'customer', name: 'Unknown shop' },
    status: 'rejected',
  },
];

/**
 * Contacts kept in session storage, so an approval survives a page reload and
 * is seen by the sample employees that log in on the same tab. New requests
 * come in through the public web (spec, "Corporate mail"), so there are only
 * the sample ones here.
 */
@Injectable()
export class FakeTrustedContactsService extends TrustedContactsService {
  async list(): Promise<TrustedContact[]> {
    return load().sort((a, b) => a.name.localeCompare(b.name));
  }

  async review(id: number, status: 'approved' | 'rejected'): Promise<void> {
    const contacts = load();
    const index = contacts.findIndex((contact) => contact.id === id);
    if (index === -1) throw new Error('This contact does not exist.');
    // As COM-02: only a pending request is reviewed.
    if (contacts[index].status !== 'pending') throw new Error('Already reviewed.');
    contacts[index] = { ...contacts[index], status };
    sessionStorage.setItem(STORAGE_KEY, JSON.stringify(contacts));
  }
}

function load(): TrustedContact[] {
  try {
    const stored = JSON.parse(sessionStorage.getItem(STORAGE_KEY) ?? 'null') as
      TrustedContact[] | null;
    return Array.isArray(stored) ? stored : structuredClone([...SAMPLE_CONTACTS]);
  } catch {
    return structuredClone([...SAMPLE_CONTACTS]);
  }
}
