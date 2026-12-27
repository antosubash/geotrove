use laravel::inertia::{self, Page, props};
use serde_json::{Value, json};

use super::PER_PAGE;
use crate::services::sizes::readable_size;
use crate::services::storage_use::{self, StorageUse};

pub async fn index() -> laravel::Result<Page> {
    let total = storage_use::in_total().await?;
    let owners = storage_use::largest_first(PER_PAGE).await?.map(|owner| {
        json!({
            "id": owner.owner_id,
            "name": owner.name,
            "email": owner.email,
            "used": readable(owner.used()),
        })
    });

    Ok(inertia::render(
        "admin/storage",
        props! { "total" => readable(total), "unmeasured" => total.unmeasured, owners },
    ))
}

fn readable(used: StorageUse) -> Value {
    json!({
        "originals": readable_size(used.originals.unsigned_abs()),
        "derived": readable_size(used.derived.unsigned_abs()),
        "total": readable_size(used.total()),
    })
}
