use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use tally_core::AppConfig;
use thiserror::Error;

/// Errors raised while loading or persisting application configuration.
#[derive(Debug, Error)]
pub enum StorageError {
    #[error("failed to access config file {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to parse config JSON at {path}: {source}")]
    Deserialize {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("failed to serialize config JSON: {0}")]
    Serialize(#[from] serde_json::Error),
}

/// Resolves the default OS config path (`%APPDATA%\TallyChat\config.json` on Windows).
pub fn default_config_path() -> PathBuf {
    ProjectDirs::from("dev", "tallychat", "TallyChat")
        .map(|dirs| dirs.config_dir().join("config.json"))
        .unwrap_or_else(|| PathBuf::from("tallychat-config.json"))
}

/// Loads config from disk, returning `AppConfig::default()` when the file does not exist yet.
pub fn load_config(path: &Path) -> Result<AppConfig, StorageError> {
    if !path.exists() {
        return Ok(AppConfig::default());
    }
    let raw = std::fs::read_to_string(path).map_err(|source| StorageError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str(&raw).map_err(|source| StorageError::Deserialize {
        path: path.to_path_buf(),
        source,
    })
}

/// Atomically writes config JSON by creating a sibling temp file before renaming.
pub fn save_config(path: &Path, config: &AppConfig) -> Result<(), StorageError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|source| StorageError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let serialized = serde_json::to_string_pretty(config)?;
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, serialized).map_err(|source| StorageError::Io {
        path: tmp_path.clone(),
        source,
    })?;
    std::fs::rename(&tmp_path, path).map_err(|source| StorageError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tally_core::OverlayTheme;

    #[test]
    fn save_and_load_config_round_trip() {
        let dir = std::env::temp_dir().join(format!("tallychat-test-{}", uuid::Uuid::new_v4()));
        let file = dir.join("config.json");
        let mut cfg = AppConfig::default();
        cfg.overlay.theme = OverlayTheme::CleanPaper;
        cfg.filters.hide_commands = true;

        save_config(&file, &cfg).expect("save");
        let loaded = load_config(&file).expect("load");
        assert_eq!(loaded, cfg);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
