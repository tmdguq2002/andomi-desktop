//! Settings (architecture.md §5.7).

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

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

/// Request of `settings_set`: only the fields to change. Omitted fields keep their value.
///
/// `null` is accepted only for `position`, `suffix` and `lastOptions`, where it clears the value.
/// `schemaVersion` and `agent` cannot be patched; like unknown fields they have no effect.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsPatch {
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub pet: Option<PetSettingsPatch>,
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub startup: Option<StartupSettingsPatch>,
    /// Only the listed helpers change.
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "codegen",
        ts(optional, type = "Record<HelperId, HelperSettingsPatch>")
    )]
    pub helpers: Option<BTreeMap<HelperId, HelperSettingsPatch>>,
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub privacy: Option<PrivacySettingsPatch>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct PetSettingsPatch {
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub scale: Option<PetScale>,
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub always_on_top: Option<bool>,
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub hide_in_presentation: Option<bool>,
    /// Replaced as a whole. `null`: default position.
    #[serde(deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional, type = "PetPosition | null"), schemars(extend("x-nullable" = true)))]
    pub position: Option<Option<PetPosition>>,
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub click_action: Option<PetClickAction>,
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub reduce_motion: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct StartupSettingsPatch {
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub launch_at_login: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct HelperSettingsPatch {
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub enabled: Option<bool>,
    /// `null`: back to the helper's default suffix.
    #[serde(deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional, type = "string | null"), schemars(extend("x-nullable" = true)))]
    pub suffix: Option<Option<String>>,
    /// Replaced as a whole. `null`: removed.
    #[serde(deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional, type = "Record<string, unknown> | null"), schemars(extend("x-nullable" = true)))]
    pub last_options: Option<Option<JsonObject>>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct PrivacySettingsPatch {
    #[serde(deserialize_with = "not_null", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub log_file_names: Option<bool>,
}

/// For omittable fields: a present `null` is an error instead of "omitted".
fn not_null<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// For omittable fields that can be cleared: a present `null` becomes `Some(None)`.
fn nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer).map(Some)
}

impl SettingsPatch {
    /// Returns `current` with the patch merged in.
    ///
    /// Merging only: whether a helper ID is registered and a suffix is usable is checked by the
    /// core.
    pub fn apply_to(&self, current: &Settings) -> Settings {
        let mut next = current.clone();
        if let Some(pet) = &self.pet {
            set(&mut next.pet.scale, &pet.scale);
            set(&mut next.pet.always_on_top, &pet.always_on_top);
            set(
                &mut next.pet.hide_in_presentation,
                &pet.hide_in_presentation,
            );
            set(&mut next.pet.position, &pet.position);
            set(&mut next.pet.click_action, &pet.click_action);
            set(&mut next.pet.reduce_motion, &pet.reduce_motion);
        }
        if let Some(startup) = &self.startup {
            set(&mut next.startup.launch_at_login, &startup.launch_at_login);
        }
        for (id, patch) in self.helpers.iter().flatten() {
            let helper = next.helpers.entry(id.clone()).or_insert(HelperSettings {
                enabled: true,
                suffix: None,
                last_options: None,
            });
            set(&mut helper.enabled, &patch.enabled);
            set(&mut helper.suffix, &patch.suffix);
            set(&mut helper.last_options, &patch.last_options);
        }
        if let Some(privacy) = &self.privacy {
            set(&mut next.privacy.log_file_names, &privacy.log_file_names);
        }
        next
    }
}

fn set<T: Clone>(target: &mut T, patch: &Option<T>) {
    if let Some(value) = patch {
        *target = value.clone();
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    fn current() -> Value {
        json!({
            "schemaVersion": 1,
            "pet": {
                "scale": 1, "alwaysOnTop": true, "hideInPresentation": true,
                "position": { "monitorId": "A", "x": 1.0, "y": 2.0 },
                "clickAction": "open-menu", "reduceMotion": false
            },
            "startup": { "launchAtLogin": false },
            "helpers": {
                "bg-remove": { "enabled": false, "suffix": "_x", "lastOptions": { "a": 1, "b": 2 } },
                "pdf-split": { "enabled": false, "suffix": "_y" }
            },
            "privacy": { "logFileNames": false },
            "agent": { "reserved": true }
        })
    }

    fn apply(settings: &Value, patch: Value) -> Value {
        let settings: Settings = serde_json::from_value(settings.clone()).unwrap();
        let patch: SettingsPatch = serde_json::from_value(patch).unwrap();
        serde_json::to_value(patch.apply_to(&settings)).unwrap()
    }

    /// Applies `patch` and expects only the value at `pointer` to change.
    fn changes_only(patch: Value, pointer: &str, value: Value) {
        let mut expected = current();
        *expected.pointer_mut(pointer).unwrap() = value;
        assert_eq!(apply(&current(), patch), expected);
    }

    #[test]
    fn empty_patches_change_nothing() {
        for patch in [
            json!({}),
            json!({ "pet": {}, "startup": {}, "helpers": { "bg-remove": {} }, "privacy": {} }),
            json!({ "schemaVersion": 2, "agent": null }),
        ] {
            assert_eq!(apply(&current(), patch), current());
        }
    }

    #[test]
    fn every_plain_field_can_be_changed_alone() {
        for (pointer, value) in [
            ("/pet/scale", json!(1.5)),
            ("/pet/alwaysOnTop", json!(false)),
            ("/pet/hideInPresentation", json!(false)),
            ("/pet/clickAction", json!("copy-last-result")),
            ("/pet/reduceMotion", json!(true)),
            ("/startup/launchAtLogin", json!(true)),
            ("/helpers/bg-remove/enabled", json!(true)),
            ("/privacy/logFileNames", json!(true)),
        ] {
            let patch = pointer
                .rsplit('/')
                .filter(|key| !key.is_empty())
                .fold(value.clone(), |inner, key| json!({ key: inner }));
            changes_only(patch, pointer, value);
        }
    }

    #[test]
    fn position_is_replaced_or_cleared() {
        let position = json!({ "monitorId": "B", "x": -5.0, "y": 0.5 });
        changes_only(
            json!({ "pet": { "position": position } }),
            "/pet/position",
            position.clone(),
        );
        changes_only(
            json!({ "pet": { "position": null } }),
            "/pet/position",
            Value::Null,
        );
        let partial = json!({ "pet": { "position": { "x": 3 } } });
        assert!(serde_json::from_value::<SettingsPatch>(partial).is_err());
    }

    #[test]
    fn suffix_and_last_options_can_be_cleared() {
        for key in ["suffix", "lastOptions"] {
            let mut expected = current();
            let helper = expected.pointer_mut("/helpers/bg-remove").unwrap();
            helper.as_object_mut().unwrap().remove(key);
            let patch = json!({ "helpers": { "bg-remove": { key: null } } });
            assert_eq!(apply(&current(), patch), expected);
        }
    }

    #[test]
    fn last_options_are_replaced_not_merged() {
        changes_only(
            json!({ "helpers": { "bg-remove": { "lastOptions": { "c": null } } } }),
            "/helpers/bg-remove/lastOptions",
            json!({ "c": null }),
        );
    }

    #[test]
    fn helpers_without_an_entry_start_enabled() {
        let mut expected = current();
        expected["helpers"]["face-blur"] = json!({ "enabled": true, "suffix": "_z" });
        let patch = json!({ "helpers": { "face-blur": { "suffix": "_z" } } });
        assert_eq!(apply(&current(), patch), expected);
    }

    #[test]
    fn consecutive_patches_of_different_fields_both_remain() {
        let position = json!({ "monitorId": "B", "x": 3.0, "y": 4.0 });
        let moved = json!({ "pet": { "position": position } });
        let scaled = json!({ "pet": { "scale": 1.25 } });
        let mut expected = current();
        expected["pet"]["position"] = position;
        expected["pet"]["scale"] = json!(1.25);
        let one = apply(&apply(&current(), moved.clone()), scaled.clone());
        let other = apply(&apply(&current(), scaled), moved);
        assert_eq!(one, expected);
        assert_eq!(other, expected);
    }

    #[test]
    fn null_is_rejected_elsewhere() {
        for patch in [
            json!({ "pet": null }),
            json!({ "startup": null }),
            json!({ "helpers": null }),
            json!({ "privacy": null }),
            json!({ "pet": { "scale": null } }),
            json!({ "pet": { "alwaysOnTop": null } }),
            json!({ "pet": { "hideInPresentation": null } }),
            json!({ "pet": { "clickAction": null } }),
            json!({ "pet": { "reduceMotion": null } }),
            json!({ "startup": { "launchAtLogin": null } }),
            json!({ "helpers": { "bg-remove": null } }),
            json!({ "helpers": { "bg-remove": { "enabled": null } } }),
            json!({ "privacy": { "logFileNames": null } }),
        ] {
            let result = serde_json::from_value::<SettingsPatch>(patch.clone());
            assert!(result.is_err(), "{patch}");
        }
    }
}
