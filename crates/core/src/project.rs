//! The project on disk.
//!
//! The file is JSON, and it starts with a version. A reader that does not know
//! the version stops and says which one it found, instead of guessing at a shape
//! it has never seen.
//!
//! # The write is not a write
//!
//! [`Document::save`] writes a temporary file next to the target and then
//! renames it. A rename is atomic on every filesystem this project runs on, so
//! a crash during a save leaves the LAST GOOD project on disk.
//!
//! **Writing straight to the target would truncate it first.** A crash one
//! millisecond later would leave a half project, and the session that produced
//! it is gone. `a_failed_write_leaves_the_last_good_project_alone` measures that.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::edl::Document;

/// The version this build writes and reads.
pub const FILE_VERSION: u32 = 1;

/// What a project file holds.
///
/// `version` is declared first, so it is the first key in the file. A person who
/// opens the file in an editor reads the version without scrolling.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct ProjectFile {
    version: u32,
    document: Document,
}

/// Only the version, for the first pass over an unknown file.
#[derive(Deserialize)]
struct VersionProbe {
    version: u32,
}

/// Why a project did not load or save.
#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    /// The file could not be read or written.
    #[error("cannot use {path}: {source}. Check the path and the permissions")]
    Io {
        /// The file the operation touched.
        path: PathBuf,
        /// What the filesystem reported.
        source: std::io::Error,
    },
    /// The file is not JSON, or it is not a project.
    #[error("{path} is not a readable project: {source}. Open it and check the JSON")]
    Malformed {
        /// The file.
        path: PathBuf,
        /// What the parser reported.
        source: serde_json::Error,
    },
    /// The file carries a version this build does not know.
    #[error(
        "{path} carries version {found}, and this build reads version {supported}. \
         Update the editor, or open the file with the build that wrote it"
    )]
    UnknownVersion {
        /// The file.
        path: PathBuf,
        /// The version the file declares.
        found: u32,
        /// The version this build knows.
        supported: u32,
    },
}

/// The temporary name that [`Document::save`] writes before it renames.
///
/// It sits next to the target, because a rename across filesystems is a copy,
/// and a copy is not atomic.
fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".tmp");
    PathBuf::from(name)
}

impl Document {
    /// Write the project to a file.
    ///
    /// The bytes go to `<path>.tmp` first, and the rename happens last.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectError`] when the file cannot be written. **The file at
    /// `path` keeps its old content when this fails.**
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), ProjectError> {
        let path = path.as_ref();
        let file = ProjectFile {
            version: FILE_VERSION,
            document: self.clone(),
        };
        let json = serde_json::to_vec_pretty(&file).map_err(|source| ProjectError::Malformed {
            path: path.to_path_buf(),
            source,
        })?;

        let temporary = temporary_path(path);
        let write = |target: &Path| -> std::io::Result<()> {
            let mut handle = fs::File::create(target)?;
            handle.write_all(&json)?;
            // The bytes must reach the disk BEFORE the rename. Without this, a
            // power cut can leave an empty file with a new name.
            handle.sync_all()
        };
        write(&temporary).map_err(|source| ProjectError::Io {
            path: temporary.clone(),
            source,
        })?;

        fs::rename(&temporary, path).map_err(|source| {
            // Leave no rubbish behind when the rename is the part that failed.
            let _ = fs::remove_file(&temporary);
            ProjectError::Io {
                path: path.to_path_buf(),
                source,
            }
        })
    }

    /// Read a project from a file.
    ///
    /// The caller clears its [`crate::UndoStack`] after this. A history that
    /// refers to another project undoes into nothing.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectError`] when the file is missing, is not JSON, or
    /// carries a version this build does not know.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ProjectError> {
        let path = path.as_ref();
        let text = fs::read_to_string(path).map_err(|source| ProjectError::Io {
            path: path.to_path_buf(),
            source,
        })?;

        // Read the version before the rest. A file from a later build must
        // report its version, not a confusing error about a missing field.
        let probe: VersionProbe =
            serde_json::from_str(&text).map_err(|source| ProjectError::Malformed {
                path: path.to_path_buf(),
                source,
            })?;
        if probe.version != FILE_VERSION {
            return Err(ProjectError::UnknownVersion {
                path: path.to_path_buf(),
                found: probe.version,
                supported: FILE_VERSION,
            });
        }

        let file: ProjectFile =
            serde_json::from_str(&text).map_err(|source| ProjectError::Malformed {
                path: path.to_path_buf(),
                source,
            })?;
        Ok(file.document)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::Cmd;
    use crate::edl::TrackKind;
    use crate::time::{Rational, Ticks};
    use std::path::PathBuf as StdPathBuf;

    fn scratch(name: &str) -> StdPathBuf {
        let dir = std::env::temp_dir().join("vedit-project-tests");
        fs::create_dir_all(&dir).expect("the scratch directory must exist");
        dir.join(name)
    }

    fn a_project_with_three_clips() -> Document {
        let mut doc = Document::new(Rational::FPS_29_97);
        doc.apply(Cmd::AddTrack {
            name: "V1".to_owned(),
            kind: TrackKind::Video,
        })
        .expect("the track must be added");
        let track = doc.tracks()[0].id();
        for index in 0..3 {
            doc.apply(Cmd::AddClip {
                track,
                source: StdPathBuf::from(format!("footage/take-{index:02}.mp4")),
                at: Ticks::from_secs(index * 5),
                source_in: Ticks::ZERO,
                source_out: Ticks::from_secs(4),
            })
            .expect("the clip must be added");
        }
        doc
    }

    #[test]
    fn a_project_with_three_clips_survives_a_round_trip() {
        let path = scratch("round-trip.vedit.json");
        let doc = a_project_with_three_clips();
        doc.save(&path).expect("the save must run");

        let back = Document::load(&path).expect("the load must run");
        assert_eq!(back, doc, "the round trip changed the project");
        assert_eq!(back.clip_count(), 3);
        fs::remove_file(&path).ok();
    }

    #[test]
    fn the_version_is_the_first_key_of_the_file() {
        let path = scratch("version-first.vedit.json");
        a_project_with_three_clips()
            .save(&path)
            .expect("the save must run");
        let text = fs::read_to_string(&path).expect("the file must be readable");

        let first_key = text
            .lines()
            .nth(1)
            .map(str::trim)
            .expect("the file must have a second line");
        assert!(
            first_key.starts_with("\"version\""),
            "the version must be the first key, and the file starts with: {first_key}"
        );
        fs::remove_file(&path).ok();
    }

    #[test]
    fn a_file_from_another_build_reports_the_version_it_found() {
        let path = scratch("from-the-future.vedit.json");
        fs::write(&path, r#"{"version":999,"document":{"nonsense":true}}"#)
            .expect("the file must be written");

        let error = Document::load(&path).expect_err("an unknown version must fail");
        match error {
            ProjectError::UnknownVersion {
                found, supported, ..
            } => {
                assert_eq!(found, 999);
                assert_eq!(supported, FILE_VERSION);
            }
            other => panic!("the wrong error came back: {other}"),
        }
        // The message names the number, because a caller reports the message.
        let message = Document::load(&path)
            .expect_err("an unknown version must fail")
            .to_string();
        assert!(message.contains("999"), "the message hides the version");
        fs::remove_file(&path).ok();
    }

    #[test]
    fn a_file_that_is_not_a_project_reports_where_and_why() {
        let path = scratch("not-a-project.vedit.json");
        fs::write(&path, "this is not JSON at all").expect("the file must be written");
        let error = Document::load(&path).expect_err("garbage must fail");
        assert!(matches!(error, ProjectError::Malformed { .. }));
        assert!(
            error.to_string().contains("not-a-project"),
            "the message must name the file"
        );

        let missing = scratch("no-such-file.vedit.json");
        fs::remove_file(&missing).ok();
        let error = Document::load(&missing).expect_err("a missing file must fail");
        assert!(matches!(error, ProjectError::Io { .. }));
        fs::remove_file(&path).ok();
    }

    /// 🔴 The reason the save writes a temporary file first.
    ///
    /// A directory at the temporary path makes the write fail. If `save` wrote
    /// straight to the target, the target would already be truncated by then,
    /// and the last good project would be gone.
    #[test]
    fn a_failed_write_leaves_the_last_good_project_alone() {
        let path = scratch("survivor.vedit.json");
        let good = a_project_with_three_clips();
        good.save(&path).expect("the first save must run");
        let bytes_before = fs::read(&path).expect("the file must be readable");

        // Block the temporary path with a directory.
        let blocker = temporary_path(&path);
        fs::remove_file(&blocker).ok();
        fs::create_dir_all(&blocker).expect("the blocker must exist");

        let mut changed = good.clone();
        changed
            .apply(Cmd::AddTrack {
                name: "A1".to_owned(),
                kind: TrackKind::Audio,
            })
            .expect("the track must be added");
        let error = changed.save(&path).expect_err("the save must fail");
        assert!(matches!(error, ProjectError::Io { .. }));

        assert_eq!(
            fs::read(&path).expect("the file must still be there"),
            bytes_before,
            "a failed save destroyed the last good project"
        );
        let reloaded = Document::load(&path).expect("the old project must still load");
        assert_eq!(reloaded, good);

        fs::remove_dir_all(&blocker).ok();
        fs::remove_file(&path).ok();
    }

    #[test]
    fn a_successful_save_leaves_no_temporary_file() {
        let path = scratch("no-rubbish.vedit.json");
        a_project_with_three_clips()
            .save(&path)
            .expect("the save must run");
        assert!(
            !temporary_path(&path).exists(),
            "the temporary file stayed behind"
        );
        fs::remove_file(&path).ok();
    }

    #[test]
    fn a_source_path_is_stored_exactly_as_it_was_given() {
        let path = scratch("relative-paths.vedit.json");
        let doc = a_project_with_three_clips();
        doc.save(&path).expect("the save must run");
        let text = fs::read_to_string(&path).expect("the file must be readable");

        assert!(
            text.contains("footage/take-00.mp4"),
            "the path was rewritten. A project must move with its folder"
        );
        assert!(
            !text.contains(&std::env::temp_dir().display().to_string()),
            "the save resolved a path against the current directory"
        );
        fs::remove_file(&path).ok();
    }

    /// 🔴 The `Done when` of TASK-0501: a crop survives a real file.
    ///
    /// The in-memory round trip is not this test. A crop is four `f32`, and JSON
    /// writes them as decimal text: the file is where a value can come back as a
    /// number that is nearly the one that went in.
    #[test]
    fn a_crop_survives_a_save_and_a_load_field_by_field() {
        use crate::cmd::Cmd;
        use crate::edl::{Aspect, Crop};

        let path = scratch("crop.vedit.json");
        let mut doc = a_project_with_three_clips();
        let id = doc.tracks()[0].clips()[0].id();
        let shared = Crop::new(0.1, 0.2, 0.5, 0.7).expect("a valid crop");
        let tall = Crop::new(0.3, 0.0, 0.4, 1.0).expect("a valid crop");
        doc.apply(Cmd::SetCrop {
            clip: id,
            aspect: None,
            crop: Some(shared),
        })
        .expect("the shared crop must be set");
        doc.apply(Cmd::SetCrop {
            clip: id,
            aspect: Some(Aspect::Portrait),
            crop: Some(tall),
        })
        .expect("the override must be set");

        doc.save(&path).expect("the save must run");
        let back = Document::load(&path).expect("the load must run");

        let (_, clip) = back.clip(id).expect("the clip must survive");
        assert_eq!(clip.crop().x(), shared.x());
        assert_eq!(clip.crop().y(), shared.y());
        assert_eq!(clip.crop().width(), shared.width());
        assert_eq!(clip.crop().height(), shared.height());
        assert_eq!(clip.crop_override_for(Aspect::Portrait), Some(tall));
        assert_eq!(
            clip.crop_override_for(Aspect::Landscape),
            None,
            "an aspect that was never set came back with an override"
        );
        assert_eq!(back, doc, "the project changed across the file");

        // A clip that was never cropped must still read as the whole frame.
        let untouched = back.tracks()[0].clips()[1].id();
        assert_eq!(
            back.clip(untouched).expect("the clip").1.crop(),
            Crop::WHOLE
        );
        fs::remove_file(&path).ok();
    }
}
