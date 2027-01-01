//! Embedded oracle skill assets, materialized under the state root at backend open.
//!
//! Generated file list; contents embed through `include_str!` so the binary is standalone.

/// `(skill-relative path, verbatim content)` pairs in stable order.
pub static SKILL_ASSETS: &[(&str, &str)] = &[
    (
        "official-plugins.md",
        include_str!("../assets/skills/official-plugins.md"),
    ),
    (
        "personalized-pages.md",
        include_str!("../assets/skills/personalized-pages.md"),
    ),
    (
        "computer-use/SKILL.md",
        include_str!("../assets/skills/computer-use/SKILL.md"),
    ),
    (
        "computer-use/references/3d.md",
        include_str!("../assets/skills/computer-use/references/3d.md"),
    ),
    (
        "computer-use/references/3d-people.md",
        include_str!("../assets/skills/computer-use/references/3d-people.md"),
    ),
    (
        "computer-use/references/3d-skin.md",
        include_str!("../assets/skills/computer-use/references/3d-skin.md"),
    ),
    (
        "dsh-doc/SKILL.md",
        include_str!("../assets/skills/dsh-doc/SKILL.md"),
    ),
    (
        "dsh-doc/references/artwork.md",
        include_str!("../assets/skills/dsh-doc/references/artwork.md"),
    ),
    (
        "dsh-doc/references/composition-reference.md",
        include_str!("../assets/skills/dsh-doc/references/composition-reference.md"),
    ),
    (
        "dsh-doc/references/compositions.md",
        include_str!("../assets/skills/dsh-doc/references/compositions.md"),
    ),
    (
        "dsh-doc/references/configuration.md",
        include_str!("../assets/skills/dsh-doc/references/configuration.md"),
    ),
    (
        "dsh-doc/references/dsh-version.md",
        include_str!("../assets/skills/dsh-doc/references/dsh-version.md"),
    ),
    (
        "dsh-doc/references/host-plugin.md",
        include_str!("../assets/skills/dsh-doc/references/host-plugin.md"),
    ),
    (
        "dsh-doc/references/locate-docs.md",
        include_str!("../assets/skills/dsh-doc/references/locate-docs.md"),
    ),
    (
        "dsh-doc/references/mcp-bundle.md",
        include_str!("../assets/skills/dsh-doc/references/mcp-bundle.md"),
    ),
    (
        "dsh-doc/references/native-app.md",
        include_str!("../assets/skills/dsh-doc/references/native-app.md"),
    ),
    (
        "dsh-doc/references/packages.md",
        include_str!("../assets/skills/dsh-doc/references/packages.md"),
    ),
    (
        "dsh-doc/references/plugin-details.md",
        include_str!("../assets/skills/dsh-doc/references/plugin-details.md"),
    ),
    (
        "dsh-doc/references/plugin-development.md",
        include_str!("../assets/skills/dsh-doc/references/plugin-development.md"),
    ),
    (
        "dsh-doc/references/practices.md",
        include_str!("../assets/skills/dsh-doc/references/practices.md"),
    ),
    (
        "dsh-doc/references/tool-design.md",
        include_str!("../assets/skills/dsh-doc/references/tool-design.md"),
    ),
    (
        "dsh-doc/references/ui-plugin.md",
        include_str!("../assets/skills/dsh-doc/references/ui-plugin.md"),
    ),
    (
        "dsh-doc/references/upgrading.md",
        include_str!("../assets/skills/dsh-doc/references/upgrading.md"),
    ),
    (
        "dsh-doc/references/user-actions.md",
        include_str!("../assets/skills/dsh-doc/references/user-actions.md"),
    ),
    (
        "dsh-doc/references/verification.md",
        include_str!("../assets/skills/dsh-doc/references/verification.md"),
    ),
    (
        "dsh-doc/templates/decoration/client.js",
        include_str!("../assets/skills/dsh-doc/templates/decoration/client.js"),
    ),
    (
        "dsh-doc/templates/decoration/cordis.patch.yml",
        include_str!("../assets/skills/dsh-doc/templates/decoration/cordis.patch.yml"),
    ),
    (
        "dsh-doc/templates/decoration/icon.svg",
        include_str!("../assets/skills/dsh-doc/templates/decoration/icon.svg"),
    ),
    (
        "dsh-doc/templates/decoration/index.js",
        include_str!("../assets/skills/dsh-doc/templates/decoration/index.js"),
    ),
    (
        "dsh-doc/templates/decoration/package.json",
        include_str!("../assets/skills/dsh-doc/templates/decoration/package.json"),
    ),
    (
        "dsh-doc/templates/decoration/docs/DETAIL.md",
        include_str!("../assets/skills/dsh-doc/templates/decoration/docs/DETAIL.md"),
    ),
    (
        "dsh-doc/templates/decoration/docs/preview.svg",
        include_str!("../assets/skills/dsh-doc/templates/decoration/docs/preview.svg"),
    ),
    (
        "dsh-doc/templates/decoration/locale/de.json",
        include_str!("../assets/skills/dsh-doc/templates/decoration/locale/de.json"),
    ),
    (
        "dsh-doc/templates/decoration/locale/en.json",
        include_str!("../assets/skills/dsh-doc/templates/decoration/locale/en.json"),
    ),
    (
        "dsh-doc/templates/decoration/locale/es.json",
        include_str!("../assets/skills/dsh-doc/templates/decoration/locale/es.json"),
    ),
    (
        "dsh-doc/templates/decoration/locale/fr.json",
        include_str!("../assets/skills/dsh-doc/templates/decoration/locale/fr.json"),
    ),
    (
        "dsh-doc/templates/decoration/locale/ja.json",
        include_str!("../assets/skills/dsh-doc/templates/decoration/locale/ja.json"),
    ),
    (
        "dsh-doc/templates/decoration/locale/pt.json",
        include_str!("../assets/skills/dsh-doc/templates/decoration/locale/pt.json"),
    ),
    (
        "dsh-doc/templates/decoration/locale/ru.json",
        include_str!("../assets/skills/dsh-doc/templates/decoration/locale/ru.json"),
    ),
    (
        "dsh-doc/templates/mcp/cordis.patch.yml",
        include_str!("../assets/skills/dsh-doc/templates/mcp/cordis.patch.yml"),
    ),
    (
        "dsh-doc/templates/mcp/icon.svg",
        include_str!("../assets/skills/dsh-doc/templates/mcp/icon.svg"),
    ),
    (
        "dsh-doc/templates/mcp/package.json",
        include_str!("../assets/skills/dsh-doc/templates/mcp/package.json"),
    ),
    (
        "dsh-doc/templates/mcp/docs/DETAIL.md",
        include_str!("../assets/skills/dsh-doc/templates/mcp/docs/DETAIL.md"),
    ),
    (
        "dsh-doc/templates/mcp/docs/preview.svg",
        include_str!("../assets/skills/dsh-doc/templates/mcp/docs/preview.svg"),
    ),
    (
        "dsh-doc/templates/mcp/locale/de.json",
        include_str!("../assets/skills/dsh-doc/templates/mcp/locale/de.json"),
    ),
    (
        "dsh-doc/templates/mcp/locale/en.json",
        include_str!("../assets/skills/dsh-doc/templates/mcp/locale/en.json"),
    ),
    (
        "dsh-doc/templates/mcp/locale/es.json",
        include_str!("../assets/skills/dsh-doc/templates/mcp/locale/es.json"),
    ),
    (
        "dsh-doc/templates/mcp/locale/fr.json",
        include_str!("../assets/skills/dsh-doc/templates/mcp/locale/fr.json"),
    ),
    (
        "dsh-doc/templates/mcp/locale/ja.json",
        include_str!("../assets/skills/dsh-doc/templates/mcp/locale/ja.json"),
    ),
    (
        "dsh-doc/templates/mcp/locale/pt.json",
        include_str!("../assets/skills/dsh-doc/templates/mcp/locale/pt.json"),
    ),
    (
        "dsh-doc/templates/mcp/locale/ru.json",
        include_str!("../assets/skills/dsh-doc/templates/mcp/locale/ru.json"),
    ),
    (
        "office/SKILL.md",
        include_str!("../assets/skills/office/SKILL.md"),
    ),
];

/// Materialized embedded skill assets: the filesystem-scanned bundled root
/// mirroring the oracle's `agent-preset/skills` tree, and the separate office
/// asset root the composition's `dsh-office` provider reads, mirroring the
/// oracle's `skill-office/assets` tree.
pub struct MaterializedSkills {
    /// Filesystem-scanned bundled skill root (`dsh-doc`).
    pub bundled: std::path::PathBuf,
    /// Office-provider asset root (`office`), outside the scanned root.
    pub office: std::path::PathBuf,
    /// `dsh-badge` resource directory: the skill body and the packaged PNG the
    /// skill tells the model to upload, outside the scanned root because the
    /// oracle publishes the skill through its own `dsh-badge` provider.
    pub badge: std::path::PathBuf,
}

/// Files of the `dsh-badge` resource directory, as the oracle ships them in
/// `packages/experimental/skill-badge/assets/`.
pub(crate) const BADGE_ASSETS: &[(&str, &[u8])] = &[
    (
        "dsh-badge.md",
        dsh_experimental_skill_badge::units::u076a::SKILL_BODY.as_bytes(),
    ),
    (
        "dsh-badge.png",
        dsh_experimental_skill_badge::units::u076a::BADGE_PNG,
    ),
];

/// Write `content` to `path` unless the file already holds those bytes.
fn write_if_changed(path: &std::path::Path, content: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("skill asset directory {}: {error}", parent.display()))?;
    }
    let unchanged = std::fs::read(path)
        .map(|existing| existing == content)
        .unwrap_or(false);
    if unchanged {
        return Ok(());
    }
    std::fs::write(path, content).map_err(|error| format!("skill asset {}: {error}", path.display()))
}

/// Write every embedded asset under `root`, creating parent directories and
/// rewriting only files whose bytes differ so live watchers are not
/// invalidated by an unchanged backend reopen. Office assets land in their own
/// root because the oracle publishes `office` through the composition's
/// `dsh-office` provider rather than the bundled filesystem scan.
pub fn materialize_skill_assets(root: &std::path::Path) -> Result<MaterializedSkills, String> {
    let bundled = root.join("bundled-skills");
    let office = root.join("office-skill-assets");
    // Releases that materialized `office` inside the scanned root leave a
    // stale tree that would now duplicate the office provider's candidate.
    let stale_office = bundled.join("office");
    if stale_office.is_dir() {
        std::fs::remove_dir_all(&stale_office).map_err(|error| {
            format!(
                "stale office skill tree {}: {error}",
                stale_office.display()
            )
        })?;
    }
    // References that were renamed would still be found under the old name.
    for renamed in ["blender.md", "blender-people.md", "blender-skin.md"] {
        let stale = bundled.join("computer-use/references").join(renamed);
        match std::fs::remove_file(&stale) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("stale skill reference {}: {error}", stale.display()));
            }
            _ => {}
        }
    }
    for (relative, content) in SKILL_ASSETS {
        let base = if relative.starts_with("office/") {
            &office
        } else {
            &bundled
        };
        write_if_changed(&base.join(relative), content.as_bytes())?;
    }
    let badge = root.join("badge-skill-assets");
    for (relative, content) in BADGE_ASSETS {
        write_if_changed(&badge.join(relative), content)?;
    }
    Ok(MaterializedSkills {
        bundled,
        office,
        badge,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(path: &str) -> &'static str {
        SKILL_ASSETS.iter().find(|(name, _)| *name == path).expect("skill asset").1
    }

    /// The slots the plugin runtime hosts, plus the settings pages it mirrors.
    fn hosted_slots() -> std::collections::BTreeSet<&'static str> {
        let table = include_str!("../../../../apps/web/src/gpui-bridge-surfaces.ts")
            .split_once("export const MAPPED_SLOTS = {")
            .and_then(|(_, rest)| rest.split_once("} as const"))
            .expect("hosted slot table")
            .0;
        table
            .lines()
            .filter_map(|line| line.trim().strip_prefix('\'')?.split_once('\''))
            .map(|(slot, _)| slot)
            .chain(["settings.section"])
            .collect()
    }

    #[test]
    fn the_skill_lists_the_slots_dsh_shows() {
        let listed: std::collections::BTreeSet<&str> = asset("dsh-doc/references/native-app.md")
            .split_once("<!-- hosted-slots -->")
            .and_then(|(_, rest)| rest.split_once("<!-- /hosted-slots -->"))
            .expect("slot list")
            .0
            .lines()
            .filter_map(|line| line.strip_prefix("- `")?.strip_suffix('`'))
            .collect();
        assert_eq!(hosted_slots(), listed);
    }

    #[test]
    fn the_plugin_template_uses_a_slot_dsh_shows() {
        let client = asset("dsh-doc/templates/decoration/client.js");
        let slot = client
            .split_once("name: '")
            .and_then(|(_, rest)| rest.split_once('\''))
            .expect("template slot")
            .0;
        assert!(hosted_slots().contains(slot), "{slot} is not shown");
        assert!(client.contains(&format!("slots.inject('{slot}'")));
    }

    /// The skill list cuts a longer description off (`tool-skill`).
    #[test]
    fn the_skill_list_shows_the_whole_description() {
        let description = asset("dsh-doc/SKILL.md")
            .lines()
            .find_map(|line| line.strip_prefix("description: "))
            .expect("description");
        let length = description.encode_utf16().count();
        assert!(length <= 500, "{length}");
    }

    #[test]
    fn every_reference_the_skill_names_is_delivered() {
        for name in asset("dsh-doc/SKILL.md").split('`').filter(|text| text.starts_with("references/")) {
            asset(&format!("dsh-doc/{name}"));
        }
    }
}
