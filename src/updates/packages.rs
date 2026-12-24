//! RPM and DEB installs: the newest Mote in the repositories this computer
//! already takes it from. The package files put those repositories in
//! place (packaging/), with the beta one switched off, so reading them
//! answers both what is newer and on which channel: the same indexes dnf
//! and apt read. Installing stays with them, since it needs the
//! administrator.

use std::io::Read;

use super::version::Version;
use crate::i18n::i18n;

/// Where the RPM puts its repositories, and the beta one beside it.
const RPM_REPOS: [&str; 2] = [
    "/etc/yum.repos.d/mote.repo",
    "/etc/yum.repos.d/mote-beta.repo",
];
/// Where the DEB puts its sources, and the beta suite's beside them.
const DEB_SOURCES: [&str; 2] = [
    "/etc/apt/sources.list.d/mote.sources",
    "/etc/apt/sources.list.d/mote-beta.sources",
];

/// Where `dnf config-manager setopt` keeps what it changes, which is how a
/// tester turns the beta repository on: each file holds sections named after
/// the repositories they change.
const RPM_OVERRIDES: &str = "/etc/dnf/repos.override.d";

/// Whether the RPM, which carries the dnf repository, is installed.
pub(super) fn is_rpm() -> bool {
    std::path::Path::new(RPM_REPOS[0]).is_file()
}

/// Whether the DEB, which carries the apt source, is installed.
pub(super) fn is_deb() -> bool {
    std::path::Path::new(DEB_SOURCES[0]).is_file()
}

/// The newest version in the enabled dnf repositories.
pub(super) fn newest_rpm() -> Result<Option<Version>, String> {
    let mut texts: Vec<String> = repo_files(&RPM_REPOS);
    let mut overrides: Vec<_> = std::fs::read_dir(RPM_OVERRIDES)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "repo"))
        .collect();
    // dnf reads them in this order, the last word counting.
    overrides.sort();
    texts.extend(
        overrides
            .iter()
            .filter_map(|path| std::fs::read_to_string(path).ok()),
    );
    let bases = rpm_base_urls(&texts);
    if bases.is_empty() {
        return Err(switched_off());
    }
    newest(bases.iter().map(|base| rpm_versions(base)))
}

/// The newest version in the enabled apt suites.
pub(super) fn newest_deb() -> Result<Option<Version>, String> {
    let suites: Vec<_> = repo_files(&DEB_SOURCES)
        .iter()
        .flat_map(|text| deb_suites(text))
        .collect();
    if suites.is_empty() {
        return Err(switched_off());
    }
    newest(
        suites
            .iter()
            .map(|(uri, suite)| deb_versions(uri, suite, deb_arch())),
    )
}

/// With no repository on, nothing can be said about newer versions.
fn switched_off() -> String {
    i18n("The Mote repository is turned off on this computer.")
}

/// The text of each repository file there is, or in a debug build of the
/// one `MOTE_UPDATES_REPO` names, to try the check on a computer without
/// the package.
fn repo_files(installed: &[&str]) -> Vec<String> {
    let named = super::debug("REPO");
    let paths = match &named {
        Some(path) => vec![path.as_str()],
        None => installed.to_vec(),
    };
    paths
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .collect()
}

/// The newest of what the repositories hold. One of them answering is
/// enough; none answering is an error.
fn newest(
    answers: impl Iterator<Item = Result<Vec<Version>, String>>,
) -> Result<Option<Version>, String> {
    let (mut newest, mut error) = (None, None);
    for answer in answers {
        match answer {
            Ok(found) => newest = newest.max(found.into_iter().max()),
            Err(e) => error = error.or(Some(e)),
        }
    }
    match (newest, error) {
        (None, Some(e)) => Err(e),
        (newest, _) => Ok(newest),
    }
}

/// apt's name for this machine's architecture.
pub(super) fn deb_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    }
}

/// The `baseurl` of every repository that dnf would read, one being on
/// unless it says `enabled=0`. A later text changes the repositories of the
/// earlier ones, as dnf's overrides do.
fn rpm_base_urls(texts: &[String]) -> Vec<String> {
    #[derive(Default)]
    struct Repo {
        id: String,
        base: Option<String>,
        off: bool,
    }
    let mut repos: Vec<Repo> = Vec::new();
    for text in texts {
        let mut at = None;
        for line in text.lines().map(str::trim) {
            if let Some(id) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                at = repos.iter().position(|repo| repo.id == id).or_else(|| {
                    repos.push(Repo {
                        id: id.to_owned(),
                        ..Repo::default()
                    });
                    Some(repos.len() - 1)
                });
            } else if let (Some(at), Some((key, value))) = (at, line.split_once('=')) {
                let value = value.trim();
                match key.trim() {
                    "baseurl" => repos[at].base = Some(value.trim_end_matches('/').to_owned()),
                    "enabled" => {
                        repos[at].off = matches!(
                            value.to_ascii_lowercase().as_str(),
                            "0" | "false" | "no" | "off"
                        );
                    }
                    _ => {}
                }
            }
        }
    }
    repos
        .into_iter()
        .filter(|repo| !repo.off && repo.id.starts_with("mote"))
        .filter_map(|repo| repo.base)
        .collect()
}

/// Every Mote version in one dnf repository for this architecture:
/// repomd.xml names the primary index, which lists the packages.
fn rpm_versions(base: &str) -> Result<Vec<Version>, String> {
    let repomd = fetch_text(&format!("{base}/repodata/repomd.xml"))?;
    let primary = primary_href(&repomd).ok_or_else(|| format!("{base}: no primary index"))?;
    let gz = super::fetch(&format!("{base}/{primary}"), super::INDEX_LIMIT)?;
    let mut xml = String::new();
    flate2::read::GzDecoder::new(gz.as_slice())
        .take(super::INDEX_LIMIT)
        .read_to_string(&mut xml)
        .map_err(|e| format!("{base}: {e}"))?;
    Ok(rpm_primary_versions(&xml, std::env::consts::ARCH))
}

fn primary_href(repomd: &str) -> Option<String> {
    repomd
        .split("<data ")
        .find(|d| d.starts_with("type=\"primary\""))
        .and_then(|d| attr(d, "<location", "href"))
}

fn rpm_primary_versions(xml: &str, arch: &str) -> Vec<Version> {
    xml.split("<package ")
        .skip(1)
        .filter(|p| p.contains("<name>mote</name>"))
        .filter(|p| p.contains(&format!("<arch>{arch}</arch>")))
        .filter_map(|p| attr(p, "<version", "ver"))
        .filter_map(|v| Version::parse(&v))
        .collect()
}

/// The value of `name="…"` in the first `tag` of `text`.
fn attr(text: &str, tag: &str, name: &str) -> Option<String> {
    let start = text.find(tag)?;
    let end = start + text[start..].find('>')?;
    let element = &text[start..end];
    let key = format!(" {name}=\"");
    let from = element.find(&key)? + key.len();
    let len = element[from..].find('"')?;
    Some(element[from..from + len].to_owned())
}

/// Each (URI, suite) of a deb822 sources file that apt would read: a
/// stanza is on unless it says `Enabled: no`.
fn deb_suites(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for stanza in text.split("\n\n") {
        let mut uris = Vec::new();
        let mut suites = Vec::new();
        let mut enabled = true;
        for line in stanza.lines() {
            // A continuation line (the key in Signed-By) or a comment.
            if line.starts_with([' ', '\t', '#']) {
                continue;
            }
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let words = || value.split_whitespace().map(str::to_string);
            match key.trim().to_ascii_lowercase().as_str() {
                "uris" => uris.extend(words()),
                "suites" => suites.extend(words()),
                "enabled" => enabled = !value.trim().eq_ignore_ascii_case("no"),
                _ => {}
            }
        }
        if enabled {
            for uri in &uris {
                for suite in &suites {
                    out.push((uri.trim_end_matches('/').to_owned(), suite.clone()));
                }
            }
        }
    }
    out
}

/// Every Mote version in one apt suite for this architecture.
pub(super) fn deb_versions(uri: &str, suite: &str, arch: &str) -> Result<Vec<Version>, String> {
    let index = fetch_text(&format!("{uri}/dists/{suite}/main/binary-{arch}/Packages"))?;
    Ok(deb_index_versions(&index))
}

fn deb_index_versions(index: &str) -> Vec<Version> {
    index
        .split("\n\n")
        .filter(|p| p.lines().any(|l| l.trim_end() == "Package: mote"))
        .filter_map(|p| p.lines().find_map(|l| l.strip_prefix("Version:")))
        .filter_map(Version::parse_deb)
        .collect()
}

fn fetch_text(url: &str) -> Result<String, String> {
    String::from_utf8(super::fetch(url, super::INDEX_LIMIT)?).map_err(|e| format!("{url}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dnf_reads_only_the_enabled_repositories() {
        let stable = include_str!("../../packaging/fedora/mote.repo").to_owned();
        let beta = include_str!("../../packaging/fedora/mote-beta.repo").to_owned();
        let (at_stable, at_beta) = (
            "https://mote.hyprlab.co/rpm/stable",
            "https://mote.hyprlab.co/rpm/beta",
        );
        let both = [stable.clone(), beta.clone()];
        assert_eq!(rpm_base_urls(&both), [at_stable]);
        let on = beta.replace("enabled=0", "enabled=1");
        assert_eq!(rpm_base_urls(&[stable.clone(), on]), [at_stable, at_beta]);
        // As `dnf config-manager setopt` writes it, over the files.
        let setopt = "# Generated by dnf5 config-manager.\n\n[mote-beta]\nenabled=1\n\n[fedora]\nenabled=1\nbaseurl=https://elsewhere\n";
        assert_eq!(
            rpm_base_urls(&[stable.clone(), beta, setopt.to_owned()]),
            [at_stable, at_beta]
        );
        assert!(rpm_base_urls(&[stable, "[mote]\nenabled=0".to_owned()]).is_empty());
    }

    #[test]
    fn apt_reads_only_the_enabled_suites() {
        let stable = include_str!("../../packaging/debian/mote.sources");
        let beta = include_str!("../../packaging/debian/mote-beta.sources");
        assert_eq!(
            deb_suites(stable),
            [(
                "https://mote.hyprlab.co/deb".to_owned(),
                "stable".to_owned()
            )]
        );
        assert!(deb_suites(beta).is_empty());
        let on = beta.replace("Enabled: no", "Enabled: yes");
        assert_eq!(deb_suites(&on)[0].1, "beta");
    }

    #[test]
    fn indexes_give_the_versions_of_this_package_alone() {
        let index = "Package: mote\nVersion: 2.0.0-1\nArchitecture: amd64\n\n\
                     Package: mote-other\nVersion: 9.0.0-1\n\n\
                     Package: mote\nVersion: 2.1.0~beta.2-1\n";
        let found = deb_index_versions(index);
        assert_eq!(found.into_iter().max().unwrap().display(), "2.1.0-beta.2");

        let xml = r#"<metadata><package type="rpm"><name>mote</name><arch>x86_64</arch>
            <version epoch="0" ver="2.0.0" rel="1.fc44"/></package>
            <package type="rpm"><name>mote</name><arch>aarch64</arch>
            <version epoch="0" ver="3.0.0" rel="1.fc44"/></package></metadata>"#;
        let found = rpm_primary_versions(xml, "x86_64");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].display(), "2.0.0");

        let repomd = r#"<repomd><data type="filelists"><location href="repodata/f.xml.gz"/></data>
            <data type="primary"><location href="repodata/p-primary.xml.gz"/></data></repomd>"#;
        assert_eq!(
            primary_href(repomd).as_deref(),
            Some("repodata/p-primary.xml.gz")
        );
    }
}
