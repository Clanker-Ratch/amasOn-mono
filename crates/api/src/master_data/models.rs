use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::{MasterData, invalid, opening_hours};
use crate::error::AppError;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Supplier {
    tax_id: String,
    name: String,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
}

impl MasterData for Supplier {
    const TABLE: &'static str = "supplier";
    const ENTITY: &'static str = "supplier";
    const PERMISSION: &'static str = "suppliers.manage";
    const COLUMNS: &'static [&'static str] = &["tax_id", "name", "email", "phone", "address"];
    const SEARCH: &'static str = "name";
    const SEARCH_PREFIX: Option<&'static str> = Some("tax_id");
    const UPDATED_AT: bool = true;

    fn validate(&mut self) -> Result<(), AppError> {
        self.tax_id = self.tax_id.trim().to_ascii_uppercase();
        trim(&mut self.name);
        if !text(&self.tax_id, 15)
            || !text(&self.name, 150)
            || !email(&self.email)
            || !optional(&self.phone, 20)
            || !optional(&self.address, 200)
        {
            return Err(invalid("Invalid supplier details"));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Item {
    supplier_id: Option<i32>,
    reference: String,
    name: String,
    description: Option<String>,
    #[serde(default)]
    is_own: bool,
    price_cents: Option<i32>,
    #[serde(default = "standard_vat")]
    vat_rate: f64,
    weight_grams: Option<i32>,
    stock: Option<i32>,
    min_stock: Option<i32>,
}

impl MasterData for Item {
    const TABLE: &'static str = "product";
    const ENTITY: &'static str = "item";
    const PERMISSION: &'static str = "items.manage";
    const COLUMNS: &'static [&'static str] = &[
        "supplier_id",
        "reference",
        "name",
        "description",
        "is_own",
        "price_cents",
        "vat_rate",
        "weight_g",
        "stock",
        "min_stock",
    ];
    const SEARCH: &'static str = "name";
    const SEARCH_PREFIX: Option<&'static str> = Some("reference");
    const SUPPLIER_LINK: bool = true;
    const BOOLEAN_FIELDS: &'static [&'static str] = &["is_own"];
    const UPDATED_AT: bool = true;

    fn field_name(column: &'static str) -> &'static str {
        if column == "weight_g" {
            "weight_grams"
        } else {
            column
        }
    }

    fn validate(&mut self) -> Result<(), AppError> {
        trim(&mut self.name);
        self.reference = self.reference.trim().to_ascii_uppercase();
        let values = [
            self.price_cents,
            self.weight_grams,
            self.stock,
            self.min_stock,
        ];
        if !text(&self.reference, 40)
            || !text(&self.name, 150)
            || !decimal(self.vat_rate, 100.0)
            || values.into_iter().flatten().any(|value| value < 0)
            || self.supplier_id.is_some_and(|id| id <= 0)
            || self
                .description
                .as_ref()
                .is_some_and(|value| value.len() > 65_535 || value.contains('\0'))
        {
            return Err(invalid("Invalid item details"));
        }
        Ok(())
    }
}

fn standard_vat() -> f64 {
    21.0
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CustomerType {
    Individual,
    Company,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum BillingMode {
    Immediate,
    FixedDate,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Customer {
    #[serde(rename = "type")]
    kind: CustomerType,
    tax_id: String,
    name: String,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
    postal_code: Option<String>,
    city: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    billing_mode: BillingMode,
    billing_day: Option<u8>,
    max_installments: u8,
}

impl MasterData for Customer {
    const TABLE: &'static str = "customer";
    const SOURCE: &'static str = "v_customer";
    const ENTITY: &'static str = "customer";
    const PERMISSION: &'static str = "customers.manage";
    const SEARCH: &'static str = "name";
    const SEARCH_PREFIX: Option<&'static str> = Some("tax_id");
    const UPDATED_AT: bool = true;
    const COLUMNS: &'static [&'static str] = &[
        "type",
        "tax_id",
        "name",
        "email",
        "phone",
        "address",
        "postal_code",
        "city",
        "latitude",
        "longitude",
        "billing_mode",
        "billing_day",
        "max_installments",
    ];
    const READ_ONLY: &'static [&'static str] = &["province"];

    fn validate(&mut self) -> Result<(), AppError> {
        self.tax_id = self.tax_id.trim().to_ascii_uppercase();
        trim(&mut self.name);
        let valid_day = match self.billing_mode {
            BillingMode::Immediate => self.billing_day.is_none(),
            BillingMode::FixedDate => self.billing_day.is_some_and(|day| (1..=31).contains(&day)),
        };
        if !text(&self.name, 150)
            || !text(&self.tax_id, 15)
            || !email(&self.email)
            || !optional(&self.phone, 20)
            || !optional(&self.address, 200)
            || !optional(&self.city, 80)
            || self
                .postal_code
                .as_deref()
                .is_some_and(|postal| !postcode(postal))
            || !valid_day
            || !(1..=3).contains(&self.max_installments)
            || !coordinates(self.latitude, self.longitude)
        {
            return Err(invalid("Invalid customer details"));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum VehicleType {
    Motorbike,
    Van,
    Truck,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum VehicleStatus {
    Active,
    BrokenDown,
    InWorkshop,
    Decommissioned,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Vehicle {
    plate_number: String,
    #[serde(rename = "type")]
    kind: VehicleType,
    make_model: Option<String>,
    max_load_kg: f64,
    max_volume_m3: Option<f64>,
    mileage: i32,
    inspection_date: Option<String>,
    next_service_date: Option<String>,
    status: VehicleStatus,
    notes: Option<String>,
}

impl MasterData for Vehicle {
    const TABLE: &'static str = "vehicle";
    const SOURCE: &'static str = "v_vehicle";
    const ENTITY: &'static str = "vehicle";
    const PERMISSION: &'static str = "fleet.manage";
    const SEARCH: &'static str = "plate_number";
    const ACTIVE: &'static str = "status <> 'decommissioned'";
    const DEACTIVATE: &'static str = "status = 'decommissioned'";
    const DATE_STAMP: bool = false;
    const COLUMNS: &'static [&'static str] = &[
        "plate_number",
        "type",
        "model_id",
        "max_load_kg",
        "max_volume_m3",
        "mileage",
        "inspection_date",
        "next_service_date",
        "status",
        "notes",
    ];
    const READ_ONLY: &'static [&'static str] = &["required_license"];
    const MODEL_LINK: bool = true;

    fn field_name(column: &'static str) -> &'static str {
        if column == "model_id" {
            "make_model"
        } else {
            column
        }
    }

    fn read(column: &'static str) -> &'static str {
        if column == "model_id" {
            "TRIM(CONCAT(make,' ',model))"
        } else {
            column
        }
    }

    fn validate(&mut self) -> Result<(), AppError> {
        self.plate_number = self.plate_number.trim().to_ascii_uppercase();
        if let Some(name) = &mut self.make_model {
            *name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        if !text(&self.plate_number, 10)
            || !optional(&self.make_model, 80)
            || !optional(&self.notes, 255)
            || self.mileage < 0
            || !decimal(self.max_load_kg, 99999.99)
            || self
                .max_volume_m3
                .is_some_and(|value| !decimal(value, 9999.99))
            || !date(&self.inspection_date)
            || !date(&self.next_service_date)
        {
            return Err(invalid("Invalid vehicle details"));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PickupType {
    Own,
    External,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PickupPoint {
    name: String,
    #[serde(rename = "type")]
    kind: PickupType,
    tax_id: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    address: String,
    postal_code: String,
    city: String,
    latitude: f64,
    longitude: f64,
    opening_hours: Option<String>,
    commission_pct: f64,
}

impl MasterData for PickupPoint {
    const TABLE: &'static str = "pickup_point";
    const ENTITY: &'static str = "pickup_point";
    const PERMISSION: &'static str = "settings.manage";
    const SEARCH: &'static str = "name";
    const ADMIN_CONTROLS_AVAILABILITY: bool = true;
    const CREATED_BY: bool = true;
    const COLUMNS: &'static [&'static str] = &[
        "name",
        "type",
        "tax_id",
        "phone",
        "email",
        "address",
        "postal_code",
        "city",
        "latitude",
        "longitude",
        "commission_pct",
    ];
    const OPENING_HOURS: bool = true;

    fn validate(&mut self) -> Result<(), AppError> {
        trim(&mut self.name);
        trim(&mut self.address);
        trim(&mut self.city);
        if let Some(hours) = &mut self.opening_hours {
            *hours = opening_hours::parse(hours)
                .map(|slots| opening_hours::display(&slots))
                .ok_or_else(|| {
                    invalid("Write the opening hours as Mon-Fri 9:00-20:00, Sat 10:00-14:00")
                })?;
        }
        if !text(&self.name, 150)
            || !text(&self.address, 200)
            || !text(&self.city, 80)
            || !postcode(&self.postal_code)
            || !optional(&self.tax_id, 15)
            || !optional(&self.phone, 20)
            || !email(&self.email)
            || !coordinates(Some(self.latitude), Some(self.longitude))
            || !decimal(self.commission_pct, 100.0)
        {
            return Err(invalid("Invalid pickup point details"));
        }
        Ok(())
    }
}

fn trim(value: &mut String) {
    *value = value.trim().to_owned();
}

fn text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.chars().count() <= max && !value.chars().any(char::is_control)
}

fn optional(value: &Option<String>, max: usize) -> bool {
    value.as_deref().is_none_or(|value| text(value, max))
}

fn postcode(value: &str) -> bool {
    value.len() == 5 && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn email(value: &Option<String>) -> bool {
    value.as_deref().is_none_or(|value| {
        text(value, 150)
            && !value.chars().any(char::is_whitespace)
            && value.split_once('@').is_some_and(|(local, domain)| {
                !local.is_empty() && !domain.is_empty() && !domain.contains('@')
            })
    })
}

fn coordinates(latitude: Option<f64>, longitude: Option<f64>) -> bool {
    latitude.is_none_or(|value| (-90.0..=90.0).contains(&value))
        && longitude.is_none_or(|value| (-180.0..=180.0).contains(&value))
}

fn decimal(value: f64, max: f64) -> bool {
    (0.0..=max).contains(&value)
}

fn date(value: &Option<String>) -> bool {
    value.as_deref().is_none_or(|value| {
        value.len() == 10 && NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
    })
}
