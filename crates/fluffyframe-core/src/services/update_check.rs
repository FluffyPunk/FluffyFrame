//! New-release check against the GitHub releases of [`app_meta::REPO_URL`].
//! FluffyFrame-only: the original had electron-updater instead.

use serde::Deserialize;

use crate::config::app_meta;
use crate::services::http;

/// The page the update button opens: GitHub redirects it to the newest release.
pub fn latest_release_url() -> String {
    format!("{}/releases/latest", app_meta::REPO_URL)
}

/// The latest release's tag (`v0.5.2-beta`) when it is newer than this build, else `None`.
pub fn newer_release() -> crate::Result<Option<String>> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
    }
    // REPO_URL is https://github.com/<owner>/<repo>; the API takes the same path.
    let repo = app_meta::REPO_URL.trim_start_matches("https://github.com/");
    let text = http::get_text(&format!("https://api.github.com/repos/{repo}/releases/latest"))?;
    let release: Release = serde_json::from_str(&text)?;
    Ok(is_newer(&release.tag_name, app_meta::APP_VERSION).then_some(release.tag_name))
}

/// Compares the numeric `major.minor.patch` only: tags carry a channel suffix
/// (`v0.5.1-beta`) that the crate version (`0.5.1`) doesn't, and the same
/// numbers mean the same build.
fn is_newer(tag: &str, current: &str) -> bool {
    fn parse(v: &str) -> Option<Vec<u64>> {
        let v = v.trim_start_matches(['v', 'V']);
        v.split(['-', '+']).next()?.split('.').map(|p| p.parse().ok()).collect()
    }
    match (parse(tag), parse(current)) {
        (Some(t), Some(c)) => t > c,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_numbers_not_suffixes() {
        assert!(is_newer("v0.5.2-beta", "0.5.1"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("v1.0.0", "0.99.0"));
        assert!(!is_newer("v0.5.1-beta", "0.5.1"));
        assert!(!is_newer("v0.5.0-beta", "0.5.1"));
        assert!(!is_newer("nightly", "0.5.1"));
    }
}
