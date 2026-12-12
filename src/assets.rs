//! Embedded images (original: `src/lib/assetUrls.ts`). All from the WFHelper repo (MIT).

use egui::{ImageSource, include_image};

use crate::views::ViewName;

/// The app's mark, white and bold enough for the title bar: drawn tinted
/// with the theme's text colour.
pub const LOGO: ImageSource<'static> = include_image!("../assets/brand/glyph-bold.svg");
/// The app icon (window, taskbar, desktop entry): the mark on its tile.
pub const APP_ICON: &[u8] = include_bytes!("../assets/brand/icon-256.png");
pub const PLATINUM: ImageSource<'static> = include_image!("../assets/icons/Platinum.png");
pub const CREDITS: ImageSource<'static> = include_image!("../assets/icons/Credits.png");
pub const VOID: ImageSource<'static> = include_image!("../assets/icons/void.png");
pub const DUCATS: ImageSource<'static> = include_image!("../assets/icons/OrokinDucats.png");
pub const DUCATS_SMALL: ImageSource<'static> = include_image!("../assets/icons/ducats.png");
pub const AYA: ImageSource<'static> = include_image!("../assets/icons/aya.webp");
pub const VITUS: ImageSource<'static> = include_image!("../assets/icons/vitus.png");
pub const RIVEN: ImageSource<'static> = include_image!("../assets/icons/riven.png");
pub const TRADE: ImageSource<'static> = include_image!("../assets/icons/nav/feedback.png");
pub const MASTERY: ImageSource<'static> = include_image!("../assets/icons/Mastery.png");
pub const ENDO: ImageSource<'static> = include_image!("../assets/icons/endo.png");
/// Blank riven card the Rivens view draws stats onto (316×400).
pub const RIVEN_TEMPLATE: ImageSource<'static> = include_image!("../assets/riven/RivenTemplate.png");

/// Open-world syndicate logos (256px, from each syndicate's wiki page; the ones
/// in-game lists use). DE's export only has their rank sigils.
pub fn syndicate_logo(tag: &str) -> Option<ImageSource<'static>> {
    Some(match tag {
        "CetusSyndicate" => include_image!("../assets/syndicates/ostron.png"),
        "QuillsSyndicate" => include_image!("../assets/syndicates/quills.png"),
        "KahlSyndicate" => include_image!("../assets/syndicates/kahl.png"),
        "SolarisSyndicate" => include_image!("../assets/syndicates/solaris.png"),
        "VoxSyndicate" => include_image!("../assets/syndicates/vox.png"),
        "VentKidsSyndicate" => include_image!("../assets/syndicates/ventkids.png"),
        "NightcapJournalSyndicate" => include_image!("../assets/syndicates/nightcap.png"),
        "EntratiSyndicate" => include_image!("../assets/syndicates/entrati.png"),
        "NecraloidSyndicate" => include_image!("../assets/syndicates/necraloid.png"),
        "EntratiLabSyndicate" => include_image!("../assets/syndicates/cavia.png"),
        "ZarimanSyndicate" => include_image!("../assets/syndicates/holdfasts.png"),
        "HexSyndicate" => include_image!("../assets/syndicates/hex.png"),
        "TauFornaxSyndicate" => include_image!("../assets/syndicates/fornax.png"),
        "HighMoonSyndicate" => include_image!("../assets/syndicates/glaive.png"),
        _ => return None,
    })
}

/// Damage-type icon for a riven stat tag (original: `ELEMENT_ICON_URLS`).
pub fn element_icon(tag: &str) -> Option<ImageSource<'static>> {
    Some(match tag {
        "WeaponFireDamageMod" => include_image!("../assets/elements/Heat.png"),
        "WeaponFreezeDamageMod" => include_image!("../assets/elements/Cold.png"),
        "WeaponElectricityDamageMod" => include_image!("../assets/elements/Electricity.png"),
        "WeaponToxinDamageMod" => include_image!("../assets/elements/Toxin.png"),
        "WeaponImpactDamageMod" => include_image!("../assets/elements/Impact.png"),
        "WeaponArmorPiercingDamageMod" => include_image!("../assets/elements/Puncture.png"),
        "WeaponSlashDamageMod" => include_image!("../assets/elements/Slash.png"),
        // Combined elements (wiki.warframe.com damage icons, CC BY-SA).
        "WeaponBlastDamageMod" => include_image!("../assets/elements/Blast.png"),
        "WeaponCorrosiveDamageMod" => include_image!("../assets/elements/Corrosive.png"),
        "WeaponGasDamageMod" => include_image!("../assets/elements/Gas.png"),
        "WeaponMagneticDamageMod" => include_image!("../assets/elements/Magnetic.png"),
        "WeaponRadiationDamageMod" => include_image!("../assets/elements/Radiation.png"),
        "WeaponViralDamageMod" => include_image!("../assets/elements/Viral.png"),
        _ => return None,
    })
}

/// A view's icon. These are only drawn small (24 points in the sidebar), so
/// they ship pre-shrunk to 48 px: the GPU scaling a 512 px image down to
/// 24 px without mipmaps (egui-wgpu has none) skips texels and looks jagged.
pub fn view_icon(view: ViewName) -> ImageSource<'static> {
    match view {
        ViewName::Dashboard | ViewName::Setup => include_image!("../assets/icons/Dashboard.svg"),
        ViewName::Inventory => include_image!("../assets/icons/nav/inventory.png"),
        ViewName::Loadouts => include_image!("../assets/icons/IconWarframe_256.png"),
        ViewName::Foundry => include_image!("../assets/icons/nav/foundry.png"),
        ViewName::Mastery => include_image!("../assets/icons/nav/mastery.png"),
        ViewName::Stats => include_image!("../assets/icons/nav/stats.png"),
        ViewName::World => include_image!("../assets/icons/nav/world.png"),
        ViewName::Runs => include_image!("../assets/icons/nav/runs.png"),
        ViewName::Syndicates => include_image!("../assets/icons/Syndicates.svg"),
        ViewName::Market => include_image!("../assets/icons/nav/market.png"),
        ViewName::Relics => include_image!("../assets/icons/nav/relics.png"),
        ViewName::Wiki => include_image!("../assets/icons/Wiki.svg"),
        ViewName::Rivens => include_image!("../assets/icons/nav/rivens.png"),
        ViewName::Settings => include_image!("../assets/icons/nav/settings.png"),
    }
}

/// Planet art for open-world cycles.
pub fn cycle_icon(name: &str) -> ImageSource<'static> {
    match name {
        "Cetus" => include_image!("../assets/world/cetus.webp"),
        "Orb Vallis" => include_image!("../assets/world/vallis.webp"),
        "Cambion Drift" => include_image!("../assets/world/cambion.webp"),
        "Zariman" | "Duviri" => include_image!("../assets/world/zariman.webp"),
        _ => include_image!("../assets/world/earth.webp"),
    }
}

pub fn relic_icon(era: &str) -> ImageSource<'static> {
    match era {
        "Meso" => include_image!("../assets/world/relic-meso.png"),
        "Neo" => include_image!("../assets/world/relic-neo.png"),
        "Axi" => include_image!("../assets/world/relic-axi.png"),
        "Requiem" | "Omnia" => include_image!("../assets/world/relic-requiem.png"),
        _ => include_image!("../assets/world/relic-lith.png"),
    }
}

pub fn polarity_icon(pol: &str) -> Option<ImageSource<'static>> {
    Some(match pol {
        "AP_ATTACK" => include_image!("../assets/polarities/madurai.png"),
        "AP_DEFENSE" => include_image!("../assets/polarities/vazarin.png"),
        "AP_TACTIC" => include_image!("../assets/polarities/naramon.png"),
        "AP_POWER" => include_image!("../assets/polarities/zenurik.png"),
        "AP_WARD" => include_image!("../assets/polarities/unairu.png"),
        "AP_PRECEPT" => include_image!("../assets/polarities/penjaga.png"),
        "AP_UMBRA" => include_image!("../assets/polarities/umbra.png"),
        "AP_ANY" => include_image!("../assets/polarities/aura.png"),
        _ => return None,
    })
}
