use super::*;
use crate::wardn::SharedWardn;

/// Asks Wardn first, then answers from the cache, so a Wardn that is down
/// still gives the last list and when it was fetched (#227).
pub(super) async fn org_members(
    wardn: Option<Extension<SharedWardn>>,
) -> Result<Json<Value>, ApiError> {
    let Some(Extension(wardn)) = wardn else {
        return Err(not_found("org is not connected to Wardn"));
    };
    wardn.refresh().await;
    let Some((members, as_of)) = wardn.members().await else {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "Wardn has not answered yet".into(),
        ));
    };
    Ok(Json(json!({ "members": members, "as_of": as_of })))
}
