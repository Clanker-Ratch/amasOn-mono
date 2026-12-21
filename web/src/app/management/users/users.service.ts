/**
 * Users and roles (USR-07), in the shape of `/api/v1/users`, `/api/v1/roles`
 * and `/api/v1/departments` in `docs/specification.md`. Components depend on
 * this class only; `app.config.ts` decides which implementation runs.
 */
export abstract class UsersService {
  abstract list(filters: UserFilters): Promise<User[]>;

  /** The user and the ids of their roles. */
  abstract get(id: number): Promise<UserWithRoles>;

  abstract create(user: NewUser): Promise<User>;

  /** Changes only the fields that are set; `active` activates or deactivates. */
  abstract update(id: number, patch: UserPatch): Promise<User>;

  /** The roles the caller manages: every one, or those of their department. */
  abstract roles(): Promise<Role[]>;

  /** The departments the caller manages: every one, or their own. */
  abstract departments(): Promise<Department[]>;

  abstract assignRole(userId: number, roleId: number): Promise<void>;

  abstract revokeRole(userId: number, roleId: number): Promise<void>;

  /**
   * A new password for the user's standard mail client (IMAP and SMTP).
   * Administrator only; any earlier one stops working.
   */
  abstract mailClientPassword(userId: number): Promise<MailClientAccess>;
}

/** What a mail client such as Thunderbird needs. The password is shown once. */
export interface MailClientAccess {
  /** The user name of the mailbox, its address on the mail server. */
  readonly mailbox: string;
  readonly password: string;
  readonly host: string;
  /** IMAP with SSL/TLS. */
  readonly imap_port: number;
  /** SMTP with SSL/TLS. */
  readonly smtp_port: number;
}

/** `service` accounts are created by the backend, never from this screen. */
export type UserType = 'admin' | 'employee' | 'collaborator' | 'customer' | 'service';

/** The tabs of the users screen (`group` of `GET /api/v1/users`). */
export type UserGroup = 'system' | 'collaborators' | 'customers';

/** What a collaborator was admitted to, whatever its account type. */
export type CollaboratorService = 'driver' | 'pickup_point' | 'seller';

export interface User {
  readonly id: number;
  readonly email: string;
  readonly name: string;
  readonly last_name: string | null;
  readonly phone: string | null;
  readonly type: UserType;
  readonly department_id: number | null;
  readonly active: boolean;
  /** Only in the list. */
  readonly services?: readonly CollaboratorService[];
}

export interface UserWithRoles extends User {
  readonly role_ids: number[];
}

export interface UserFilters {
  readonly group?: UserGroup;
  readonly type?: UserType;
  readonly department_id?: number;
  readonly active?: boolean;
}

export interface NewUser {
  readonly email: string;
  readonly name: string;
  readonly last_name?: string;
  readonly phone?: string;
  readonly department_id?: number;
  readonly type: Exclude<UserType, 'service'>;
  readonly password: string;
  /** Required for a collaborator and refused for any other type. */
  readonly collaborator?: NewCollaborator;
}

/** The person or company behind a collaborator account. */
export interface NewCollaborator {
  readonly type: 'individual' | 'company';
  readonly tax_id: string;
  readonly legal_name: string;
}

/** `null` clears an optional field. */
export interface UserPatch {
  readonly email?: string;
  readonly name?: string;
  readonly last_name?: string | null;
  readonly phone?: string | null;
  readonly department_id?: number | null;
  readonly active?: boolean;
}

export interface Role {
  readonly id: number;
  readonly name: string;
  /** Null for a role that any department can hold. */
  readonly department_id: number | null;
}

export interface Department {
  readonly id: number;
  readonly name: string;
}

/** The lengths the API accepts. */
export const USER_LIMITS = {
  email: 150,
  name: 80,
  lastName: 120,
  phone: 20,
  minPassword: 10,
} as const;

export const USER_TYPE_LABELS: Readonly<Record<UserType, string>> = {
  admin: 'Administrator',
  employee: 'Employee',
  collaborator: 'Collaborator',
  customer: 'Customer',
  service: 'Service',
};

export const USER_GROUP_LABELS: Readonly<Record<UserGroup, string>> = {
  system: 'System',
  collaborators: 'Collaborators',
  customers: 'Customers',
};

export const SERVICE_LABELS: Readonly<Record<CollaboratorService, string>> = {
  driver: 'Driver',
  pickup_point: 'Pickup point',
  seller: 'Seller',
};
