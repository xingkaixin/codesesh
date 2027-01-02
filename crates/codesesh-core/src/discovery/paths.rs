use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct PathEnvironment {
    pub home: PathBuf,
    pub cwd: PathBuf,
    pub platform: String,
    pub variables: HashMap<String, String>,
}
impl PathEnvironment {
    pub fn current() -> std::io::Result<Self> {
        Ok(Self {
            home: std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map(PathBuf::from)
                .ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "home directory is unavailable",
                    )
                })?,
            cwd: std::env::current_dir()?,
            platform: if cfg!(windows) {
                "win32"
            } else if cfg!(target_os = "macos") {
                "darwin"
            } else {
                "linux"
            }
            .into(),
            variables: std::env::vars().collect(),
        })
    }
    fn expand_home(&self, value: &str) -> Option<PathBuf> {
        let value = value.trim();
        if value.is_empty() {
            return None;
        }
        Some(if value == "~" {
            self.home.clone()
        } else if value.starts_with("~/") || value.starts_with("~\\") {
            self.home.join(&value[2..])
        } else {
            PathBuf::from(value)
        })
    }
    fn resolve_path_value(&self, value: &str) -> Option<PathBuf> {
        let path = self.expand_home(value)?;
        Some(if path.is_absolute() {
            path
        } else {
            crate::projects::normalize_project_directory(&self.cwd.join(path).to_string_lossy())
                .into()
        })
    }
    pub(crate) fn read_env_path(&self, name: &str) -> Option<PathBuf> {
        self.resolve_path_value(self.variables.get(name)?)
    }
    fn configured_claude_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(raw) = self.variables.get("CLAUDE_CONFIG_DIRS") {
            for entry in std::env::split_paths(raw) {
                let resolved = match entry.to_str() {
                    Some(text) => self.resolve_path_value(text),
                    None if !entry.as_os_str().is_empty() => Some(if entry.is_absolute() {
                        entry
                    } else {
                        self.cwd.join(entry)
                    }),
                    None => None,
                };
                if let Some(path) = resolved {
                    dirs.push(path);
                }
            }
        }
        if let Some(path) = self.read_env_path("CLAUDE_CONFIG_DIR") {
            dirs.push(path);
        }
        dirs
    }
    fn claude_xdg_projects_dir(&self) -> PathBuf {
        self.variables
            .get("XDG_CONFIG_HOME")
            .and_then(|value| self.expand_home(value))
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| self.home.join(".config"))
            .join("claude/projects")
    }
    fn home_path(&self, name: &str, fallback: &str) -> PathBuf {
        self.read_env_path(name)
            .unwrap_or_else(|| self.home.join(fallback))
    }
    fn desktop(&self, name: &str) -> PathBuf {
        match self.platform.as_str() {
            "darwin" => self.home.join("Library/Application Support").join(name),
            "win32" => self
                .read_env_path("APPDATA")
                .unwrap_or_else(|| self.home.join("AppData/Roaming"))
                .join(name),
            _ => self
                .read_env_path("XDG_CONFIG_HOME")
                .unwrap_or_else(|| self.home.join(".config"))
                .join(name),
        }
    }
    fn pi_settings_session_dir(&self, agent_dir: &Path) -> Option<PathBuf> {
        let settings: serde_json::Value =
            serde_json::from_slice(&std::fs::read(agent_dir.join("settings.json")).ok()?).ok()?;
        // Pi resolves a relative sessionDir from the directory it runs in, which is unknown here.
        self.expand_home(settings["sessionDir"].as_str()?)
            .filter(|path| path.is_absolute())
    }
    pub(crate) fn data_root(&self, agent: &str) -> Option<PathBuf> {
        Some(match agent {
            "claudecode" => self
                .configured_claude_dirs()
                .into_iter()
                .next()
                .unwrap_or_else(|| self.home.join(".claude")),
            "qoder" => self.home_path("QODER_CONFIG_DIR", ".qoder"),
            "qoder-cn" => self.home_path("QODERCN_CONFIG_DIR", ".qoder-cn"),
            "codex" => self.home_path("CODEX_HOME", ".codex"),
            "antigravity" => self
                .read_env_path("ANTIGRAVITY_CONVERSATIONS_DIR")
                .and_then(|path| path.parent().map(Path::to_owned))
                .unwrap_or_else(|| self.home.join(".gemini/antigravity")),
            "antigravity-cli" => self
                .read_env_path("AGY_CONVERSATIONS_DIR")
                .and_then(|path| path.parent().map(Path::to_owned))
                .unwrap_or_else(|| self.home.join(".gemini/antigravity-cli")),
            "gemini-cli" => self
                .read_env_path("GEMINI_CLI_HOME")
                .unwrap_or_else(|| self.home.clone())
                .join(".gemini"),
            "kimi" => self.home_path("KIMI_SHARE_DIR", ".kimi"),
            "kimi-code" => self.home_path("KIMI_CODE_HOME", ".kimi-code"),
            "grok" => self.home_path("GROK_HOME", ".grok"),
            "pi" => self.home_path("PI_CODING_AGENT_DIR", ".pi/agent"),
            "pi-roam" => self.read_env_path("PI_ROAM_DATA_DIR").unwrap_or_else(|| {
                match self.platform.as_str() {
                    "darwin" => self.home.join("Library/Application Support/Pi/pis"),
                    "win32" => self
                        .variables
                        .get("LOCALAPPDATA")
                        .and_then(|value| self.expand_home(value))
                        .filter(|path| path.is_absolute())
                        .unwrap_or_else(|| self.home.join("AppData/Local"))
                        .join("Pi/pis"),
                    _ => self
                        .variables
                        .get("XDG_DATA_HOME")
                        .and_then(|value| self.expand_home(value))
                        .filter(|path| path.is_absolute())
                        .unwrap_or_else(|| self.home.join(".local/share"))
                        .join("pi/pis"),
                }
            }),
            "omp" => self.home.join(".omp"),
            "dim" => self.home_path("DIMCODE_HOME", ".dimcode"),
            "dsh" => self.home_path("DSH_HOME", ".dsh"),
            "cursor" => match self.read_env_path("CURSOR_DATA_PATH") {
                Some(path) => path,
                None => {
                    let path = self.desktop("Cursor").join("User");
                    if !path.exists() {
                        return None;
                    }
                    path
                }
            },
            "droid" => self
                .read_env_path("FACTORY_HOME_OVERRIDE")
                .unwrap_or_else(|| self.home.clone())
                .join(".factory"),
            "deepchat" => self
                .read_env_path("DEEPCHAT_USER_DATA_DIR")
                .unwrap_or_else(|| self.desktop("DeepChat")),
            "cherrystudio" => self
                .read_env_path("CHERRYSTUDIO_USER_DATA_DIR")
                .unwrap_or_else(|| self.desktop("CherryStudio")),
            "opencode" => self
                .read_env_path("XDG_DATA_HOME")
                .unwrap_or_else(|| self.home.join(".local/share"))
                .join("opencode"),
            "zcode" if self.platform == "darwin" || self.platform == "win32" => {
                self.home.join(".zcode")
            }
            "minimax-code" => self
                .read_env_path("MINIMAX_DATA_DIR")
                .or_else(|| self.read_env_path("MAVIS_DATA_DIR"))
                .unwrap_or_else(|| {
                    let first = self.home.join(".minimax");
                    let second = self.home.join(".minimax-code");
                    if !first.join("v2/sqlite/runtime-state.sqlite").exists()
                        && second.join("v2/sqlite/runtime-state.sqlite").exists()
                    {
                        second
                    } else {
                        first
                    }
                }),
            _ => return None,
        })
    }
    pub(crate) fn source(&self, agent: &str) -> Option<AgentSource> {
        let data_root = self.data_root(agent)?;
        let fallback = self.cwd.join("data").join(agent);
        let configured_claude = if agent == "claudecode" {
            self.configured_claude_dirs()
        } else {
            Vec::new()
        };
        let mut claude_extra_roots = Vec::new();
        let primary = match agent {
            "antigravity" => self
                .read_env_path("ANTIGRAVITY_CONVERSATIONS_DIR")
                .unwrap_or_else(|| data_root.join("conversations")),
            "antigravity-cli" => self
                .read_env_path("AGY_CONVERSATIONS_DIR")
                .unwrap_or_else(|| data_root.join("conversations")),
            "gemini-cli" => data_root.join("tmp"),
            "claudecode" => {
                if !configured_claude.is_empty() {
                    let mut roots = Vec::new();
                    for dir in &configured_claude {
                        let projects = claude_projects_dir(dir.clone());
                        if !roots.contains(&projects) {
                            roots.push(projects);
                        }
                    }
                    claude_extra_roots = roots.split_off(1);
                    roots.into_iter().next().unwrap()
                } else {
                    data_root.join("projects")
                }
            }
            "qoder" | "qoder-cn" => data_root.join("projects"),
            "codex" | "kimi" | "kimi-code" | "grok" => data_root.join("sessions"),
            "droid" => data_root.join("sessions"),
            "pi" => self
                .read_env_path("PI_CODING_AGENT_SESSION_DIR")
                .or_else(|| self.pi_settings_session_dir(&data_root))
                .unwrap_or_else(|| data_root.join("sessions")),
            "omp" => match self.read_env_path("XDG_DATA_HOME") {
                Some(path) if self.platform != "win32" && path.join("omp").exists() => {
                    path.join("omp/sessions")
                }
                _ => data_root.join("agent/sessions"),
            },
            "dim" => {
                if self.read_env_path("DIMCODE_HOME").is_some() {
                    data_root.join("rust/dimcode.sqlite")
                } else {
                    data_root.clone()
                }
            }
            "opencode" => {
                if let Some(value) = self
                    .variables
                    .get("OPENCODE_DB")
                    .map(|value| value.trim())
                    .filter(|value| !value.is_empty())
                {
                    if value == ":memory:" {
                        return None;
                    }
                    let path = Path::new(value);
                    if path.is_absolute() {
                        path.to_owned()
                    } else {
                        data_root.join(path)
                    }
                } else {
                    let primary = data_root.join("opencode.db");
                    let fallback = fallback.join("opencode.db");
                    if !primary.exists() && fallback.exists() {
                        fallback
                    } else {
                        primary
                    }
                }
            }
            _ => data_root.clone(),
        };
        let scan_path = if ((agent == "claudecode" && configured_claude.is_empty())
            || matches!(agent, "kimi" | "grok" | "pi")
            || (agent == "pi-roam" && self.read_env_path("PI_ROAM_DATA_DIR").is_none()))
            && !primary.exists()
            && fallback.exists()
        {
            fallback
        } else {
            primary
        };
        let claude_roots = if agent == "claudecode" {
            if configured_claude.is_empty() {
                Some(ClaudeRoots {
                    extra_roots: vec![self.claude_xdg_projects_dir()],
                    sibling_home: Some(self.home.clone()),
                    desktop_sessions: (self.platform == "darwin").then(|| {
                        self.home
                            .join("Library/Application Support/Claude/local-agent-mode-sessions")
                    }),
                })
            } else if !claude_extra_roots.is_empty() {
                Some(ClaudeRoots {
                    extra_roots: claude_extra_roots,
                    sibling_home: None,
                    desktop_sessions: None,
                })
            } else {
                None
            }
        } else {
            None
        };
        Some(AgentSource {
            agent: agent.into(),
            data_root,
            scan_path,
            antigravity_profiles: (agent == "antigravity-cli"
                && self.read_env_path("AGY_CONVERSATIONS_DIR").is_none())
            .then(|| {
                self.home_path("T3CODE_HOME", ".t3")
                    .join("userdata/providers/antigravity")
            }),
            claude_roots,
        })
    }
}

fn claude_projects_dir(dir: PathBuf) -> PathBuf {
    if dir.file_name() == Some(OsStr::new("projects")) {
        dir
    } else {
        dir.join("projects")
    }
}

fn claude_sibling_roots(home: &Path) -> std::io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(home) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut siblings = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let lossy = name.to_string_lossy();
        if lossy == ".claude" || !lossy.starts_with(".claude") {
            continue;
        }
        if entry.file_type()?.is_dir() {
            siblings.push(entry.path().join("projects"));
        }
    }
    siblings.sort();
    Ok(siblings)
}

pub(crate) struct ClaudeDesktopLayout {
    pub containers: Vec<PathBuf>,
    pub project_roots: Vec<PathBuf>,
}

pub(crate) fn claude_desktop_layout(desktop_root: &Path) -> std::io::Result<ClaudeDesktopLayout> {
    let mut layout = ClaudeDesktopLayout {
        containers: Vec::new(),
        project_roots: Vec::new(),
    };
    match std::fs::metadata(desktop_root) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(layout),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(layout),
        Err(error) => return Err(error),
    }
    walk_claude_desktop(desktop_root, 0, &mut layout)?;
    layout.containers.sort();
    layout.containers.dedup();
    layout.project_roots.sort();
    layout.project_roots.dedup();
    Ok(layout)
}

fn walk_claude_desktop(
    dir: &Path,
    depth: usize,
    layout: &mut ClaudeDesktopLayout,
) -> std::io::Result<()> {
    const MAX_CONTAINER_DEPTH: usize = 6;
    layout.containers.push(dir.to_owned());
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let lossy = name.to_string_lossy();
        if lossy.starts_with("local_") {
            // Avoid walking unrelated Desktop/Cowork directories (uploads, outputs, etc.) inside local_*.
            layout
                .project_roots
                .push(entry.path().join(".claude/projects"));
        } else if !lossy.starts_with('.') && depth < MAX_CONTAINER_DEPTH {
            walk_claude_desktop(&entry.path(), depth + 1, layout)?;
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeRoots {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_roots: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sibling_home: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_sessions: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct AgentSource {
    pub agent: String,
    pub data_root: PathBuf,
    pub scan_path: PathBuf,
    pub antigravity_profiles: Option<PathBuf>,
    pub claude_roots: Option<ClaudeRoots>,
}

impl AgentSource {
    pub fn is_present(&self) -> std::io::Result<bool> {
        if let Some(paths) = crate::agents::database_paths(&self.agent, &self.scan_path) {
            for path in paths {
                if path.try_exists()? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        for root in self.scan_roots()? {
            if root.try_exists()? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn scan_roots(&self) -> std::io::Result<Vec<PathBuf>> {
        let mut roots = vec![self.scan_path.clone()];
        if self.agent == "droid" {
            let projects = self.data_root.join("projects");
            if !roots.contains(&projects) {
                roots.push(projects);
            }
            return Ok(roots);
        }
        if let Some(profiles) = &self.antigravity_profiles {
            match std::fs::read_dir(profiles) {
                Ok(entries) => {
                    for entry in entries {
                        let entry = entry?;
                        if entry.file_type()?.is_dir() {
                            roots.push(entry.path().join("antigravity-acp/conversations"));
                        }
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            roots.sort();
            roots.dedup();
            return Ok(roots);
        }
        let Some(claude) = &self.claude_roots else {
            return Ok(roots);
        };
        let mut seen: HashSet<PathBuf> = roots.iter().cloned().collect();
        let mut push_unique = |path: PathBuf| {
            if seen.insert(path.clone()) {
                roots.push(path);
            }
        };
        if let Some(home) = &claude.sibling_home {
            for sibling in claude_sibling_roots(home)? {
                push_unique(sibling);
            }
        }
        for extra in &claude.extra_roots {
            push_unique(extra.clone());
        }
        if let Some(desktop) = &claude.desktop_sessions {
            for desktop_root in claude_desktop_layout(desktop)?.project_roots {
                push_unique(desktop_root);
            }
        }
        Ok(roots)
    }

    pub(crate) fn retains_missing_source(&self, path: &Path) -> std::io::Result<bool> {
        let directory = match self.agent.as_str() {
            "antigravity" | "antigravity-cli" => path.parent(),
            // Retain cached Pi Roam sessions when an instance or its workers/ dir disappears;
            // removing an individual session under an existing workers/ dir confirms deletion.
            "pi-roam" => path.parent().and_then(Path::parent),
            _ => None,
        };
        let Some(directory) = directory else {
            return Ok(false);
        };
        Ok(!directory.try_exists()?)
    }
}
