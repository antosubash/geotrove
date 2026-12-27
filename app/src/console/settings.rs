//! See and change the settings. Laravel stores them, but only has a command to delete them.

use laravel::console::{Console, command};
use laravel::feature::{self, AnyFlag};
use serde_json::Value;

use crate::settings;

/// Show every setting, its value and what it is for.
#[command("settings:list")]
pub async fn list(console: &mut Console) -> laravel::Result<()> {
    let mut rows = Vec::new();
    for setting in feature::defined() {
        let value = feature::value(&setting).await?;
        rows.push([
            setting.name().to_owned(),
            shown(&setting, &value),
            settings::describe(setting.name()).unwrap_or_default().to_owned(),
        ]);
    }
    console.table(["Setting", "Value", "What it is for"], rows);

    Ok(())
}

/// Change a setting. The app and its workers follow at once, without a restart.
#[command("settings:set")]
pub async fn set(
    /// The name, as `settings:list` shows it.
    name: String,
    /// The new value.
    value: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(setting) = find(&name, console) else {
        return Ok(1);
    };
    // A word that is not JSON, such as an email address, is text.
    let value = serde_json::from_str(&value).unwrap_or(Value::String(value));

    let changed = if value == Value::Bool(false) && !setting.is_rich() {
        feature::deactivate(&setting).await
    } else {
        feature::activate_with(&setting, value).await
    };
    match changed {
        Ok(()) => {
            let value = feature::value(&setting).await?;
            console.success(format!("{name} is now {}.", shown(&setting, &value)));
            Ok(0)
        }
        // The value does not fit. The old one stays.
        Err(error) if error.status() == 422 => {
            console.error(error.to_string());
            Ok(1)
        }
        Err(error) => Err(error),
    }
}

/// Give a setting its default again.
#[command("settings:reset")]
pub async fn reset(
    /// The name, as `settings:list` shows it.
    name: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(setting) = find(&name, console) else {
        return Ok(1);
    };
    feature::forget(&setting).await?;
    let value = feature::value(&setting).await?;
    console.success(format!("{name} is {} again.", shown(&setting, &value)));

    Ok(0)
}

fn find(name: &str, console: &mut Console) -> Option<AnyFlag> {
    let setting = feature::find(name);
    if setting.is_none() {
        console.error(format!("There is no setting {name}. `settings:list` shows them all."));
    }

    setting
}

fn shown(setting: &AnyFlag, value: &Value) -> String {
    match value {
        // How Laravel stores the absence of a value.
        Value::Bool(false) if setting.is_rich() => "not set".to_owned(),
        Value::String(text) => text.clone(),
        value => value.to_string(),
    }
}
