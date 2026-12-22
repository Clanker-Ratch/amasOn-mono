import { provideHttpClient, withInterceptors } from '@angular/common/http';
import {
  ApplicationConfig,
  inject,
  isDevMode,
  provideAppInitializer,
  provideBrowserGlobalErrorListeners,
} from '@angular/core';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { provideServiceWorker } from '@angular/service-worker';
import { routes } from './app.routes';
import { AccountService } from './account/account.service';
import { ApiAccountService } from './account/api-account.service';
import { apiAuthInterceptor } from './auth/api-auth.interceptor';
import { ApiAuthService } from './auth/api-auth.service';
import { AuthService } from './auth/auth.service';
import { ApiAlertsService } from './management/alerts/api-alerts.service';
import { AlertsService } from './management/alerts/alerts.service';
import { ApiMailService } from './management/mail/api-mail.service';
import { MailService } from './management/mail/mail.service';
import { AccessRulesService } from './management/access-rules/access-rules.service';
import { ApiAccessRulesService } from './management/access-rules/api-access-rules.service';
import { ApiAuditLogService } from './management/audit-log/api-audit-log.service';
import { AuditLogService } from './management/audit-log/audit-log.service';
import { ApiBillingService } from './management/billing/api-billing.service';
import { BillingService } from './management/billing/billing.service';
import { ApiInvoicesService } from './management/invoices/api-invoices.service';
import { InvoicesService } from './management/invoices/invoices.service';
import { ApiOrdersService } from './management/orders/api-orders.service';
import { OrdersService } from './management/orders/orders.service';
import { ApiReportsService } from './management/reports/api-reports.service';
import { ReportsService } from './management/reports/reports.service';
import { ApiMasterDataService } from './management/master-data/api-master-data.service';
import { MasterDataService } from './management/master-data/master-data.service';
import { ApiSellersService } from './management/sellers/api-sellers.service';
import { SellersService } from './management/sellers/sellers.service';
import { ApiMarketplaceService } from './management/marketplace/api-marketplace.service';
import { MarketplaceService } from './management/marketplace/marketplace.service';
import { ApiDashboardService } from './management/home/api-dashboard.service';
import { DashboardService } from './management/home/dashboard.service';
import { ApiPayoutsService } from './management/payouts/api-payouts.service';
import { PayoutsService } from './management/payouts/payouts.service';
import { ApiUsersService } from './management/users/api-users.service';
import { UsersService } from './management/users/users.service';
import { ApiShipmentsService } from './management/shipments/api-shipments.service';
import { ShipmentsService } from './management/shipments/shipments.service';
import { ApiDeliveryRoutesService } from './management/delivery-routes/api-delivery-routes.service';
import { DeliveryRoutesService } from './management/delivery-routes/delivery-routes.service';
import { ApiCollaboratorApplicationsService } from './management/collaborators/api-collaborator-applications.service';
import { CollaboratorApplicationsService } from './management/collaborators/collaborator-applications.service';
import { ApiDocumentsService } from './management/documents/api-documents.service';
import { DocumentsService } from './management/documents/documents.service';
import { ApiPickupPointsService } from './public/pickup-points/api-pickup-points.service';
import { PickupPointsService } from './public/pickup-points/pickup-points.service';
import { ApiPrepaidShipmentsService } from './public/send-parcel/api-prepaid-shipments.service';
import { PrepaidShipmentsService } from './public/send-parcel/prepaid-shipments.service';
import { ApiSellerProductsService } from './seller/api-seller-products.service';
import { ApiSellerPanelService } from './seller/api-seller-panel.service';
import { SellerPanelService } from './seller/seller-panel.service';
import { SellerProductsService } from './seller/seller-products.service';
import { ApiMyApplicationsService } from './public/collaborate/api-my-applications.service';
import { MyApplicationsService } from './public/collaborate/my-applications.service';
import { ApiHelpTicketsService } from './public/help/api-help-tickets.service';
import { HelpTicketsService } from './public/help/help-tickets.service';
import { CatalogueService } from './public/store/catalogue.service';
import { ApiCatalogueService } from './public/store/api-catalogue.service';
import { StoreOrdersService } from './public/store/store-orders.service';
import { ApiStoreOrdersService } from './public/store/api-store-orders.service';

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideRouter(routes, withComponentInputBinding()),
    provideHttpClient(withInterceptors([apiAuthInterceptor])),
    { provide: AuthService, useExisting: ApiAuthService },
    // Before the first page opens, so a reload keeps the employee logged in.
    provideAppInitializer(() => inject(ApiAuthService).restore()),
    { provide: AlertsService, useClass: ApiAlertsService },
    { provide: MailService, useClass: ApiMailService },
    { provide: ShipmentsService, useClass: ApiShipmentsService },
    { provide: DeliveryRoutesService, useClass: ApiDeliveryRoutesService },
    { provide: DocumentsService, useClass: ApiDocumentsService },
    { provide: AuditLogService, useClass: ApiAuditLogService },
    { provide: AccessRulesService, useClass: ApiAccessRulesService },
    { provide: BillingService, useClass: ApiBillingService },
    { provide: InvoicesService, useClass: ApiInvoicesService },
    { provide: MasterDataService, useClass: ApiMasterDataService },
    { provide: OrdersService, useClass: ApiOrdersService },
    { provide: ReportsService, useClass: ApiReportsService },
    { provide: CollaboratorApplicationsService, useClass: ApiCollaboratorApplicationsService },
    { provide: SellersService, useClass: ApiSellersService },
    { provide: MarketplaceService, useClass: ApiMarketplaceService },
    { provide: PayoutsService, useClass: ApiPayoutsService },
    { provide: DashboardService, useClass: ApiDashboardService },
    { provide: UsersService, useClass: ApiUsersService },
    // TODO: switch to the API implementation once GET /api/v1/public/pickup-points exists.
    { provide: PickupPointsService, useClass: ApiPickupPointsService },
    { provide: PrepaidShipmentsService, useClass: ApiPrepaidShipmentsService },
    { provide: AccountService, useClass: ApiAccountService },
    { provide: MyApplicationsService, useClass: ApiMyApplicationsService },
    { provide: SellerProductsService, useClass: ApiSellerProductsService },
    { provide: SellerPanelService, useClass: ApiSellerPanelService },
    // TODO: switch to the API implementation once the public catalogue endpoints exist (#237).
    { provide: CatalogueService, useClass: ApiCatalogueService },
    { provide: StoreOrdersService, useClass: ApiStoreOrdersService },
    { provide: HelpTicketsService, useClass: ApiHelpTicketsService },
    // Makes the web installable as the driver app (APP-01). Off with `npm start`,
    // so the dev server always serves fresh files instead of a cached copy.
    provideServiceWorker('ngsw-worker.js', {
      enabled: !isDevMode(),
      registrationStrategy: 'registerWhenStable:30000',
    }),
  ],
};
