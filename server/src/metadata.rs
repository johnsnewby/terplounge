use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

use crate::error::E;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Metadata {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub url: String,
    pub license: String,
    pub audio: String,
    #[serde(default)]
    pub skip: u32,
    pub native: String,
    pub transcript: Option<String>,
    pub translations: HashMap<String, String>,
    #[serde(skip_serializing)]
    #[serde(skip_deserializing)]
    pub enclosing_directory: String,
}

impl Metadata {
    pub fn from_filename(filename: String) -> E<Self> {
        let f = std::fs::File::open(&filename)?;
        let reader = std::io::BufReader::new(f);
        let mut metadata: Self = serde_json::from_reader(reader)?;
        log::debug!("metadata::from_filename: {:?}", metadata);
        metadata.enclosing_directory = Path::parent(Path::new(&filename))
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        Ok(metadata)
    }

    pub fn from_resource_path(resource_path: &String) -> E<Self> {
        let full_path = if resource_path.starts_with('/') {
            resource_path.clone()
        } else {
            format!(
                "{}/{}",
                std::env::var("ASSETS_DIR").unwrap_or("../assets".to_string()),
                resource_path
            )
        };
        let metadata_path = format!("{}/metadata.json", full_path);
        log::debug!("Path is {}", metadata_path);
        let mut metadata = Metadata::from_filename(metadata_path)?;
        metadata.enclosing_directory = full_path;
        Ok(metadata)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> std::path::PathBuf {
        // unique per test so parallel runs don't race on the same files
        let dir = std::env::temp_dir().join(format!(
            "terplounge_metadata_test_{}_{}",
            std::process::id(),
            label
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_metadata_json(dir: &std::path::Path, json: &str) -> std::path::PathBuf {
        let path = dir.join("metadata.json");
        std::fs::write(&path, json).unwrap();
        path
    }

    #[test]
    fn parses_valid_metadata_json() {
        let dir = temp_dir("valid");
        let path = write_metadata_json(
            &dir,
            r#"{"name":"test","url":"u","license":"l","audio":"main.mp4","native":"en","translations":{"de":"de.txt"}}"#,
        );
        let m = Metadata::from_filename(path.to_str().unwrap().to_string()).unwrap();
        assert_eq!(m.name, "test");
        assert_eq!(m.url, "u");
        assert_eq!(m.license, "l");
        assert_eq!(m.audio, "main.mp4");
        assert_eq!(m.native, "en");
        assert_eq!(m.translations.get("de").unwrap(), "de.txt");
        assert_eq!(m.enclosing_directory, dir.to_str().unwrap());
        // optional fields get defaults
        assert_eq!(m.description, "");
        assert_eq!(m.skip, 0);
        assert!(m.transcript.is_none());

        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn parses_with_optional_fields() {
        let dir = temp_dir("optional");
        let path = write_metadata_json(
            &dir,
            r#"{"name":"test","description":"desc","url":"u","license":"l","audio":"a","skip":42,"native":"de","transcript":"de.txt","translations":{"en":"en.txt"}}"#,
        );
        let m = Metadata::from_filename(path.to_str().unwrap().to_string()).unwrap();
        assert_eq!(m.description, "desc");
        assert_eq!(m.skip, 42);
        assert_eq!(m.transcript.as_deref().unwrap(), "de.txt");
        assert_eq!(m.native, "de");

        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn rejects_invalid_json() {
        let dir = temp_dir("invalid");
        let path = write_metadata_json(&dir, r#"{"name":}"#);
        assert!(Metadata::from_filename(path.to_str().unwrap().to_string()).is_err());

        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn rejects_missing_file() {
        assert!(
            Metadata::from_filename(
                std::env::temp_dir()
                    .join("terplounge_does_not_exist.json")
                    .to_str()
                    .unwrap()
                    .to_string()
            )
            .is_err()
        );
    }
}
