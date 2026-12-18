//! Links to project pages on Modrinth and CurseForge, so the app can open
//! them as its own project page instead of in a browser (or, worse, inside
//! its own window).

/// A project page a link points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectLink {
    /// A Modrinth project, by slug or id (both work as a project id).
    Modrinth(String),
    /// A CurseForge project by its numeric id.
    CurseForgeId(u64),
    /// A CurseForge project by slug; `class` is the CurseForge class id of
    /// the URL's section (mods, modpacks, ...) when it is known.
    CurseForgeSlug { slug: String, class: Option<u32> },
}

/// Modrinth's project sections (`modrinth.com/<section>/<slug>`).
const MODRINTH_SECTIONS: &[&str] = &[
    "mod", "mods", "plugin", "plugins", "datapack", "datapacks", "shader", "shaders", "resourcepack",
    "resourcepacks", "modpack", "modpacks", "project", "projects",
];

/// CurseForge's Minecraft sections and their class ids.
const CURSEFORGE_SECTIONS: &[(&str, Option<u32>)] = &[
    ("mc-mods", Some(6)),
    ("modpacks", Some(4471)),
    ("texture-packs", Some(12)),
    ("shaders", Some(6552)),
    ("data-packs", Some(6945)),
    ("customization", Some(4546)),
    ("worlds", Some(17)),
    ("bukkit-plugins", Some(5)),
    ("mc-addons", Some(4559)),
];

/// The project page `url` points at, or `None` for any other link.
pub fn parse(url: &str) -> Option<ProjectLink> {
    parse_inner(url, true)
}

fn parse_inner(url: &str, unwrap: bool) -> Option<ProjectLink> {
    let rest = url.trim().strip_prefix("https://").or_else(|| url.trim().strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    let (path, query) = match path.split_once(['?', '#']) {
        Some((p, q)) => (p, q),
        None => (path, ""),
    };
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    match host.as_str() {
        "modrinth.com" | "www.modrinth.com" => match parts.as_slice() {
            [section, slug, ..] if MODRINTH_SECTIONS.contains(section) && valid(slug) => {
                Some(ProjectLink::Modrinth(slug.to_string()))
            }
            _ => None,
        },
        "curseforge.com" | "www.curseforge.com" | "legacy.curseforge.com" | "beta.curseforge.com" => {
            match parts.as_slice() {
                // Links in CurseForge descriptions go through its redirect page.
                // Only one level: a redirect to a redirect is not followed.
                ["linkout"] if unwrap => linkout(query).and_then(|u| parse_inner(&u, false)),
                ["projects", id, ..] => numeric_or_slug(id, None),
                ["minecraft", section, slug, ..] => {
                    let class = CURSEFORGE_SECTIONS.iter().find(|(s, _)| s == section)?.1;
                    valid(slug).then(|| ProjectLink::CurseForgeSlug { slug: slug.to_string(), class })
                }
                _ => None,
            }
        }
        "minecraft.curseforge.com" => match parts.as_slice() {
            ["projects", id, ..] => numeric_or_slug(id, None),
            _ => None,
        },
        _ => None,
    }
}

/// The real address behind a CurseForge `linkout?remoteUrl=...` link, for
/// opening it in the browser without the detour.
pub fn unwrap_linkout(url: &str) -> Option<String> {
    let rest = url.trim().strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    if !matches!(host.to_ascii_lowercase().as_str(), "curseforge.com" | "www.curseforge.com") {
        return None;
    }
    let query = path.strip_prefix("linkout?")?;
    linkout(query).filter(|u| u.starts_with("https://") || u.starts_with("http://"))
}

fn linkout(query: &str) -> Option<String> {
    let value = query.split('&').find_map(|kv| kv.strip_prefix("remoteUrl="))?;
    // CurseForge encodes the target twice.
    let mut out = decode(value);
    if out.contains('%') {
        out = decode(&out);
    }
    Some(out)
}

fn numeric_or_slug(id: &str, class: Option<u32>) -> Option<ProjectLink> {
    if let Ok(n) = id.parse::<u64>() {
        return Some(ProjectLink::CurseForgeId(n));
    }
    valid(id).then(|| ProjectLink::CurseForgeSlug { slug: id.to_string(), class })
}

/// A slug or id: letters, digits and a few separators, nothing to escape.
fn valid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.bytes().any(|b| b.is_ascii_alphanumeric()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Percent-decoding (`+` stays as is: these are URLs, not form values).
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slug(s: &str, class: Option<u32>) -> Option<ProjectLink> {
        Some(ProjectLink::CurseForgeSlug { slug: s.into(), class })
    }

    #[test]
    fn modrinth_project_pages() {
        let m = |s: &str| Some(ProjectLink::Modrinth(s.into()));
        assert_eq!(parse("https://modrinth.com/mod/sodium"), m("sodium"));
        assert_eq!(parse("https://modrinth.com/mod/sodium/versions?l=fabric"), m("sodium"));
        assert_eq!(parse("https://www.modrinth.com/shader/complementary-reimagined#x"), m("complementary-reimagined"));
        assert_eq!(parse("https://modrinth.com/project/AANobbMI"), m("AANobbMI"));
        assert_eq!(parse("https://modrinth.com/plugin/luckperms/"), m("luckperms"));
    }

    #[test]
    fn other_modrinth_pages_are_not_projects() {
        assert_eq!(parse("https://modrinth.com/user/jellysquid3"), None);
        assert_eq!(parse("https://modrinth.com/mods"), None);
        assert_eq!(parse("https://modrinth.com/"), None);
        assert_eq!(parse("https://docs.modrinth.com/mod/x"), None);
        assert_eq!(parse("https://modrinth.com.evil.example/mod/x"), None);
    }

    #[test]
    fn curseforge_project_pages() {
        assert_eq!(parse("https://www.curseforge.com/minecraft/mc-mods/jei"), slug("jei", Some(6)));
        assert_eq!(parse("https://www.curseforge.com/minecraft/mc-mods/jei/files/all"), slug("jei", Some(6)));
        assert_eq!(parse("https://curseforge.com/minecraft/modpacks/all-the-mods-9"), slug("all-the-mods-9", Some(4471)));
        assert_eq!(parse("https://www.curseforge.com/minecraft/texture-packs/faithful-32x"), slug("faithful-32x", Some(12)));
        assert_eq!(parse("https://www.curseforge.com/projects/238222"), Some(ProjectLink::CurseForgeId(238222)));
        assert_eq!(parse("https://minecraft.curseforge.com/projects/jei"), slug("jei", None));
    }

    #[test]
    fn other_curseforge_pages_are_not_projects() {
        assert_eq!(parse("https://www.curseforge.com/members/mezz/projects"), None);
        assert_eq!(parse("https://www.curseforge.com/minecraft/search?search=x"), None);
        assert_eq!(parse("https://www.curseforge.com/wow/addons/deadly-boss-mods"), None);
    }

    #[test]
    fn curseforge_linkout() {
        let out = "https://www.curseforge.com/linkout?remoteUrl=https%253a%252f%252fmodrinth.com%252fmod%252fsodium";
        assert_eq!(parse(out), Some(ProjectLink::Modrinth("sodium".into())));
        let ext = "https://www.curseforge.com/linkout?remoteUrl=https%253a%252f%252fdiscord.gg%252fabc";
        assert_eq!(parse(ext), None);
        assert_eq!(unwrap_linkout(ext).as_deref(), Some("https://discord.gg/abc"));
        assert_eq!(unwrap_linkout("https://www.curseforge.com/linkout?remoteUrl=javascript%253aalert(1)"), None);
    }

    #[test]
    fn odd_links_are_refused() {
        assert_eq!(parse("https://modrinth.com/mod/.."), None);
        assert_eq!(parse("https://modrinth.com/mod/./versions"), None);
        assert_eq!(parse("https://www.curseforge.com/minecraft/mc-mods/.."), None);
        let twice = "https://www.curseforge.com/linkout?remoteUrl=https%253a%252f%252fwww.curseforge.com%252flinkout%253fremoteUrl%253dx";
        assert_eq!(parse(twice), None);
        let deep = "https://www.curseforge.com/linkout?remoteUrl=".repeat(10_000);
        assert_eq!(parse(&deep), None);
    }

    #[test]
    fn other_sites_are_not_projects() {
        assert_eq!(parse("https://github.com/CaffeineMC/sodium"), None);
        assert_eq!(parse("https://discord.gg/abc"), None);
        assert_eq!(parse("mailto:a@b.c"), None);
    }
}
