import { Component, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import { Role, User, UsersService } from '../users/users.service';
import { AccessRule, AccessRules, AccessRulesService } from './access-rules.service';
import { StackedTable } from '../stacked-table/stacked-table';

/** What the person picked: a role or a person, as `kind:id`. */
type Choice = `role:${number}` | `user:${number}` | '';

/**
 * Who can do what in Documents (and so in FTP) and in mail, for one role or
 * one person (#558). The administrator uses it to explain and check the rules.
 */
@Component({
  selector: 'app-access-rules',
  imports: [StackedTable],
  templateUrl: './access-rules.html',
  styleUrl: './access-rules.css',
})
export class AccessRulesPage {
  private readonly service = inject(AccessRulesService);
  private readonly users = inject(UsersService);

  protected readonly roles = signal<readonly Role[]>([]);
  protected readonly people = signal<readonly User[]>([]);
  protected readonly choice = signal<Choice>('');
  protected readonly rules = signal<AccessRules | null>(null);
  protected readonly loading = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly noMailbox = $localize`no mailbox`;

  constructor() {
    void this.loadChoices();
  }

  protected async pick(choice: Choice): Promise<void> {
    this.choice.set(choice);
    this.rules.set(null);
    this.error.set(null);
    if (!choice) return;
    const [kind, id] = choice.split(':');
    this.loading.set(true);
    try {
      const rules =
        kind === 'role'
          ? await this.service.ofRole(Number(id))
          : await this.service.ofUser(Number(id));
      // A later pick wins over an answer that arrives late.
      if (this.choice() === choice) this.rules.set(rules);
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load the rules. Try again.`));
    } finally {
      this.loading.set(false);
    }
  }

  /** "role Sales", "this person", "their department"... */
  protected source(rule: AccessRule): string {
    switch (rule.via) {
      case 'role':
        return $localize`Role ${rule.role_name ?? ''}`.trim();
      case 'user':
        return $localize`This person`;
      case 'department':
        return $localize`Their department`;
      case 'company':
        return $localize`Whole company`;
      case 'drive':
        return $localize`Own drive`;
    }
  }

  private async loadChoices(): Promise<void> {
    try {
      const [roles, people] = await Promise.all([
        this.users.roles(),
        // Only employees and the administrator have documents and a mailbox.
        this.users.list({ group: 'system', active: true }),
      ]);
      this.roles.set([...roles].sort((a, b) => a.name.localeCompare(b.name)));
      this.people.set(
        people
          .filter((person) => person.type !== 'service')
          .sort((a, b) => a.email.localeCompare(b.email)),
      );
    } catch (error) {
      this.error.set(
        errorMessage(error, $localize`Could not load the roles and people. Try again.`),
      );
    }
  }
}
