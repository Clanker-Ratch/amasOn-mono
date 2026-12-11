/**
 * The logged-in employee, in the shape `GET /api/v1/auth/me` will return
 * (agreed in a comment on #14).
 */
export interface SessionUser {
  readonly email: string;
  readonly department: string;
  /** Permission codes such as `mail.read`. */
  readonly permissions: readonly string[];
}
