use crate::{UpdateError, Version};

/// `base` is the repository page, `https://github.com/novasvilla/kavverna` in production.
/// GitHub answers `/releases/latest` with a redirect to the newest release's tag, which tells
/// the version without the API or an account.
pub fn latest(base: &str) -> Result<Version, UpdateError> {
    let location = https_download::head_redirect(&format!("{base}/releases/latest"))?;
    release_at(base, &location)
}

/// Anything but `<base>/releases/tag/vX.Y.Z` to the byte is refused, so another host, another
/// repository, a prerelease or a page with no release yet offers nothing.
fn release_at(base: &str, location: &str) -> Result<Version, UpdateError> {
    let unexpected = || UpdateError::UnexpectedRelease(location.to_owned());
    let tag = location.strip_prefix(&format!("{base}/releases/tag/")).ok_or_else(unexpected)?;
    let version = Version::parse(tag).ok_or_else(unexpected)?;
    if location != format!("{base}/releases/tag/v{version}") {
        return Err(unexpected());
    }
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://github.com/novasvilla/kavverna";

    #[test]
    fn a_redirect_to_a_release_tag_names_the_version() {
        let version = release_at(BASE, &format!("{BASE}/releases/tag/v0.7.1")).unwrap();
        assert_eq!(version, Version::parse("0.7.1").unwrap());
    }

    #[test]
    fn a_redirect_anywhere_else_offers_nothing() {
        for location in [
            "https://evil.example/novasvilla/kavverna/releases/tag/v0.7.1",
            "https://github.com/novasvilla/kavverna-evil/releases/tag/v0.7.1",
            "https://github.com/someone/kavverna/releases/tag/v0.7.1",
            "http://github.com/novasvilla/kavverna/releases/tag/v0.7.1",
            "https://github.com/novasvilla/kavverna/releases",
            "https://github.com/novasvilla/kavverna/releases/tag/",
            "https://github.com/novasvilla/kavverna/releases/tag/v0.7.1-rc1",
            "https://github.com/novasvilla/kavverna/releases/tag/v0.7",
            "https://github.com/novasvilla/kavverna/releases/tag/0.7.1",
            "https://github.com/novasvilla/kavverna/releases/tag/v00.7.1",
            "https://github.com/novasvilla/kavverna/releases/tag/v0.7.1/",
            "https://github.com/novasvilla/kavverna/releases/tag/v0.7.1?x=1",
            "https://github.com/novasvilla/kavverna/releases/tag/nightly",
            "/novasvilla/kavverna/releases/tag/v0.7.1",
        ] {
            assert!(
                matches!(release_at(BASE, location), Err(UpdateError::UnexpectedRelease(_))),
                "{location}"
            );
        }
    }

    #[test]
    #[ignore = "asks the real GitHub for the latest release"]
    fn the_real_latest_release_is_a_version() {
        latest(BASE).unwrap();
    }
}
