import {
  Component,
  computed,
  inject,
  input,
  numberAttribute,
  OnInit,
  signal,
  viewChild,
} from '@angular/core';
import { RouterLink } from '@angular/router';
import { errorMessage, hasStatus } from '../../../api/api-error';
import { DocumentsService, DocumentSummary, Folder } from '../../documents/documents.service';
import { formatSentAt } from '../../mail/mail.service';
import {
  AgreementDetail,
  CLOSING_ACTIONS,
  ClosingAction,
  Proposer,
  SellersService,
  STATUS_LABELS,
} from '../sellers.service';
import { TermsForm } from '../terms-form/terms-form';

const ACTION_LABELS: Readonly<Record<ClosingAction, string>> = {
  reject: $localize`Reject`,
  suspend: $localize`Suspend`,
  terminate: $localize`Terminate`,
};

/**
 * One agreement with a seller (MKT-05): the history of its negotiation, new
 * proposals and counter-proposals, accepting it with the signed contract,
 * and rejecting, suspending or terminating it.
 */
@Component({
  selector: 'app-agreement-detail',
  imports: [RouterLink, TermsForm],
  templateUrl: './agreement-detail.html',
  styleUrl: '../sellers.css',
})
export class AgreementDetailPage implements OnInit {
  protected readonly aria = {
    seller: $localize`Seller`,
  };

  private readonly service = inject(SellersService);
  private readonly files = inject(DocumentsService);
  private readonly termsForm = viewChild(TermsForm);

  readonly id = input.required({ transform: numberAttribute });

  protected readonly agreement = signal<AgreementDetail | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly actionError = signal<string | null>(null);
  protected readonly saving = signal(false);
  protected readonly proposedBy = signal<Proposer>('collaborator');
  /** Folders of Documents to look for the signed contract in. */
  protected readonly folders = signal<Folder[]>([]);
  /** Files of the chosen folder. */
  protected readonly documents = signal<DocumentSummary[]>([]);
  protected readonly contract = signal('');
  private folderId = 0;
  protected readonly action = signal<ClosingAction | null>(null);
  protected readonly reason = signal('');
  protected readonly labels = STATUS_LABELS;
  protected readonly actionLabels = ACTION_LABELS;
  protected readonly formatDate = formatSentAt;

  protected readonly negotiating = computed(() => this.agreement()?.status === 'negotiating');
  protected readonly actions = computed(() => {
    const agreement = this.agreement();
    return agreement ? CLOSING_ACTIONS[agreement.status] : [];
  });
  /** The proposal that agreeing would accept. */
  protected readonly lastStep = computed(() => this.agreement()?.steps.at(-1) ?? null);

  ngOnInit(): void {
    this.service.agreement(this.id()).then(
      (agreement) => {
        this.agreement.set(agreement);
        if (agreement.status === 'negotiating') void this.loadFolders();
      },
      (error) =>
        this.error.set(
          hasStatus(error, 404)
            ? $localize`This agreement does not exist.`
            : errorMessage(error, $localize`Could not load the agreement. Try again.`),
        ),
    );
  }

  protected async propose(): Promise<void> {
    const terms = this.termsForm()?.read();
    if (!terms) return;
    const proposedBy = this.proposedBy();
    if (await this.run(() => this.service.propose(this.id(), proposedBy, terms))) {
      this.termsForm()?.clearComment();
    }
  }

  /** Lists the files of a folder; the contract chosen before is dropped. */
  protected async chooseFolder(value: string): Promise<void> {
    const folderId = Number(value);
    this.folderId = folderId;
    this.contract.set('');
    this.documents.set([]);
    if (!folderId) return;
    try {
      const documents = await this.files.documents(folderId);
      // A slower answer for a folder chosen earlier is ignored.
      if (this.folderId === folderId) this.documents.set(documents);
    } catch (error) {
      this.actionError.set(errorMessage(error, $localize`Could not load the files. Try again.`));
    }
  }

  protected async agree(): Promise<void> {
    const document = Number(this.contract());
    if (!document) {
      this.actionError.set($localize`Choose the signed contract.`);
      return;
    }
    await this.run(() => this.service.agree(this.id(), document));
  }

  protected choose(action: ClosingAction): void {
    this.action.set(this.action() === action ? null : action);
    this.reason.set('');
    this.actionError.set(null);
  }

  protected async close(): Promise<void> {
    const action = this.action();
    if (!action) return;
    const reason = this.reason().trim();
    if (!reason) {
      this.actionError.set($localize`A reason is required.`);
      return;
    }
    if (await this.run(() => this.service.close(this.id(), action, reason))) {
      this.action.set(null);
      this.reason.set('');
    }
  }

  private async loadFolders(): Promise<void> {
    try {
      this.folders.set(await this.files.folders());
    } catch (error) {
      this.actionError.set(errorMessage(error, $localize`Could not load the folders. Try again.`));
    }
  }

  /** Runs one change and shows the agreement as the API returns it. */
  private async run(change: () => Promise<AgreementDetail>): Promise<boolean> {
    this.actionError.set(null);
    this.saving.set(true);
    try {
      this.agreement.set(await change());
      return true;
    } catch (error) {
      this.actionError.set(errorMessage(error, $localize`Could not save the change. Try again.`));
      return false;
    } finally {
      this.saving.set(false);
    }
  }
}
