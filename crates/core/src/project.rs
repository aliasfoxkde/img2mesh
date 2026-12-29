//! Project persistence: content hashing, manifest serialization and a bounded
//! ZIP project archive with path-traversal and size protections.
//!
//! The archive layout is:
//!
//! ```text
//! manifest.json          ProjectManifest (schema-validated JSON)
//! captures/<id>/<file>   Original capture bytes, stored verbatim
//! artifacts/<path>       Derived artifact files referenced by the manifest
//! ```
//!
//! Archive reading is bounded: entry counts, per-entry and total uncompressed
//! sizes, and decompression ratios are capped before any bytes are buffered.

use std::collections::BTreeMap;
use std::io::{Read, Write};

use sha2::{Digest, Sha256};
use zip::ZipArchive;
use zip::write::SimpleFileOptions;

use crate::{ProjectManifest, ProjectValidationError};

/// Maximum number of entries accepted from an untrusted archive.
pub const MAX_ARCHIVE_ENTRIES: usize = 4096;
/// Maximum uncompressed size of a single archive entry (64 MiB).
pub const MAX_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum total uncompressed size of an archive (512 MiB).
pub const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum decompression ratio before the archive is rejected (100:1).
pub const MAX_COMPRESSION_RATIO: u64 = 100;

/// Errors produced while building, reading or validating a project archive.
#[derive(Debug, thiserror::Error)]
pub enum ProjectArchiveError {
    #[error("archive contains {0} entries; limit is {MAX_ARCHIVE_ENTRIES}")]
    TooManyEntries(usize),
    #[error(
        "archive entry {entry_path:?} declares {declared} uncompressed bytes; limit is {MAX_ENTRY_BYTES}"
    )]
    EntryTooLarge { entry_path: String, declared: u64 },
    #[error("archive uncompressed total exceeds {MAX_TOTAL_BYTES} bytes")]
    TotalTooLarge,
    #[error(
        "archive entry {entry_path:?} compresses at ratio {ratio}:1; limit is {MAX_COMPRESSION_RATIO}:1"
    )]
    CompressionRatioExceeded { entry_path: String, ratio: u64 },
    #[error("archive entry {0:?} is not a regular file")]
    NotRegularFile(String),
    #[error("archive is missing manifest.json")]
    MissingManifest,
    #[error("archive manifest is not valid UTF-8 JSON")]
    InvalidManifestJson,
    #[error("archive manifest failed validation: {0}")]
    ManifestValidation(#[from] ProjectValidationError),
    #[error("archive entry {0:?} has an unsafe relative path")]
    UnsafeEntryPath(String),
    #[error("archive references capture {0:?} with no stored file")]
    MissingCaptureFile(String),
    #[error("archive references artifact {0:?} with no stored file")]
    MissingArtifactFile(String),
    #[error("archive contains unexpected entry {0:?}")]
    UnexpectedEntry(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
}

/// Compute the algorithm-qualified content hash used by capture records.
pub fn content_hash(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("sha256:{:x}", hasher.finalize())
}

/// Serialize a manifest to deterministic, pretty-printed JSON.
pub fn manifest_to_json(manifest: &ProjectManifest) -> Result<String, std::io::Error> {
    let mut json = serde_json::to_string_pretty(manifest)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    json.push('\n');
    Ok(json)
}

/// Parse and validate a manifest from JSON text.
pub fn manifest_from_json(json: &str) -> Result<ProjectManifest, ProjectArchiveError> {
    let manifest: ProjectManifest =
        serde_json::from_str(json).map_err(|_| ProjectArchiveError::InvalidManifestJson)?;
    manifest.validate()?;
    Ok(manifest)
}

/// One file to include in a project archive.
pub struct ArchiveFile<'a> {
    /// Archive-relative path, e.g. `captures/<id>/photo.jpg`.
    pub path: &'a str,
    pub bytes: &'a [u8],
}

/// Build a deterministic ZIP project archive from a manifest and its files.
///
/// Every capture and artifact referenced by the manifest must have a matching
/// file, and no extra files may be present. Paths are validated with the same
/// rules as manifest artifact paths.
pub fn build_project_archive(
    manifest: &ProjectManifest,
    files: &[ArchiveFile<'_>],
) -> Result<Vec<u8>, ProjectArchiveError> {
    manifest.validate()?;

    let mut by_path: BTreeMap<&str, &[u8]> = BTreeMap::new();
    for file in files {
        validate_archive_path(file.path)?;
        if file.bytes.len() as u64 > MAX_ENTRY_BYTES {
            return Err(ProjectArchiveError::EntryTooLarge {
                entry_path: file.path.to_string(),
                declared: file.bytes.len() as u64,
            });
        }
        if by_path.insert(file.path, file.bytes).is_some() {
            return Err(ProjectArchiveError::UnexpectedEntry(file.path.to_string()));
        }
    }

    let mut expected: Vec<String> = vec![MANIFEST_PATH.to_string()];
    for capture in &manifest.captures {
        expected.push(format!("captures/{}/{}", capture.id, capture.file_name));
    }
    for artifact in &manifest.artifacts {
        expected.push(format!("artifacts/{}", artifact.relative_path));
    }
    for path in expected.iter().skip(1) {
        if !by_path.contains_key(path.as_str()) {
            return Err(if path.starts_with("captures/") {
                ProjectArchiveError::MissingCaptureFile(
                    path.rsplit_once('/')
                        .and_then(|(prefix, _)| prefix.rsplit_once('/'))
                        .map(|(_, id)| id.to_string())
                        .unwrap_or_else(|| path.clone()),
                )
            } else {
                ProjectArchiveError::MissingArtifactFile(path.clone())
            });
        }
    }
    for path in by_path.keys() {
        if !expected.iter().any(|candidate| candidate == path) {
            return Err(ProjectArchiveError::UnexpectedEntry((*path).to_string()));
        }
    }

    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        writer.start_file(MANIFEST_PATH, options)?;
        writer.write_all(manifest_to_json(manifest)?.as_bytes())?;
        for path in &expected[1..] {
            writer.start_file(path.as_str(), options)?;
            writer.write_all(by_path[path.as_str()])?;
        }
        writer.finish()?;
    }
    Ok(cursor.into_inner())
}

const MANIFEST_PATH: &str = "manifest.json";

/// A manifest plus its stored files, read from a project archive.
#[derive(Debug)]
pub struct ProjectArchive {
    pub manifest: ProjectManifest,
    /// Capture bytes keyed by capture ID.
    pub captures: BTreeMap<String, Vec<u8>>,
    /// Artifact bytes keyed by manifest `relative_path`.
    pub artifacts: BTreeMap<String, Vec<u8>>,
}

/// Read and validate a project archive from in-memory bytes.
pub fn read_project_archive(bytes: &[u8]) -> Result<ProjectArchive, ProjectArchiveError> {
    let mut archive = ZipArchive::new(std::io::Cursor::new(bytes))?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(ProjectArchiveError::TooManyEntries(archive.len()));
    }

    let mut manifest_json: Option<Vec<u8>> = None;
    let mut captures: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut artifacts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut total: u64 = 0;

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let path = entry.name()?.into_owned();
        validate_archive_path(&path)?;
        if !entry.is_file() {
            return Err(ProjectArchiveError::NotRegularFile(path));
        }
        let declared = entry.size();
        if declared > MAX_ENTRY_BYTES {
            return Err(ProjectArchiveError::EntryTooLarge {
                entry_path: path.clone(),
                declared,
            });
        }
        let mut buffer = Vec::with_capacity(declared as usize);
        entry
            .by_ref()
            .take(MAX_ENTRY_BYTES + 1)
            .read_to_end(&mut buffer)?;
        if buffer.len() as u64 > MAX_ENTRY_BYTES {
            return Err(ProjectArchiveError::EntryTooLarge {
                entry_path: path.clone(),
                declared: buffer.len() as u64,
            });
        }
        if declared > 0 {
            let ratio = buffer.len() as u64 / declared.max(1);
            if ratio > MAX_COMPRESSION_RATIO {
                return Err(ProjectArchiveError::CompressionRatioExceeded {
                    entry_path: path.clone(),
                    ratio,
                });
            }
        }
        total += buffer.len() as u64;
        if total > MAX_TOTAL_BYTES {
            return Err(ProjectArchiveError::TotalTooLarge);
        }

        if path == MANIFEST_PATH {
            manifest_json = Some(buffer);
            continue;
        }
        if let Some(rest) = path.strip_prefix("captures/") {
            let Some((capture_id, file_name)) = rest.rsplit_once('/') else {
                return Err(ProjectArchiveError::UnexpectedEntry(path));
            };
            if capture_id.is_empty() || file_name.is_empty() {
                return Err(ProjectArchiveError::UnexpectedEntry(path));
            }
            if captures.contains_key(capture_id) {
                return Err(ProjectArchiveError::UnexpectedEntry(path));
            }
            captures.insert(capture_id.to_string(), buffer);
            continue;
        }
        if let Some(rest) = path.strip_prefix("artifacts/") {
            if rest.is_empty() {
                return Err(ProjectArchiveError::UnexpectedEntry(path));
            }
            if artifacts.contains_key(rest) {
                return Err(ProjectArchiveError::UnexpectedEntry(path));
            }
            artifacts.insert(rest.to_string(), buffer);
            continue;
        }
        return Err(ProjectArchiveError::UnexpectedEntry(path));
    }

    let Some(manifest_json) = manifest_json else {
        return Err(ProjectArchiveError::MissingManifest);
    };
    let manifest = manifest_from_json(
        std::str::from_utf8(&manifest_json)
            .map_err(|_| ProjectArchiveError::InvalidManifestJson)?,
    )?;

    for capture in &manifest.captures {
        if !captures.contains_key(&capture.id) {
            return Err(ProjectArchiveError::MissingCaptureFile(capture.id.clone()));
        }
    }
    for artifact in &manifest.artifacts {
        if !artifacts.contains_key(&artifact.relative_path) {
            return Err(ProjectArchiveError::MissingArtifactFile(
                artifact.relative_path.clone(),
            ));
        }
    }
    for capture_id in captures.keys() {
        if !manifest
            .captures
            .iter()
            .any(|capture| &capture.id == capture_id)
        {
            return Err(ProjectArchiveError::UnexpectedEntry(format!(
                "captures/{capture_id}"
            )));
        }
    }
    for artifact_path in artifacts.keys() {
        if !manifest
            .artifacts
            .iter()
            .any(|artifact| &artifact.relative_path == artifact_path)
        {
            return Err(ProjectArchiveError::UnexpectedEntry(format!(
                "artifacts/{artifact_path}"
            )));
        }
    }

    Ok(ProjectArchive {
        manifest,
        captures,
        artifacts,
    })
}

/// Validate an archive-relative path with the same rules as manifest paths.
fn validate_archive_path(path: &str) -> Result<(), ProjectArchiveError> {
    let unsafe_path = path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
        || path.chars().any(char::is_control)
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..");
    if unsafe_path {
        return Err(ProjectArchiveError::UnsafeEntryPath(path.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ArtifactKind, ArtifactRecord, CaptureAsset, GeometryOrigin, ProjectManifest};

    fn sample_manifest() -> ProjectManifest {
        let mut manifest = ProjectManifest::new("project-1", "Archive test", "unix:1");
        manifest.captures.push(CaptureAsset {
            id: "capture-1".into(),
            file_name: "photo.jpg".into(),
            media_type: "image/jpeg".into(),
            size_bytes: 4,
            content_hash: Some(content_hash(b"JPEG")),
        });
        manifest.artifacts.push(ArtifactRecord {
            id: "artifact-1".into(),
            name: "relief".into(),
            kind: ArtifactKind::Mesh,
            format: "obj".into(),
            relative_path: "relief/obj.obj".into(),
            origin: GeometryOrigin::Derived,
            source_refs: vec!["capture-1".into()],
            producer: None,
            details: None,
        });
        manifest
    }

    fn sample_files() -> Vec<(&'static str, &'static [u8])> {
        vec![
            ("captures/capture-1/photo.jpg", b"JPEG"),
            ("artifacts/relief/obj.obj", b"# obj\n"),
        ]
    }

    fn build_sample() -> Vec<u8> {
        let manifest = sample_manifest();
        let files: Vec<ArchiveFile<'_>> = sample_files()
            .into_iter()
            .map(|(path, bytes)| ArchiveFile { path, bytes })
            .collect();
        build_project_archive(&manifest, &files).expect("archive builds")
    }

    #[test]
    fn content_hash_is_algorithm_qualified() {
        // Known SHA-256 of b"JPEG".
        assert_eq!(
            content_hash(b"JPEG"),
            "sha256:f4dc1c96a30fbdeb2a15cb6d4229469fff36c0266dc0c346599093c24d4c0a01"
        );
    }

    #[test]
    fn round_trip_preserves_manifest_and_bytes() {
        let archive = read_project_archive(&build_sample()).expect("archive reads");
        assert_eq!(archive.manifest, sample_manifest());
        assert_eq!(
            archive.captures.get("capture-1").map(Vec::as_slice),
            Some(&b"JPEG"[..])
        );
        assert_eq!(
            archive.artifacts.get("relief/obj.obj").map(Vec::as_slice),
            Some(&b"# obj\n"[..])
        );
    }

    #[test]
    fn build_is_deterministic() {
        assert_eq!(build_sample(), build_sample());
    }

    #[test]
    fn rejects_missing_capture_file() {
        let manifest = sample_manifest();
        let files = vec![ArchiveFile {
            path: "artifacts/relief/obj.obj",
            bytes: b"# obj\n",
        }];
        assert!(matches!(
            build_project_archive(&manifest, &files),
            Err(ProjectArchiveError::MissingCaptureFile(_))
        ));
    }

    #[test]
    fn rejects_unexpected_entry() {
        let manifest = sample_manifest();
        let mut files: Vec<ArchiveFile<'_>> = sample_files()
            .into_iter()
            .map(|(path, bytes)| ArchiveFile { path, bytes })
            .collect();
        files.push(ArchiveFile {
            path: "captures/capture-1/extra.txt",
            bytes: b"x",
        });
        assert!(matches!(
            build_project_archive(&manifest, &files),
            Err(ProjectArchiveError::UnexpectedEntry(_))
        ));
    }

    #[test]
    fn rejects_traversal_in_archive_paths() {
        let manifest = sample_manifest();
        let files = vec![
            ArchiveFile {
                path: "captures/capture-1/photo.jpg",
                bytes: b"JPEG",
            },
            ArchiveFile {
                path: "../escape.obj",
                bytes: b"x",
            },
        ];
        assert!(matches!(
            build_project_archive(&manifest, &files),
            Err(ProjectArchiveError::UnsafeEntryPath(_))
        ));
    }

    #[test]
    fn rejects_archive_without_manifest() {
        // An archive with capture files but no manifest.json.
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            let options =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            writer
                .start_file("captures/capture-1/photo.jpg", options)
                .unwrap();
            writer.write_all(b"JPEG").unwrap();
            writer.finish().unwrap();
        }
        assert!(matches!(
            read_project_archive(&cursor.into_inner()),
            Err(ProjectArchiveError::MissingManifest)
        ));
    }

    #[test]
    fn rejects_manifest_with_unsafe_artifact_path() {
        let mut manifest = sample_manifest();
        manifest.artifacts[0].relative_path = "../escape.obj".into();
        let files: Vec<ArchiveFile<'_>> = vec![
            ArchiveFile {
                path: "captures/capture-1/photo.jpg",
                bytes: b"JPEG",
            },
            ArchiveFile {
                path: "artifacts/relief/obj.obj",
                bytes: b"# obj\n",
            },
        ];
        assert!(matches!(
            build_project_archive(&manifest, &files),
            Err(ProjectArchiveError::ManifestValidation(
                crate::ProjectValidationError::UnsafeArtifactPath(_),
            ))
        ));
    }

    #[test]
    fn rejects_invalid_manifest_json() {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            let options =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            writer.start_file(MANIFEST_PATH, options).unwrap();
            writer.write_all(b"{ not json").unwrap();
            writer.finish().unwrap();
        }
        assert!(matches!(
            read_project_archive(&cursor.into_inner()),
            Err(ProjectArchiveError::InvalidManifestJson)
        ));
    }

    #[test]
    fn rejects_capture_file_not_referenced_by_manifest() {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            let options =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            writer.start_file(MANIFEST_PATH, options).unwrap();
            writer
                .write_all(manifest_to_json(&sample_manifest()).unwrap().as_bytes())
                .unwrap();
            writer
                .start_file("captures/capture-1/photo.jpg", options)
                .unwrap();
            writer.write_all(b"JPEG").unwrap();
            writer
                .start_file("captures/capture-9/orphan.jpg", options)
                .unwrap();
            writer.write_all(b"x").unwrap();
            writer
                .start_file("artifacts/relief/obj.obj", options)
                .unwrap();
            writer.write_all(b"# obj\n").unwrap();
            writer.finish().unwrap();
        }
        assert!(matches!(
            read_project_archive(&cursor.into_inner()),
            Err(ProjectArchiveError::UnexpectedEntry(_))
        ));
    }
}
