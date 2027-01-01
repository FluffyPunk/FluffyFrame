//! Endpoints and timings (original: `config/game/constants.ts`, `config/runtime/*`).

use std::time::Duration;

// DE public export: an LZMA index of hash-suffixed manifest names, one per game language.
pub const PUBLIC_EXPORT_INDEX_URL: &str =
    "https://content.warframe.com/PublicExport/index_{lang}.txt.lzma";
pub const PUBLIC_EXPORT_MANIFEST_BASE: &str = "https://content.warframe.com/PublicExport/Manifest/";
/// Prefix for `textureLocation` values from ExportManifest.json.
pub const PUBLIC_EXPORT_IMAGE_BASE: &str = "https://content.warframe.com/PublicExport";
/// WFHelper's icon mirror; hosts the wiki mod/arcane card art.
pub const ICON_MIRROR_BASE: &str = "https://assets.wfhelper.com";

/// PC world state. The old `content.warframe.com/dynamic/worldState.php` now 404s.
pub const WORLD_STATE_URL: &str = "https://api.warframe.com/cdn/worldState.php";
pub const ARBITRATION_SCHEDULE_URL: &str = "https://browse.wf/arbys.txt";
/// Steel Path Incursions per UTC day, precomputed years ahead.
pub const SP_INCURSIONS_URL: &str = "https://browse.wf/sp-incursions.txt";
/// Acrithis's and Natahgasa's weekly stock as players report it (the game publishes it nowhere).
pub const ACRITHIS_URL: &str = "https://wiki.warframe.com/w/Acrithis/Current_Offerings?action=raw";
pub const NATAHGASA_URL: &str = "https://wiki.warframe.com/w/Natahgasa?action=raw";
pub const WFCD_ITEMS_BASE: &str = "https://raw.githubusercontent.com/WFCD/warframe-items/master/data/json/";
/// WFCD's API: warframe-worldstate-data's names in the game's languages (`<endpoint>/?language=<code>`).
pub const WFCD_API_BASE: &str = "https://api.warframestat.us/";
/// Community warframe-public-export-plus: DE data the live export omits, and English text.
pub const PEP_BASE: &str = "https://raw.githubusercontent.com/calamity-inc/warframe-public-export-plus/senpai/";
/// The game's job manifests, which the Zariman, Cavia and Hex bounties are drawn from (DE's export lacks them).
pub const JOB_MANIFEST_BASE: &str = "https://raw.githubusercontent.com/calamity-inc/wf.browse.oracle/senpai/data/";
/// Fornax's job manifests, which the oracle doesn't have.
pub const FORNAX_MANIFEST_BASE: &str = "https://raw.githubusercontent.com/calamity-inc/warframe-packages-bin-data/senpai/Lotus/Types/TauFornax/Jobs/";
/// browse.wf serves the game's interface icons by path (`/Lotus/Interface/...png`),
/// which DE's export CDN doesn't for store items.
/// The one icon the game shows for every beast's claws (DE's export has none).
pub const BEAST_CLAWS_ICON: &str = "https://wiki.warframe.com/images/BeastClaws%28xWhite%29.png";
pub const BROWSE_WF_IMAGE_BASE: &str = "https://browse.wf";
pub const DROPS_URL: &str = "https://drops.warframestat.us/data/all.json";
/// DE's own drop tables, for the Fornax bounties the data above leaves out.
pub const DROP_PAGE_URL: &str = "https://www.warframe.com/droptables";
/// Underframe build planner: share links, and the site data its builds refer to by name.
pub const UNDERFRAME_SITE: &str = "https://www.underframe.site";

pub const WFM_V1: &str = "https://api.warframe.market/v1";
pub const WFM_V2: &str = "https://api.warframe.market/v2";
pub const WFM_SITE: &str = "https://warframe.market";
pub const WFM_ASSETS: &str = "https://warframe.market/static/assets/";
pub const WIKI_BASE: &str = "https://wiki.warframe.com/w/";

/// warframe.market allows about 3 requests per second.
pub const WFM_MIN_REQUEST_GAP: Duration = Duration::from_millis(350);
pub const WFM_RATE_LIMIT_COOLDOWN: Duration = Duration::from_secs(30);
pub const WFM_PRICE_TTL: Duration = Duration::from_secs(6 * 3600);
pub const WFM_CATALOG_TTL: Duration = Duration::from_secs(24 * 3600);

pub const WORLD_STATE_REFRESH: Duration = Duration::from_secs(60);
pub const ARBI_SCHEDULE_TTL: Duration = Duration::from_secs(24 * 3600);
pub const SP_INCURSIONS_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
/// Short: the wiki's offerings pages are filled in by hand some time after each weekly reset.
pub const WIKI_OFFERINGS_TTL: Duration = Duration::from_secs(3 * 3600);
pub const WFCD_ITEMS_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
pub const WFCD_API_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
pub const PEP_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
/// Shorter than the other exports': an outdated manifest draws wrong bounties, not just missing names.
pub const JOB_MANIFEST_TTL: Duration = Duration::from_secs(24 * 3600);
pub const DROPS_TTL: Duration = Duration::from_secs(3 * 24 * 3600);
pub const UNDERFRAME_DATA_TTL: Duration = Duration::from_secs(24 * 3600);

/// Automatic inventory refreshes wait this long between helper runs.
pub const DEFAULT_HELPER_POLL: Duration = Duration::from_secs(10 * 60);
/// Failures that never reached DE's API retry sooner.
pub const HELPER_LOCAL_FAILURE_RETRY: Duration = Duration::from_secs(90);

pub const EE_LOG_POLL: Duration = Duration::from_millis(500);
pub const HTTP_TIMEOUT: Duration = Duration::from_secs(60);
