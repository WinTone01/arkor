//! Serves the Lucide icon catalog bundled with gpui-kit under `arkor/<name>.svg`, and
//! gpui-kit's own assets for everything else.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

pub struct ArkorAssets;

/// Arkor's mark (the arch and its core), one colour so it can be tinted.
pub const MARK: &str = "arkor-logo/mark.svg";

impl AssetSource for ArkorAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == MARK {
            return Ok(Some(Cow::Borrowed(include_bytes!(
                "../../assets/logo/arkor-mark.svg"
            ))));
        }
        // The stores' marks (Simple Icons, CC0), to tell the stores apart.
        let store: Option<&'static [u8]> = match path {
            "arkor/store-epic.svg" => Some(include_bytes!("../../assets/stores/epicgames.svg")),
            "arkor/store-gog.svg" => Some(include_bytes!("../../assets/stores/gogdotcom.svg")),
            "arkor/store-amazon.svg" => Some(include_bytes!("../../assets/stores/amazongames.svg")),
            "arkor/store-steam.svg" => Some(include_bytes!("../../assets/stores/steam.svg")),
            _ => None,
        };
        if let Some(bytes) = store {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        // The pads' and the keyboard's signs in console mode's hints (from the design).
        let pad: Option<&'static [u8]> = match path {
            "arkor/pad-bumper.svg" => Some(include_bytes!("../../assets/pad/bumper.svg")),
            "arkor/pad-dpad-rest.svg" => Some(include_bytes!("../../assets/pad/dpad-rest.svg")),
            "arkor/pad-dpad-top.svg" => Some(include_bytes!("../../assets/pad/dpad-top.svg")),
            "arkor/pad-kb-backspace.svg" => {
                Some(include_bytes!("../../assets/pad/kb-backspace.svg"))
            }
            "arkor/pad-kb-enter.svg" => Some(include_bytes!("../../assets/pad/kb-enter.svg")),
            "arkor/pad-kb-left.svg" => Some(include_bytes!("../../assets/pad/kb-left.svg")),
            "arkor/pad-kb-right.svg" => Some(include_bytes!("../../assets/pad/kb-right.svg")),
            "arkor/pad-ps-a.svg" => Some(include_bytes!("../../assets/pad/ps-a.svg")),
            "arkor/pad-ps-b.svg" => Some(include_bytes!("../../assets/pad/ps-b.svg")),
            "arkor/pad-ps-menu.svg" => Some(include_bytes!("../../assets/pad/ps-menu.svg")),
            "arkor/pad-ps-x.svg" => Some(include_bytes!("../../assets/pad/ps-x.svg")),
            "arkor/pad-ps-y.svg" => Some(include_bytes!("../../assets/pad/ps-y.svg")),
            "arkor/pad-xbox-menu.svg" => Some(include_bytes!("../../assets/pad/xbox-menu.svg")),
            _ => None,
        };
        if let Some(bytes) = pad {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        if let Some(name) = path.strip_prefix("arkor/") {
            return gpui::assets::AllAssets.load(&format!("icons/{name}"));
        }
        gpui::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui::assets::Assets.list(path)
    }
}
