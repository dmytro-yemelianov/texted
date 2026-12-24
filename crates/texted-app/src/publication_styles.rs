//! Reusable presentation recipes. Files contain no document text or source paths.
use crate::{
    appearance::FontFamily,
    publication::{FrameStyle, InitialArt, InitialPalette, InitialPattern, Settings},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_FILE: usize = 64 * 1024;
const MAX_STYLES: usize = 128;
static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub builtin: bool,
    pub settings: Settings,
}
#[derive(Debug, Serialize)]
pub struct Catalog {
    pub styles: Vec<Style>,
    pub warnings: Vec<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: String,
    version: u16,
    name: String,
    settings: Settings,
}
pub fn builtins() -> Vec<Style> {
    let mut styles: Vec<_> = [
        (
            "verse",
            "Вірш",
            30,
            12,
            0,
            false,
            false,
            InitialPattern::Geometric,
            FrameStyle::Geometric,
        ),
        (
            "essay",
            "Есе",
            22,
            12,
            3,
            false,
            true,
            InitialPattern::Botanical,
            FrameStyle::Botanical,
        ),
        (
            "journal",
            "Щоденник",
            24,
            11,
            2,
            true,
            false,
            InitialPattern::Embroidered,
            FrameStyle::Embroidered,
        ),
    ]
    .into_iter()
    .map(
        |(
            id,
            name,
            margin_mm,
            font_points,
            initial_lines,
            initial_every_paragraph,
            opening_divider,
            pattern,
            frame_style,
        )| Style {
            id: id.into(),
            name: name.into(),
            builtin: true,
            settings: Settings {
                margin_mm,
                font_points,
                initial_lines,
                initial_every_paragraph,
                opening_divider,
                frame_style,
                font: Some(FontFamily::Spleen),
                border: true,
                initial_art: InitialArt {
                    pattern,
                    palette: InitialPalette::Forest,
                    seed: 17,
                    ..Default::default()
                },
                ..Default::default()
            },
        },
    )
    .collect();
    // Each manuscript recipe chooses one motif family for initials, frame and
    // section ornaments. Its copied settings remain independent in the document.
    for (id, name, pattern, palette, opening, seed, margin_mm, initial_lines) in [
        (
            "chronicle",
            "Літопис",
            InitialPattern::Geometric,
            InitialPalette::Wine,
            crate::publication::Opening::Rubric,
            41,
            26,
            3,
        ),
        (
            "manuscript",
            "Рукопис",
            InitialPattern::Interlaced,
            InitialPalette::Forest,
            crate::publication::Opening::Illuminated,
            73,
            28,
            4,
        ),
    ] {
        styles.push(Style {
            id: id.into(),
            name: name.into(),
            builtin: true,
            settings: Settings {
                render_mode: crate::publication::RenderMode::Vector,
                opening,
                closing_ornament: true,
                margin_mm,
                font_points: 12,
                initial_lines,
                initial_every_paragraph: false,
                initial_art: InitialArt {
                    pattern,
                    palette,
                    seed,
                    ..Default::default()
                },
                frame_style: FrameStyle::MatchInitial,
                font: Some(FontFamily::Spleen),
                opening_divider: false,
                typography: texted_layout::page::Typography {
                    indent_em: 1,
                    ..Default::default()
                },
                ..Default::default()
            },
        });
    }
    styles
}
pub fn default_directory() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("SUVIY_STYLES_DIR") {
        return Ok(path.into());
    }
    crate::preferences::default_path()
        .and_then(|p| p.parent().map(|p| p.join("publication-styles")))
        .ok_or_else(|| "No composition directory is configured".into())
}
pub(crate) fn identity(name: &str) -> Result<(String, String), String> {
    let identity = custom_identity(name)?;
    let key = identity.0.to_lowercase();
    if builtins()
        .iter()
        .any(|s| s.name.to_lowercase() == key || s.id == key)
    {
        return Err("Built-in composition names are reserved; choose your own name".into());
    }
    Ok(identity)
}
pub(crate) fn custom_identity(name: &str) -> Result<(String, String), String> {
    let name = name.trim();
    let key = name.to_lowercase();
    if name.is_empty()
        || name.chars().count() > 48
        || key.len() > 120
        || name.chars().any(char::is_control)
    {
        return Err("Use a nonempty composition name of at most 48 characters / 120 UTF-8 bytes, without control characters".into());
    }
    let encoded: String = key.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
    Ok((name.into(), format!("custom-{encoded}")))
}
fn paths(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    let mut paths = vec![];
    for (i, entry) in entries.enumerate() {
        if i >= 512 {
            return Err("Composition directory contains too many entries".into());
        }
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "json")
            && path
                .file_stem()
                .is_some_and(|s| s.to_string_lossy().starts_with("custom-"))
        {
            paths.push(path);
            if paths.len() > MAX_STYLES {
                return Err("Composition library exceeds 128 saved styles".into());
            }
        }
    }
    paths.sort();
    Ok(paths)
}
fn read(path: &Path) -> Result<Style, String> {
    let mut bytes = vec![];
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take((MAX_FILE + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_FILE {
        return Err("Composition file exceeds 64 KiB".into());
    }
    let file: File = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if file.format != "suviy-composition" || file.version != 1 {
        return Err("Unsupported composition format or version".into());
    }
    let (name, id) = custom_identity(&file.name)?;
    if path.file_stem().and_then(|s| s.to_str()) != Some(&id) {
        return Err("Composition name does not match its identifier".into());
    }
    Ok(Style {
        id,
        name,
        builtin: false,
        settings: file.settings.validated()?,
    })
}
/// Read built-ins plus saved styles. An invalid file is reported without hiding valid styles.
pub fn list(directory: &Path) -> Result<Catalog, String> {
    let mut styles = builtins();
    let mut warnings = vec![];
    let mut custom = vec![];
    for path in paths(directory)? {
        match read(&path) {
            Ok(style) => custom.push(style),
            Err(e) => warnings.push(format!(
                "{}: {e}",
                path.file_name().unwrap_or_default().to_string_lossy()
            )),
        }
    }
    custom.sort_by_key(|s| s.name.to_lowercase());
    styles.extend(custom);
    Ok(Catalog { styles, warnings })
}
/// Resolve a recipe for projects, preview or PDF without altering any text.
pub fn resolve(directory: &Path, id: &str) -> Result<Settings, String> {
    if let Some(style) = builtins().into_iter().find(|s| s.id == id) {
        return Ok(style.settings);
    }
    let key = id
        .strip_prefix("custom-")
        .ok_or("Unknown composition identifier")?;
    if key.is_empty()
        || key.len() > 240
        || !key.len().is_multiple_of(2)
        || !key
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("Invalid composition identifier".into());
    }
    read(&directory.join(format!("{id}.json"))).map(|s| s.settings)
}
/// Atomically save one named recipe. Unrelated concurrent saves use separate files.
/// Replacing an existing name requires `replace`; built-ins cannot be overwritten.
pub fn save(
    directory: &Path,
    name: &str,
    settings: Settings,
    replace: bool,
) -> Result<Style, String> {
    let (name, id) = custom_identity(name)?;
    let mut settings = settings.validated()?;
    let path = directory.join(format!("{id}.json"));
    let key = name.to_lowercase();
    if !path.is_file()
        && builtins()
            .iter()
            .any(|s| s.name.to_lowercase() == key || s.id == key)
    {
        return Err("Built-in composition names are reserved; choose your own name".into());
    }
    // A saved recipe is portable across documents with different editor fonts.
    settings
        .font
        .get_or_insert(crate::publication::DEFAULT_FONT);
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    if !path.exists() && paths(directory)?.len() >= MAX_STYLES {
        return Err("Composition library is full (128 styles)".into());
    }
    let bytes = serde_json::to_vec_pretty(&File {
        format: "suviy-composition".into(),
        version: 1,
        name: name.clone(),
        settings,
    })
    .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_FILE {
        return Err("Composition file exceeds 64 KiB".into());
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let sequence = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temp = directory.join(format!(
        ".composition-{}-{nonce}-{sequence}.tmp",
        std::process::id()
    ));
    // Do not remove a temporary file unless this operation created it.
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)
        .map_err(|e| e.to_string())?;
    let result = (|| {
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|e| e.to_string())?;
        if replace {
            fs::rename(&temp, &path).map_err(|e| e.to_string())?;
        } else {
            fs::hard_link(&temp, &path).map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    "Composition already exists; choose another name or explicitly replace it"
                        .into()
                } else {
                    e.to_string()
                }
            })?;
        }
        Ok::<_, String>(())
    })();
    drop(file);
    let _ = fs::remove_file(&temp);
    result?;
    Ok(Style {
        id,
        name,
        builtin: false,
        settings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn directory() -> PathBuf {
        std::env::temp_dir().join(format!(
            "suviy-styles-test-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ))
    }
    #[test]
    fn builtins_and_custom_recipes_roundtrip_without_text_and_require_explicit_replacement() {
        let dir = directory();
        let builtins = list(&dir).unwrap();
        assert_eq!(builtins.styles.len(), 5);
        assert_eq!(builtins.styles[0].settings.initial_lines, 0);
        for s in &builtins.styles {
            assert_eq!(s.settings.validated().unwrap(), s.settings);
            assert!(s.settings.font.is_some());
        }
        let mut recipe = builtins.styles[1].settings;
        recipe.initial_art.seed = u32::MAX;
        let saved = save(&dir, "  Мій сад  ", recipe, false).unwrap();
        assert_eq!(saved.name, "Мій сад");
        assert_eq!(resolve(&dir, &saved.id).unwrap(), recipe);
        let path = dir.join(format!("{}.json", saved.id));
        let original = fs::read(&path).unwrap();
        assert!(save(&dir, "МІЙ САД", Settings::default(), false).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        let changed = save(&dir, "МІЙ САД", Settings::default(), true).unwrap();
        assert_eq!(resolve(&dir, &saved.id).unwrap(), changed.settings);
        assert_eq!(list(&dir).unwrap().styles.len(), 6);
        assert!(!String::from_utf8(original).unwrap().contains("text\""));
        assert!(save(&dir, "Вірш", recipe, true).is_err());
        assert!(save(&dir, "essay", recipe, true).is_err());
        assert!(save(&dir, "\n", recipe, false).is_err());
        assert!(save(&dir, &"Ї".repeat(49), recipe, false).is_err());
        assert!(resolve(&dir, "../../anything").is_err());
        let bad = Settings {
            version: 999,
            ..recipe
        };
        assert!(save(&dir, "МІЙ САД", bad, true).is_err());
        assert_eq!(resolve(&dir, &saved.id).unwrap(), changed.settings);
        assert!(fs::read_dir(&dir)
            .unwrap()
            .all(|e| e.unwrap().path().extension().unwrap() == "json"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn malformed_saved_styles_do_not_hide_valid_recipes() {
        let dir = directory();
        let saved = save(&dir, "Добрий", Settings::default(), false).unwrap();
        fs::write(dir.join("custom-bad.json"), b"bad").unwrap();
        let catalog = list(&dir).unwrap();
        assert_eq!(catalog.styles.len(), 6);
        assert_eq!(catalog.warnings.len(), 1);
        fs::write(
            dir.join(format!("{}.json", saved.id)),
            vec![b' '; MAX_FILE + 1],
        )
        .unwrap();
        assert_eq!(list(&dir).unwrap().warnings.len(), 2);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn new_builtin_names_preserve_previously_saved_custom_recipes() {
        let dir = directory();
        fs::create_dir_all(&dir).unwrap();
        let (name, id) = custom_identity("Літопис").unwrap();
        let settings = Settings {
            font: Some(FontFamily::Spleen),
            ..Default::default()
        };
        // Simulate a custom file saved before the built-in with this name existed.
        fs::write(
            dir.join(format!("{id}.json")),
            serde_json::to_vec(&File {
                format: "suviy-composition".into(),
                version: 1,
                name: name.clone(),
                settings,
            })
            .unwrap(),
        )
        .unwrap();
        let catalog = list(&dir).unwrap();
        assert!(catalog.warnings.is_empty());
        assert_eq!(resolve(&dir, &id).unwrap(), settings);
        assert!(catalog.styles.iter().any(|s| s.id == id && !s.builtin));
        assert!(save(&dir, &name, settings, false).is_err());
        let mut changed = settings;
        changed.margin_mm = 30;
        save(&dir, &name, changed, true).unwrap();
        assert_eq!(resolve(&dir, &id).unwrap(), changed);
        assert_ne!(resolve(&dir, "chronicle").unwrap(), changed);
        assert!(save(&dir, "Рукопис", settings, true).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn unrelated_parallel_saves_remain_available() {
        let dir = directory();
        let workers: Vec<_> = (0..8)
            .map(|i| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    save(&dir, &format!("Style {i}"), Settings::default(), false).unwrap()
                })
            })
            .collect();
        for w in workers {
            w.join().unwrap();
        }
        assert_eq!(list(&dir).unwrap().styles.len(), 13);
        fs::remove_dir_all(dir).unwrap();
    }
}
