//! Authentication helpers and account data still served by the monolith.

use sqlx::MySqlPool;

use crate::tables::sql;

pub use auth_service::credentials::*;

/// A customer account that is active, with an active customer record linked
/// to it. Returns the customer ID, which owns every order and shipment.
pub async fn active_customer(
    database: &MySqlPool,
    user_id: i32,
) -> Result<Option<i32>, sqlx::Error> {
    sqlx::query_scalar(&sql("SELECT c.id FROM {prefix}customer AS c
         JOIN {prefix}app_user AS u ON u.id = c.user_id
         WHERE u.id = ? AND u.active = 1 AND u.type = 'customer' AND c.active = 1"))
    .bind(user_id)
    .fetch_optional(database)
    .await
}

/// Whether the account has an approved driver application, which makes it an
/// outside driver (`v_collaborator.is_driver`). A customer that applied from
/// `/collaborate` is approved without changing its account type, so both
/// types count, as in `account_services`.
pub async fn approved_driver(database: &MySqlPool, user_id: i32) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(&sql(
        "SELECT EXISTS(SELECT 1 FROM {prefix}v_collaborator AS c
         JOIN {prefix}app_user AS u ON u.id = c.user_id
         WHERE u.id = ? AND u.active = 1 AND u.type IN ('collaborator', 'customer')
           AND c.active = 1 AND c.is_driver <> 0)",
    ))
    .bind(user_id)
    .fetch_one(database)
    .await
}

/// The views of the PWA, besides management and the customer area, that an
/// account may open: `driver` and `pickup_point` for a collaborator with an
/// approved application, `seller` for one with an agreement in force (all from
/// `v_collaborator`, linked by `collaborator.user_id`, whatever the account
/// type), and `pickup_point` too for the account of an active own point
/// (`pickup_point.user_id`). Employee drivers come from `routes.drive`.
pub async fn account_services(
    database: &MySqlPool,
    user_id: i32,
) -> Result<Vec<&'static str>, sqlx::Error> {
    let (driver, pickup_point, seller) = sqlx::query_as::<_, (bool, bool, bool)>(&sql(
        "SELECT COALESCE(MAX(c.is_driver <> 0), 0) = 1,
                COALESCE(MAX(c.is_pickup_point <> 0), 0) = 1
                    OR EXISTS(SELECT 1 FROM {prefix}pickup_point AS p
                              WHERE p.user_id = ? AND p.active = 1),
                COALESCE(MAX(c.is_seller <> 0), 0) = 1
         FROM {prefix}v_collaborator AS c
         WHERE c.user_id = ? AND c.active = 1",
    ))
    .bind(user_id)
    .bind(user_id)
    .fetch_one(database)
    .await?;
    Ok([
        ("driver", driver),
        ("pickup_point", pickup_point),
        ("seller", seller),
    ]
    .into_iter()
    .filter_map(|(service, allowed)| allowed.then_some(service))
    .collect())
}
