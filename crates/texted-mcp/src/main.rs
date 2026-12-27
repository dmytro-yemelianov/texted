use rmcp::{
    handler::server::wrapper::Parameters, schemars, tool, tool_router, transport::stdio, ServiceExt,
};
use serde::Deserialize;
use std::path::PathBuf;
use texted_app::{
    appearance::Appearance, preferences, publication::Settings as PublicationSettings,
    publication_project, visuals::LaceSettings,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct AppearancePayload {
    /// Complete appearance JSON returned by get_appearance.
    appearance_json: String,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct OrnamentPayload {
    /// Lace settings JSON returned by get_ornament_settings.
    lace_json: String,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ProjectPath {
    /// Local path to a .textedpub file.
    path: String,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ProjectPayload {
    /// Destination local file path.
    path: String,
    /// UTF-8 document contents.
    text: String,
    /// Versioned page settings JSON, as returned by read_publication_project.
    #[serde(default)]
    settings_json: Option<String>,
    /// Sparse paragraph bindings returned by read_publication_project; Unicode scalar ranges.
    #[serde(default)]
    paragraphs_json: Option<String>,
    /// Saved composition ID instead of settings_json; discover with list_publication_styles.
    #[serde(default)]
    style_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct PrintPayload {
    /// UTF-8 document contents.
    text: String,
    /// Versioned publication settings JSON; use publication_defaults for defaults.
    #[serde(default)]
    settings_json: Option<String>,
    /// Sparse paragraph bindings returned by read_publication_project; Unicode scalar ranges.
    #[serde(default)]
    paragraphs_json: Option<String>,
    /// Saved composition ID instead of settings_json; discover with list_publication_styles.
    #[serde(default)]
    style_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Role {
    Automatic,
    Body,
    Heading,
    Section,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ParagraphPayload {
    path: String,
    /// Unicode scalar offset inside a nonblank paragraph (not a UTF-8 byte offset).
    at: usize,
    role: Role,
    /// Section defaults to a new page; other roles default to continuous flow.
    #[serde(default)]
    new_page: Option<bool>,
    /// Optional stable per-section ornament variant.
    #[serde(default)]
    seed: Option<u32>,
}
fn publication_snapshot(
    text: &str,
    paragraphs: Option<&str>,
) -> Result<texted_buffer::BufferSnapshot, String> {
    if text.len() > 8 * 1024 * 1024 {
        return Err("Publication text is limited to 8 MiB".into());
    }
    let mut buffer = texted_buffer::TextBuffer::from_string(text.into());
    if let Some(json) = paragraphs {
        if json.len() > 256 * 1024 {
            return Err("Paragraph metadata is too large".into());
        }
        buffer.restore_paragraphs(
            serde_json::from_str(json).map_err(|e| format!("Invalid paragraph metadata: {e}"))?,
        )?;
    }
    Ok(buffer.create_snapshot())
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct DiaryPayload {
    /// Local diary directory. Defaults to ~/Documents/Suviy/Diary or SUVIY_DIARY_DIR.
    #[serde(default)]
    directory: Option<String>,
    /// YYYY-MM-DD; omit for today's local date.
    #[serde(default)]
    day: Option<String>,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct DiaryAppend {
    #[serde(flatten)]
    target: DiaryPayload,
    /// Literal UTF-8 text to append, including any newlines. Existing contents are preserved.
    text: String,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct DiaryPage {
    #[serde(default)]
    directory: Option<String>,
    /// Exclusive YYYY-MM-DD cursor for older entries; returned as next_before.
    #[serde(default)]
    before: Option<String>,
    /// 1–500; default 100. Search returns the first match in each entry.
    #[serde(default)]
    limit: Option<usize>,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct DiarySearch {
    #[serde(flatten)]
    page: DiaryPage,
    query: String,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum DiaryDirection {
    Previous,
    Next,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct DiaryNeighbor {
    #[serde(flatten)]
    target: DiaryPayload,
    direction: DiaryDirection,
}
fn diary_root(directory: Option<String>) -> Result<PathBuf, String> {
    directory
        .map(PathBuf::from)
        .map_or_else(texted_app::journal::directory, Ok)
}
fn diary_target(params: &DiaryPayload) -> Result<(PathBuf, String), String> {
    let directory = params
        .directory
        .as_ref()
        .map(PathBuf::from)
        .map_or_else(texted_app::journal::directory, Ok)?;
    let day = params
        .day
        .clone()
        .map_or_else(texted_app::journal::today, Ok)?;
    if !texted_app::journal::valid_day(&day) {
        return Err("Use a valid YYYY-MM-DD date".into());
    }
    Ok((directory, day))
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct StyleId {
    id: String,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct StylePayload {
    name: String,
    settings_json: String,
    /// Explicitly allow replacing a custom style with the same name.
    #[serde(default)]
    replace: bool,
}
fn publication_settings(
    settings: Option<&str>,
    style: Option<&str>,
) -> Result<PublicationSettings, String> {
    if let Some(id) = style {
        if settings.is_some() {
            return Err("Use either style_id or settings_json, not both".into());
        }
        return texted_app::publication_styles::resolve(
            &texted_app::publication_styles::default_directory()?,
            id,
        );
    }
    serde_json::from_str::<PublicationSettings>(settings.unwrap_or("{}"))
        .map_err(|e| e.to_string())?
        .validated()
}
#[derive(Clone, Default)]
struct SuviyServer {
    publication_jobs: std::sync::Arc<std::sync::Mutex<()>>,
}

#[tool_router(server_handler)]
impl SuviyServer {
    #[tool(
        description = "Read the complete Suviy appearance configuration, including visual effects, ligatures, ornaments, and global typography."
    )]
    fn get_appearance(&self) -> Result<String, String> {
        match appearance_path().and_then(|path| preferences::load(&path)) {
            Ok(mut settings) => {
                let visuals = settings.visuals();
                settings.visuals = Some(visuals);
                serde_json::to_string_pretty(&settings).map_err(|error| format!("Error: {error}"))
            }
            Err(error) => Err(format!("Error reading appearance settings: {error}")),
        }
    }

    #[tool(
        description = "Validate and save the complete Suviy appearance configuration. The app reads the settings file at startup, so restart Suviy to apply external MCP changes."
    )]
    fn set_appearance(
        &self,
        Parameters(params): Parameters<AppearancePayload>,
    ) -> Result<String, String> {
        let result = (|| {
            let settings: Appearance =
                serde_json::from_str(&params.appearance_json).map_err(|error| error.to_string())?;
            preferences::save_file(&appearance_path()?, &settings)
        })();
        result
            .map(|_| "Appearance settings saved".into())
            .map_err(|error| format!("Error saving appearance settings: {error}"))
    }

    #[tool(
        description = "Read the current ornament and stitch settings without returning unrelated appearance fields."
    )]
    fn get_ornament_settings(&self) -> Result<String, String> {
        match appearance_path().and_then(|path| preferences::load(&path)) {
            Ok(settings) => serde_json::to_string_pretty(&settings.visuals().lace)
                .map_err(|error| format!("Error: {error}")),
            Err(error) => Err(format!("Error reading ornament settings: {error}")),
        }
    }

    #[tool(
        description = "Validate and save ornament/lace settings while preserving all other appearance options. Changes apply after Suviy restarts."
    )]
    fn set_ornament_settings(
        &self,
        Parameters(params): Parameters<OrnamentPayload>,
    ) -> Result<String, String> {
        let result = (|| {
            let mut settings: Appearance = preferences::load(&appearance_path()?)?;
            let patch: serde_json::Value =
                serde_json::from_str(&params.lace_json).map_err(|error| error.to_string())?;
            let mut visuals = settings.visuals();
            let mut lace = serde_json::to_value(visuals.lace).map_err(|error| error.to_string())?;
            merge_json(&mut lace, patch);
            visuals.lace = serde_json::from_value::<LaceSettings>(lace)
                .map_err(|error| error.to_string())?
                .normalized();
            settings.visuals = Some(visuals);
            preferences::save_file(&appearance_path()?, &settings)
        })();
        result
            .map(|_| "Ornament settings saved".into())
            .map_err(|error| format!("Error saving ornament settings: {error}"))
    }

    #[tool(
        description = "Read a portable .textedpub project as JSON containing UTF-8 text and validated A4 page settings."
    )]
    fn read_publication_project(
        &self,
        Parameters(params): Parameters<ProjectPath>,
    ) -> Result<String, String> {
        match publication_project::load(&PathBuf::from(params.path)) {
            Ok(project) => {
                let mut value =
                    serde_json::json!({"text": project.text, "settings": project.settings});
                if !project.paragraphs.is_empty() {
                    value["paragraphs"] = serde_json::json!(project.paragraphs);
                }
                serde_json::to_string_pretty(&value).map_err(|error| format!("Error: {error}"))
            }
            Err(error) => Err(format!("Error reading publication project: {error}")),
        }
    }

    #[tool(
        description = "Validate and write a portable .textedpub project containing UTF-8 text and A4 page settings. The path must end in .textedpub; an existing file is replaced only if it is a valid project, keeping its saved handwriting. Omit paragraphs_json to keep the existing paragraph roles, or pass [] to clear them."
    )]
    async fn write_publication_project(
        &self,
        Parameters(params): Parameters<ProjectPayload>,
    ) -> Result<String, String> {
        let jobs = self.publication_jobs.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = jobs
                .try_lock()
                .map_err(|_| "Another publication operation is running".to_owned())?;
            let settings =
                publication_settings(params.settings_json.as_deref(), params.style_id.as_deref())?;
            let snapshot = publication_snapshot(&params.text, params.paragraphs_json.as_deref())?;
            publication_project::update(
                PathBuf::from(params.path).as_path(),
                &params.text,
                settings,
                params
                    .paragraphs_json
                    .is_some()
                    .then(|| snapshot.paragraphs.to_vec()),
            )
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map(|()| "Publication project saved".into())
        .map_err(|error| format!("Error writing publication project: {error}"))
    }

    #[tool(
        description = "Export UTF-8 text and versioned page settings to a vector A4 PDF with embedded bitmap contours, illuminated initials, ornaments and searchable Unicode text. Writes atomically to the supplied path, which must end in .pdf; an existing file is replaced only if it is a PDF. Missing font defaults to Spleen; missing settings receive publication defaults."
    )]
    async fn export_publication_pdf(
        &self,
        Parameters(params): Parameters<ProjectPayload>,
    ) -> Result<String, String> {
        let jobs = self.publication_jobs.clone();
        let result = tokio::task::spawn_blocking(move || {
            let _guard = jobs
                .try_lock()
                .map_err(|_| "Another publication export is running".to_owned())?;
            texted_app::publication_pdf::check_destination(&PathBuf::from(&params.path))?;
            let settings =
                publication_settings(params.settings_json.as_deref(), params.style_id.as_deref())?;
            let snapshot = publication_snapshot(&params.text, params.paragraphs_json.as_deref())?;
            let report = texted_app::publication_pdf::export_snapshot(
                &PathBuf::from(&params.path),
                &snapshot,
                settings,
                &|| false,
            )?;
            serde_json::to_string_pretty(&serde_json::json!({"path":params.path,"report":report}))
                .map_err(|e| e.to_string())
        })
        .await
        .unwrap_or_else(|error| Err(format!("Publication worker failed: {error}")));
        result.map_err(|e| format!("Error exporting PDF: {e}"))
    }

    #[tool(
        description = "Request the native macOS print dialog for UTF-8 text and publication settings. Generates the same vector A4 PDF as export, then opens a Suviy print-panel process; only the user's confirmation in that dialog sends a printer job. Returns dialog_requested with its process ID, not a claim that printing completed."
    )]
    async fn print_publication(
        &self,
        Parameters(params): Parameters<PrintPayload>,
    ) -> Result<String, String> {
        let jobs = self.publication_jobs.clone();
        let result = tokio::task::spawn_blocking(move || {
            let _guard = jobs
                .try_lock()
                .map_err(|_| "Another publication export is running".to_owned())?;
            let settings =
                publication_settings(params.settings_json.as_deref(), params.style_id.as_deref())?;
            let snapshot = publication_snapshot(&params.text, params.paragraphs_json.as_deref())?;
            let request =
                texted_app::publication_print::request_print_snapshot(&snapshot, settings)?;
            serde_json::to_string_pretty(
                &serde_json::json!({"status":"dialog_requested","request":request}),
            )
            .map_err(|e| e.to_string())
        })
        .await
        .unwrap_or_else(|error| Err(format!("Publication worker failed: {error}")));
        result.map_err(|e| format!("Error requesting print dialog: {e}"))
    }

    #[tool(
        description = "List explicit paragraph roles in a .textedpub project: stable IDs, Unicode scalar ranges, role, page break, seed, fingerprint and a short excerpt. Blank-line-separated paragraphs without an override use automatic body/opening settings."
    )]
    async fn list_publication_paragraphs(
        &self,
        Parameters(params): Parameters<ProjectPath>,
    ) -> Result<String, String> {
        tokio::task::spawn_blocking(move || {
            let project = publication_project::load(&PathBuf::from(params.path))?;
            let snapshot = project.snapshot()?;
            let entries: Vec<_> = project.paragraphs.iter().map(|mark| serde_json::json!({
                "mark":mark, "excerpt":snapshot.content.slice(mark.range.clone()).chars().take(96).collect::<String>()
            })).collect();
            serde_json::to_string_pretty(&entries).map_err(|e|e.to_string())
        }).await.unwrap_or_else(|e|Err(e.to_string())).map_err(|e| format!("Error listing paragraph roles: {e}"))
    }
    #[tool(
        description = "Set or clear an explicit paragraph role in a .textedpub project at a Unicode scalar offset. Roles: automatic (clear override), body, heading (rubric kept with following text), section (illuminated headpiece and new-page default). Atomically saves the project and returns all bindings. Section seeds vary independently from the document style."
    )]
    async fn set_publication_paragraph(
        &self,
        Parameters(params): Parameters<ParagraphPayload>,
    ) -> Result<String, String> {
        let jobs = self.publication_jobs.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = jobs
                .try_lock()
                .map_err(|_| "Another publication operation is running".to_owned())?;
            let path = PathBuf::from(params.path);
            let project = publication_project::load(&path)?;
            let mut buffer = texted_buffer::TextBuffer::from_snapshot(&project.snapshot()?);
            use texted_buffer::paragraphs::{ParagraphRole, ParagraphStyle};
            let role = match params.role {
                Role::Automatic => None,
                Role::Body => Some(ParagraphRole::Body),
                Role::Heading => Some(ParagraphRole::Heading),
                Role::Section => Some(ParagraphRole::Section),
            };
            buffer.set_paragraph_style(
                params.at,
                role.map(|role| ParagraphStyle {
                    role,
                    new_page: params.new_page.unwrap_or(role == ParagraphRole::Section),
                    seed: params.seed,
                }),
            )?;
            let snapshot = buffer.create_snapshot();
            publication_project::save_snapshot(&path, &snapshot, project.settings)?;
            serde_json::to_string_pretty(snapshot.paragraphs.as_ref()).map_err(|e| e.to_string())
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(|e| format!("Error setting paragraph role: {e}"))
    }

    #[tool(
        description = "List diary entries newest first, with date/path/byte size/modified time and an exclusive next_before cursor. Read-only, regular YYYY-MM-DD.txt files only; missing directory returns an empty page. Limit 1–500."
    )]
    async fn list_diary_entries(
        &self,
        Parameters(params): Parameters<DiaryPage>,
    ) -> Result<String, String> {
        tokio::task::spawn_blocking(move || {
            let root = diary_root(params.directory)?;
            let page = texted_app::journal::list_entries(
                &root,
                params.before.as_deref(),
                params.limit.unwrap_or(100),
            )?;
            serde_json::to_string(&page).map_err(|e| e.to_string())
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(|e| format!("Error listing diary: {e}"))
    }
    #[tool(
        description = "Find the nearest existing previous (older) or next (newer) diary entry relative to day. Never creates a file. Returns entry or null; date defaults to today."
    )]
    async fn adjacent_diary_entry(
        &self,
        Parameters(params): Parameters<DiaryNeighbor>,
    ) -> Result<String, String> {
        tokio::task::spawn_blocking(move || {
            let (root, day) = diary_target(&params.target)?;
            let direction = match params.direction {
                DiaryDirection::Previous => texted_app::journal::Direction::Previous,
                DiaryDirection::Next => texted_app::journal::Direction::Next,
            };
            let entry = texted_app::journal::adjacent_entry(&root, &day, direction)?;
            Ok::<_, String>(serde_json::json!({"entry":entry}).to_string())
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(|e| format!("Error navigating diary: {e}"))
    }
    #[tool(
        description = "Search all dated diary files for a case-insensitive literal query (1–256 characters, one line). Newest first, first match per entry, original UTF-8 byte boundaries and zero-based line/scalar columns plus excerpt. Limit 1–500. Each page reads at most 64 MiB; next_before resumes older entries, skipped counts unreadable/over-8-MiB files. Read-only."
    )]
    async fn search_diary_entries(
        &self,
        Parameters(params): Parameters<DiarySearch>,
    ) -> Result<String, String> {
        tokio::task::spawn_blocking(move || {
            let root = diary_root(params.page.directory)?;
            let page = texted_app::journal::search_entries(
                &root,
                &params.query,
                params.page.before.as_deref(),
                params.page.limit.unwrap_or(100),
            )?;
            serde_json::to_string(&page).map_err(|e| e.to_string())
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(|e| format!("Error searching diary: {e}"))
    }
    #[tool(
        description = "Create or locate a local daily UTF-8 .txt diary entry. Uses today's local date unless day=YYYY-MM-DD is supplied. Never replaces existing contents; returns path/date. GUI: F12 opens today's entry; Shift+F12 browses entries; Shift+F6 toggles typewriter mode."
    )]
    async fn prepare_diary_entry(
        &self,
        Parameters(params): Parameters<DiaryPayload>,
    ) -> Result<String, String> {
        tokio::task::spawn_blocking(move || {
            let (root, day) = diary_target(&params)?;
            let path = texted_app::journal::prepare(&root, &day)?;
            Ok::<_, String>(serde_json::json!({"path":path,"day":day,"settings":texted_app::journal::publication_settings()}).to_string())
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(|e| format!("Error preparing diary: {e}"))
    }
    #[tool(
        description = "Read a dated UTF-8 diary entry without creating or changing it. Returns the literal text and local path; maximum 8 MiB."
    )]
    async fn read_diary_entry(
        &self,
        Parameters(params): Parameters<DiaryPayload>,
    ) -> Result<String, String> {
        tokio::task::spawn_blocking(move||{let(root,day)=diary_target(&params)?;let text=texted_app::journal::read(&root,&day)?;Ok::<_,String>(serde_json::json!({"path":texted_app::journal::entry_path(&root,&day)?,"day":day,"text":text}).to_string())}).await.unwrap_or_else(|e|Err(e.to_string())).map_err(|e| format!("Error reading diary: {e}"))
    }
    #[tool(
        description = "Append literal UTF-8 text to a dated local diary entry, creating it if needed. Preserves existing contents, serializes cooperating writers with a file lock, and flushes to disk. Text is required, maximum 1 MiB; newlines are supplied by the caller."
    )]
    async fn append_diary_entry(
        &self,
        Parameters(params): Parameters<DiaryAppend>,
    ) -> Result<String, String> {
        tokio::task::spawn_blocking(move || {
            let (root, day) = diary_target(&params.target)?;
            let path = texted_app::journal::append(&root, &day, &params.text)?;
            Ok::<_, String>(
                serde_json::json!({"path":path,"day":day,"status":"appended"}).to_string(),
            )
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(|e| format!("Error appending diary: {e}"))
    }

    #[tool(
        description = "List reusable publication compositions: built-in verse, essay and journal plus saved custom names, IDs and complete settings. Invalid saved files appear as warnings. The GUI refreshes this library when opening F8 preview."
    )]
    async fn list_publication_styles(&self) -> Result<String, String> {
        tokio::task::spawn_blocking(|| {
            let catalog = texted_app::publication_styles::list(
                &texted_app::publication_styles::default_directory()?,
            )?;
            serde_json::to_string_pretty(&catalog).map_err(|e| e.to_string())
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(|e| format!("Error listing compositions: {e}"))
    }
    #[tool(
        description = "Resolve a saved composition ID to complete publication settings. write_publication_project, export_publication_pdf and print_publication accept style_id directly instead of settings_json."
    )]
    async fn get_publication_style(
        &self,
        Parameters(params): Parameters<StyleId>,
    ) -> Result<String, String> {
        tokio::task::spawn_blocking(move || {
            let settings = texted_app::publication_styles::resolve(
                &texted_app::publication_styles::default_directory()?,
                &params.id,
            )?;
            serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(|e| format!("Error reading composition: {e}"))
    }
    #[tool(
        description = "Save reusable publication settings under a custom name, without document text. Name is limited to 48 characters / 120 UTF-8 bytes. Built-in names are reserved; replacing an existing custom name requires replace=true. A missing font becomes Spleen for reproducibility."
    )]
    async fn save_publication_style(
        &self,
        Parameters(params): Parameters<StylePayload>,
    ) -> Result<String, String> {
        tokio::task::spawn_blocking(move || {
            let settings =
                serde_json::from_str(&params.settings_json).map_err(|e| e.to_string())?;
            let style = texted_app::publication_styles::save(
                &texted_app::publication_styles::default_directory()?,
                &params.name,
                settings,
                params.replace,
            )?;
            serde_json::to_string_pretty(&style).map_err(|e| e.to_string())
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(|e| format!("Error saving composition: {e}"))
    }

    #[tool(
        description = "List supported ornamental connection styles, including botanical, geometric, stitch, bead, rope, roots, spark, and flame styles."
    )]
    fn list_ornament_styles(&self) -> Result<String, String> {
        let styles: Vec<_> = texted_app::visuals::LaceStyle::ALL
            .into_iter()
            .map(|style| serde_json::json!({ "id": style, "name": style.name() }))
            .collect();
        serde_json::to_string_pretty(&styles).map_err(|error| format!("Error: {error}"))
    }

    #[tool(
        description = "List valid themes, fonts, framebuffer modes, cursors, and publication initial patterns, palettes and frame styles with default page settings."
    )]
    fn list_appearance_options(&self) -> Result<String, String> {
        let options = serde_json::json!({
            "background": {"settings":"visuals.background","defaults":texted_app::visuals::Background::default(),"modes":texted_app::visuals::BackgroundMode::ALL.into_iter().map(|v|serde_json::json!({"id":v,"name":v.name()})).collect::<Vec<_>>(),"strength":[0,100],"speed":[0,100],"window_only":true},
            "typing_motions": texted_app::lace::sparks::Motion::ALL.into_iter().map(|v|serde_json::json!({"id":v,"name":v.name()})).collect::<Vec<_>>(),
            "flourish_defaults": texted_app::visuals::FlourishSettings::default(),
            "flourish_parameters": (["reach", "height", "bend", "curl", "branching", "spread", "variation"].into_iter().zip(texted_app::visuals::FlourishSettings::PARAMS).map(|(id,p)|serde_json::json!({"id":id,"name":p.title,"min":p.low,"max":p.high,"step":p.step,"default":p.default})).collect::<Vec<_>>()),
            "frame_styles": texted_app::publication::FrameStyle::ALL.into_iter().map(|v|serde_json::json!({"id":v,"name":v.name()})).collect::<Vec<_>>(),
            "publication_paragraph_roles": ["automatic", "body", "heading", "section"],
            "editor_render_modes": ["pixel", "vector"],
            "editor_render_default": "pixel",
            "editor_initials": {"appearance_setting":"editor_initials","default":false,"recipe":"editor_initial_style.art","scope":"editor_initial_style.every_paragraph","pen":"editor_initial_style.pen","lines":"editor_initial_style.lines","defaults":texted_app::appearance::EditorInitialSettings::default(),"independent_of_publication":true,"render_modes":["pixel","vector"],"requires_word_wrap":true},
            "editor_vector_ornaments": {"settings":"visuals.lace","connections":true,"dividers":true,"flourishes":true,"upa_archive":true,"attachment":"glyph_outlines"},
            "editor_vector_typography_limits": {"size_px":[12,96],"zoom_percent":[10,800],"line_spacing":[100,180],"nib_tilt":[0,100],"writing_speed":[0,100]},
            "editor_vector_handwriting": {"family":"cursive","nib_tilt":"vector_typography.nib_tilt","writing_speed":"vector_typography.writing_speed","typing_pace":"vector_typography.typing_pace","typing_pace_default":true,"omitted_when_default":true},
            "editor_handwriting_tool": {"setting":"vector_typography.tool","values":texted_app::appearance::Tool::ALL.into_iter().map(|t|serde_json::json!({"id":t,"name":t.name()})).collect::<Vec<_>>(),"default":"pen","omitted_when_default":true},
            "editor_paper": {"setting":"paper","values":texted_app::appearance::Paper::ALL.into_iter().map(|p|serde_json::json!({"id":p,"name":p.name()})).collect::<Vec<_>>(),"default":"plain","needs":"a handwriting font","omitted_when_default":true},
            "editor_vector_fonts": texted_app::appearance::VectorFontFamily::ALL.into_iter().map(|f|serde_json::json!({"id":f,"name":f.name()})).collect::<Vec<_>>(),
            "editor_vector_font_setting":"vector_typography.family",
            "editor_vector_chancery": {"family":"chancery","flourishes":"vector_typography.flourishes","flourishes_values":["off","modest","rich","grand"],"flourishes_default":"modest","omitted_when_default":true,"writing_speed":"vector_typography.writing_speed","typing_pace":"vector_typography.typing_pace","letters":"ukrainian, english, digits, punctuation; other characters use the cursive hand"},
            "editor_vector_bastarda": {"family":"bastarda","writing_speed":"vector_typography.writing_speed","typing_pace":"vector_typography.typing_pace","letters":"ukrainian, english, digits, punctuation; other characters use the cursive hand"},
            "editor_vector_font": {"id":"cormorant_garamond","name":texted_app::publication_vector::FONT_NAME},
            "editor_vector_typography_defaults": texted_app::appearance::VectorTypography::default(),
            "writing_defaults": {"typewriter":false,"writing_columns":76,"min_columns":32,"max_columns":120},
            "publication_typography_defaults": PublicationSettings::default().typography,
            "diary_navigation": {"list":"list_diary_entries","adjacent":"adjacent_diary_entry","search":"search_diary_entries","order":"newest_first","search_match":"first_per_entry","search_case":"unicode_lowercase","search_page_bytes":67108864},
            "diary_publication_defaults": texted_app::journal::publication_settings(),
            "publication_defaults": PublicationSettings::default(),
            "publication_openings": texted_app::publication::Opening::ALL.into_iter().map(|v|serde_json::json!({"id":v,"name":v.name()})).collect::<Vec<_>>(),
            "publication_render_modes": texted_app::publication::RenderMode::ALL.into_iter().map(|v|serde_json::json!({"id":v,"name":v.name()})).collect::<Vec<_>>(),
            "publication_vector_font": {"id":"cormorant_garamond","name":texted_app::publication_vector::FONT_NAME},
            "initial_pixel_grids": texted_app::publication::PixelGrid::ALL.into_iter().map(|v|serde_json::json!({"id":v,"name":v.name()})).collect::<Vec<_>>(),
            "initial_pixel_details": texted_app::publication::PixelDetail::ALL.into_iter().map(|v|serde_json::json!({"id":v,"name":v.name()})).collect::<Vec<_>>(),
            "initial_dither": {"min":0,"max":100,"default":25,"active_pattern":"manuscript"},
            "initial_patterns": texted_app::publication::InitialPattern::ALL.into_iter().map(|v| serde_json::json!({"id": v, "name": v.name()})).collect::<Vec<_>>(),
            "initial_palettes": texted_app::publication::InitialPalette::ALL.into_iter().map(|v| serde_json::json!({"id": v, "name": v.name()})).collect::<Vec<_>>(),
            "themes": texted_app::appearance::Theme::ALL.into_iter().map(|value| serde_json::json!({"id": value, "name": value.name()})).collect::<Vec<_>>(),
            "fonts": texted_app::appearance::FontFamily::ALL.into_iter().map(|value| serde_json::json!({"id": value, "name": value.name()})).collect::<Vec<_>>(),
            "framebuffers": texted_app::framebuffer::Framebuffer::ALL.into_iter().map(|value| serde_json::json!({"id": value, "name": value.name()})).collect::<Vec<_>>(),
            "mouse_cursors": texted_app::appearance::MouseCursor::ALL.into_iter().map(|value| serde_json::json!({"id": value, "name": value.name()})).collect::<Vec<_>>(),
        });
        serde_json::to_string_pretty(&options).map_err(|error| format!("Error: {error}"))
    }

    #[tool(
        description = "List the built-in UPA embroidery patterns, including their persistent pattern number and source-page metadata."
    )]
    fn list_embroidery_patterns(&self) -> Result<String, String> {
        let patterns: Vec<_> = texted_app::lace::archive::patterns()
            .iter()
            .map(|pattern| {
                serde_json::json!({
                    "id": pattern.id,
                    "number": pattern.number,
                    "name": pattern.name(),
                    "source_page": pattern.pdf_page,
                    "width": pattern.width(),
                    "height": pattern.height(),
                })
            })
            .collect();
        serde_json::to_string_pretty(&patterns).map_err(|error| format!("Error: {error}"))
    }
}

fn appearance_path() -> Result<PathBuf, String> {
    preferences::default_path().ok_or_else(|| "Suviy appearance path is unavailable".into())
}
fn merge_json(target: &mut serde_json::Value, patch: serde_json::Value) {
    match (target, patch) {
        (serde_json::Value::Object(target), serde_json::Value::Object(patch)) => {
            for (key, value) in patch {
                merge_json(target.entry(key).or_insert(serde_json::Value::Null), value);
            }
        }
        (target, patch) => *target = patch,
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let service = SuviyServer::default().serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn publication_payloads_accept_style_ids_or_legacy_settings_but_reject_ambiguity() {
        let recipe: ProjectPayload =
            serde_json::from_str(r#"{"path":"out.pdf","text":"Їжак","style_id":"essay"}"#).unwrap();
        assert_eq!(recipe.style_id.as_deref(), Some("essay"));
        assert!(recipe.settings_json.is_none());
        let legacy: ProjectPayload = serde_json::from_str(
            r#"{"path":"out.pdf","text":"Їжак","settings_json":"{\"margin_mm\":30}"}"#,
        )
        .unwrap();
        assert!(legacy.style_id.is_none());
        assert_eq!(
            publication_settings(legacy.settings_json.as_deref(), None)
                .unwrap()
                .margin_mm,
            30
        );
        assert!(publication_settings(Some("{}"), Some("essay")).is_err());
        assert_eq!(
            publication_settings(None, None).unwrap(),
            PublicationSettings::default()
        );
        assert!(publication_settings(Some("{\"version\":999}"), None).is_err());
    }
    /// What a client sees: failures must carry the protocol's error flag.
    fn is_error(result: Result<String, String>) -> bool {
        use rmcp::handler::server::tool::IntoCallToolResult;
        match result.into_call_tool_result().unwrap() {
            rmcp::model::CallToolResponse::Complete(result) => result.is_error == Some(true),
            other => panic!("unexpected response: {other:?}"),
        }
    }
    fn payload(path: &std::path::Path, text: &str) -> Parameters<ProjectPayload> {
        Parameters(ProjectPayload {
            path: path.to_string_lossy().into_owned(),
            text: text.into(),
            settings_json: None,
            paragraphs_json: None,
            style_id: None,
        })
    }
    #[tokio::test]
    async fn rewriting_a_project_keeps_its_handwriting_and_never_replaces_other_files() {
        let dir = std::env::temp_dir().join(format!("suviy-mcp-write-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let server = SuviyServer::default();
        let path = dir.join("book.textedpub");
        let mut buffer = texted_buffer::TextBuffer::from_string("мама".into());
        buffer.insert(0, "Щ");
        let original = buffer.create_snapshot();
        publication_project::save_snapshot(&path, &original, Default::default()).unwrap();

        let result = server
            .write_publication_project(payload(&path, "Щмама"))
            .await;
        assert_eq!(result.unwrap(), "Publication project saved");
        let same = publication_project::load(&path).unwrap();
        assert_eq!(
            same.handwriting,
            Some(original.character_ids.archive(&original.content))
        );

        let result = server
            .write_publication_project(payload(&path, "Щмама!"))
            .await;
        assert_eq!(result.unwrap(), "Publication project saved");
        let edited = publication_project::load(&path)
            .unwrap()
            .snapshot()
            .unwrap();
        for at in 0..5 {
            assert_eq!(edited.character_ids.get(at), original.character_ids.get(at));
        }

        for name in ["notes.txt", "plain.textedpub"] {
            let other = dir.join(name);
            std::fs::write(&other, "не проєкт").unwrap();
            let result = server
                .write_publication_project(payload(&other, "нове"))
                .await;
            assert!(is_error(result));
            assert_eq!(std::fs::read_to_string(&other).unwrap(), "не проєкт");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn pdf_export_replaces_only_pdf_files() {
        let dir = std::env::temp_dir().join(format!("suviy-mcp-pdf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let server = SuviyServer::default();
        for name in ["notes.txt", "notes.pdf"] {
            let path = dir.join(name);
            std::fs::write(&path, "не PDF").unwrap();
            let result = server.export_publication_pdf(payload(&path, "Їжак")).await;
            assert!(is_error(result));
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "не PDF");
        }
        let path = dir.join("book.PDF");
        for text in ["Їжак", "Їжак удруге"] {
            let result = server.export_publication_pdf(payload(&path, text)).await;
            assert!(!is_error(result));
            assert!(std::fs::read(&path).unwrap().starts_with(b"%PDF-"));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
