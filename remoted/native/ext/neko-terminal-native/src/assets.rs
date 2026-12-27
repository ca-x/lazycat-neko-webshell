//! The same offline fonts, generated palettes and licenses as WebShell/desktop.
use nsh_core::element::{AssetFile, AssetKind, Registry};

pub const FAMILY: &str = "Hack Nerd Font Mono, Symbols Nerd Font Mono, Maple Mono NF CN, monospace";
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub const MAPLE: &str = "Maple Mono NF CN, Symbols Nerd Font Mono, Hack Nerd Font Mono, monospace";

macro_rules! asset {
    ($kind:ident, $dir:literal, $name:literal) => {
        AssetFile {
            uri: concat!("asset:/@neko-terminal-native/fonts/", $name),
            source: if cfg!(debug_assertions) || nsh_core::element::DECLARATIONS {
                Some(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../../src/frontend/public/fonts/",
                    $dir,
                    "/",
                    $name
                ))
            } else {
                None
            },
            kind: AssetKind::$kind,
        }
    };
}

pub fn register(registry: &mut Registry) {
    const FILES: &[AssetFile] = &[
        AssetFile {
            uri: "asset:/@neko-terminal-native/themes/catalog.json",
            source: if cfg!(debug_assertions) || nsh_core::element::DECLARATIONS {
                Some(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../themes/catalog.json"
                ))
            } else {
                None
            },
            kind: AssetKind::File,
        },
        asset!(Font, "preinstalled", "HackNerdFontMono-Regular.ttf"),
        asset!(Font, "preinstalled", "SymbolsNerdFontMono-Regular.ttf"),
        asset!(Font, "preinstalled", "MapleMono-NF-CN-Regular.ttf"),
        asset!(File, "licenses", "Hack-LICENSE.txt"),
        asset!(File, "licenses", "NerdFontsSymbolsOnly-LICENSE.txt"),
        asset!(File, "preinstalled", "MapleMono-NF-CN-LICENSE.txt"),
    ];
    registry.assets(FILES);
}
