/**
 * The file and mail rules of a role or a person (#558), in the shape of
 * `GET /api/v1/access-rules` in `docs/specification.md`. Only the
 * administrator reads them. Components depend on this class only;
 * `app.config.ts` decides which implementation runs.
 */
export abstract class AccessRulesService {
  abstract ofRole(id: number): Promise<AccessRules>;

  abstract ofUser(id: number): Promise<AccessRules>;
}

/** `owner` is the owner of a private drive. */
export type AccessLevel = 'view' | 'edit' | 'owner';

/** Where a grant comes from. */
export type RuleSource = 'role' | 'user' | 'department' | 'company' | 'drive';

export interface AccessRule {
  /** Folder id, or document id in the documents list. */
  readonly id: number;
  /** The folder's path, or the path of the document's folder. */
  readonly path: string;
  /** The document's name; `null` for a folder. */
  readonly name: string | null;
  readonly access_level: AccessLevel;
  readonly via: RuleSource;
  /** The role, when `via` is `role`. */
  readonly role_name: string | null;
}

export interface RoleMember {
  readonly id: number;
  readonly email: string;
  /** Null when the environment has no mail server. */
  readonly mailbox: string | null;
}

export interface Named {
  readonly id: number;
  readonly name: string;
}

export type RuleHolder =
  | {
      readonly type: 'role';
      readonly id: number;
      readonly name: string;
      readonly members: readonly RoleMember[];
    }
  | {
      readonly type: 'user';
      readonly id: number;
      readonly name: string;
      readonly email: string;
      readonly mailbox: string | null;
      readonly roles: readonly Named[];
      readonly department: Named | null;
      /** The administrator opens every shared drive whatever the grants say. */
      readonly administrator: boolean;
    };

export interface AccessRules {
  readonly holder: RuleHolder;
  readonly folders: readonly AccessRule[];
  readonly documents: readonly AccessRule[];
}
