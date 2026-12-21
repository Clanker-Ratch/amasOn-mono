/**
 * What the user reads for each error code of the API, in the language of the
 * page. The English text is the API's own message; a code that is not here
 * shows that message as it comes.
 */
export const API_ERROR_MESSAGES: Readonly<Record<string, string>> = {
  BASE_HAS_VEHICLES: $localize`The base still has active vehicles`,
  DUPLICATE_MASTER_DATA: $localize`A record with the same identifier already exists`,
  DUPLICATE_WAREHOUSE_NAME: $localize`A base with that name already exists`,
  INVALID_VEHICLE_BASE: $localize`Choose an existing active vehicle base`,
  INVALID_VEHICLE_TYPE: $localize`Choose a valid vehicle type`,
  INVALID_WAREHOUSE: $localize`Enter a valid base name, address, postal code and coordinates`,
  VEHICLE_BASE_REQUIRED: $localize`Choose a base for the vehicle`,
  VEHICLE_HAS_ROUTES: $localize`The vehicle still has open routes`,
  VEHICLE_HAS_SHIPMENTS: $localize`The vehicle still has pending shipments`,
};
