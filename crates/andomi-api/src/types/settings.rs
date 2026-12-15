//! Settings (architecture.md §5.7).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::common::{HelperId, JsonObject, VersionOne};

/// `0.75 | 1 | 1.25 | 1.5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
#[serde(try_from = "f64", into = "serde_json::Number")]
#[cfg_attr(feature = "codegen", ts(type = "0.75 | 1 | 1.25 | 1.5"))]
pub enum PetScale {
    X0_75,
    X1,
    X1_25,
    X1_5,
}

impl From<PetScale> for f64 {
    fn from(value: PetScale) -> f64 {
        match value {
            PetScale::X0_75 => 0.75,
            PetScale::X1 => 1.0,
            PetScale::X1_25 => 1.25,
            PetScale::X1_5 => 1.5,
        }
    }
}

impl From<PetScale> for serde_json::Number {
    fn from(value: PetScale) -> Self {
        match value {
            // Written as `1`, like the other JSON writers do.
            PetScale::X1 => 1.into(),
            other => serde_json::Number::from_f64(other.into()).expect("finite"),
        }
    }
}

impl TryFrom<f64> for PetScale {
    type Error = String;

    fn try_from(value: f64) -> Result<Self, String> {
        [Self::X0_75, Self::X1, Self::X1_25, Self::X1_5]
            .into_iter()
            .find(|scale| f64::from(*scale) == value)
            .ok_or_else(|| format!("unsupported pet scale {value}"))
    }
}

#[cfg(feature = "codegen")]
impl schemars::JsonSchema for PetScale {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "PetScale".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "number", "enum": [0.75, 1, 1.25, 1.5] })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PetPosition {
    pub monitor_id: String,
    pub x: f64,
    pub y: f64,
}

/// `open-chat` is reserved (§10) and not accepted yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum PetClickAction {
    OpenMenu,
    CopyLastResult,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PetSettings {
    pub scale: PetScale,
    pub always_on_top: bool,
    pub hide_in_presentation: bool,
    pub position: Option<PetPosition>,
    pub click_action: PetClickAction,
    pub reduce_motion: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StartupSettings {
    /// Kept in sync with the StartupTask state.
    pub launch_at_login: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelperSettings {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional, type = "Record<string, unknown>"))]
    pub last_options: Option<JsonObject>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PrivacySettings {
    /// `false`: logs contain a hash and the extension instead of file names.
    pub log_file_names: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[cfg_attr(feature = "codegen", ts(type = "1"))]
    pub schema_version: VersionOne,
    pub pet: PetSettings,
    pub startup: StartupSettings,
    #[cfg_attr(feature = "codegen", ts(type = "Record<HelperId, HelperSettings>"))]
    pub helpers: BTreeMap<HelperId, HelperSettings>,
    pub privacy: PrivacySettings,
    /// Reserved (§10).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional, type = "unknown"))]
    pub agent: Option<serde_json::Value>,
}

/// `Partial<Settings>`: only top-level keys may be omitted.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional, type = "1"))]
    pub schema_version: Option<VersionOne>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub pet: Option<PetSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub startup: Option<StartupSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "codegen",
        ts(optional, type = "Record<HelperId, HelperSettings>")
    )]
    pub helpers: Option<BTreeMap<HelperId, HelperSettings>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub privacy: Option<PrivacySettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional, type = "unknown"))]
    pub agent: Option<serde_json::Value>,
}
