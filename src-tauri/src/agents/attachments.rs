//! Pictures and files the person gives an agent along with a task. The agent gets copies, which
//! are deleted when its session ends, so nothing of them stays with Crewisle.

use std::{
    collections::HashMap,
    ffi::{c_char, CString},
    fs::{self, DirBuilder},
    os::unix::{ffi::OsStrExt, fs::DirBuilderExt},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
use serde::Serialize;
use uuid::Uuid;

use crate::error::{AppError, AppResult};

const MAX_SIZE: u64 = 200 * 1024 * 1024;
const MAX_FILES: usize = 20;
/// In pixels, for a display that draws two for each point.
const PREVIEW_SIDE: i32 = 112;

// Defined in macos-overlay/Pictures.swift.
extern "C" {
    fn crewisle_picture_prepare(path: *const c_char, target: *const c_char) -> i32;
    fn crewisle_picture_preview(path: *const c_char, target: *const c_char, side: i32) -> bool;
}

/// A file that waits to be sent, as the window shows it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    id: String,
    name: String,
    size: u64,
    /// A small picture of it as a data URL, if it is one.
    preview: Option<String>,
}

impl Attachment {
    pub fn id(&self) -> String {
        self.id.clone()
    }
}

struct Held {
    path: PathBuf,
    /// Where it was taken from. Something pasted comes from nowhere.
    original: Option<PathBuf>,
}

pub struct Attachments {
    root: PathBuf,
    held: Mutex<HashMap<String, Held>>,
}

impl Attachments {
    pub fn new(root: PathBuf) -> Self {
        Self { root, held: Mutex::default() }
    }

    /// Deletes everything. Used when the app opens, after a run that was cut off.
    pub fn clear(&self) -> AppResult<()> {
        delete(&self.root)
    }

    /// Where an agent finds what was sent to it.
    pub fn folder(&self, agent_id: &str) -> PathBuf {
        self.root.join(agent_id)
    }

    pub fn clear_for(&self, agent_id: &str) -> AppResult<()> {
        delete(&self.folder(agent_id))
    }

    /// Takes a copy at once, because a screenshot that is dragged in is gone a moment later.
    pub fn hold(&self, source: &Path) -> AppResult<Attachment> {
        self.copy(source, Some(source.to_owned()))
    }

    /// The same for something pasted, which is in no file yet.
    pub fn hold_pasted(&self, name: &str, data: &str) -> AppResult<Attachment> {
        let bytes = STANDARD.decode(data).map_err(|_| AppError::Invalid("What was pasted could not be read".into()))?;
        let folder = self.new_folder()?;
        let source = folder.join(safe(name));
        let copied = fs::write(&source, bytes).map_err(AppError::from).and_then(|()| self.copy(&source, None));
        let _ = delete(&folder);
        copied
    }

    fn copy(&self, source: &Path, original: Option<PathBuf>) -> AppResult<Attachment> {
        let shown = source.file_name().unwrap_or_default().to_string_lossy();
        let about = fs::metadata(source).map_err(|_| AppError::Invalid(format!("“{shown}” could not be read")))?;
        if about.is_dir() {
            return Err(AppError::Invalid(format!("“{shown}” is a folder. Attach the files in it instead.")));
        }
        if about.len() > MAX_SIZE {
            return Err(AppError::Invalid(format!("“{shown}” is larger than 200 MB")));
        }
        let folder = self.new_folder()?;
        let copied = copy_into(&folder, source, &safe(&shown));
        let (path, size) = match copied.and_then(|path| Ok((fs::metadata(&path)?.len(), path))) {
            Ok((size, path)) => (path, size),
            Err(error) => {
                let _ = delete(&folder);
                return Err(AppError::Invalid(format!("“{shown}” could not be attached: {error}")));
            }
        };
        let id = Uuid::new_v4().to_string();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let attachment = Attachment { id: id.clone(), name, size, preview: preview(&path, &folder) };
        self.held().insert(id, Held { path, original });
        Ok(attachment)
    }

    /// Lets go of files that are not to be sent, or have been.
    pub fn release(&self, ids: &[String]) {
        for id in ids {
            let Some(held) = self.held().remove(id) else { continue };
            if let Some(folder) = held.path.parent() {
                let _ = delete(folder);
            }
        }
    }

    /// Puts the files where the agent may read them, and returns where that is. One from the
    /// folder it works in stays there, since the agent is to work on the file itself.
    pub fn give(&self, ids: &[String], agent_id: &str, works_in: &Path) -> AppResult<Vec<PathBuf>> {
        if ids.len() > MAX_FILES {
            return Err(AppError::Invalid(format!("A task can have at most {MAX_FILES} files")));
        }
        let held = self.held();
        let works_in = works_in.canonicalize()?;
        ids.iter()
            .map(|id| {
                let gone = || AppError::Invalid("An attached file is no longer there. Attach it again.".into());
                let file = held.get(id).ok_or_else(gone)?;
                let original = file.original.as_ref().and_then(|path| path.canonicalize().ok());
                let is_own = |path: &PathBuf| {
                    path.starts_with(&works_in) && !path.to_string_lossy().contains(['"', '\n'])
                };
                if let Some(path) = original.filter(is_own) {
                    return Ok(path);
                }
                let folder = self.folder(agent_id);
                private_folder(&folder)?;
                let target = free(&folder, &file.path);
                fs::copy(&file.path, &target)?;
                Ok(target)
            })
            .collect()
    }

    /// What the agent has to know about the files that a prompt names, if it names any.
    pub fn note(&self, agent_id: &str, prompt: &str) -> Option<String> {
        let folder = self.folder(agent_id);
        let folder = folder.to_string_lossy();
        prompt.contains(&*folder).then(|| {
            format!(
                "The person attached the files in {folder} that this message names. Read each of them first, unless \
                 its content is already here. They are copies that are deleted when this session ends, so what is \
                 worth keeping has to be saved elsewhere."
            )
        })
    }

    fn held(&self) -> MutexGuard<'_, HashMap<String, Held>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn new_folder(&self) -> AppResult<PathBuf> {
        let folder = self.root.join("waiting").join(Uuid::new_v4().to_string());
        private_folder(&folder)?;
        Ok(folder)
    }
}

/// How a file is named in a prompt.
pub fn mention(path: &Path) -> String {
    format!("@\"{}\"", path.display())
}

/// A task with the files that go with it. They come first: a name at the end would open the
/// tool's list of files, which Return then answers instead of sending.
pub fn instruction(task: &str, files: &[PathBuf]) -> String {
    if files.is_empty() {
        return task.into();
    }
    let names: Vec<_> = files.iter().map(|path| mention(path)).collect();
    format!("{}\n\n{task}", names.join(" "))
}

/// Codex takes in pictures by themselves, so it is not told their names.
pub fn without_pictures(files: &[PathBuf]) -> Vec<PathBuf> {
    files.iter().filter(|file| !is_picture(file)).cloned().collect()
}

/// The person's own words in a prompt that is reported: without the files put before them,
/// without the marks Claude Code sets around a long paste, and without those for the pictures.
pub fn words(prompt: &str) -> String {
    static MARKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"</?pasted_content[^>]*>").unwrap());
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^(?:\[Image #\d+\]\s*)*(?:(?:@"[^"\n]+" ?)+\n\n)?"#).unwrap());
    static COPIES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("@\"[^\"\n]*/attachments/[0-9a-f-]{36}/([^\"\n]+)\"").unwrap());
    let text = MARKS.replace_all(prompt, "");
    let own = BEFORE.replace(text.trim(), "");
    // Files alone are a task too.
    let text = if own.trim().is_empty() { text } else { own };
    COPIES.replace_all(&text, "$1").trim().to_owned()
}

/// Both tools turn the bare path of one of these into the picture itself when it is pasted.
pub fn is_picture(path: &Path) -> bool {
    let kind = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    matches!(&*kind, "png" | "jpg" | "jpeg" | "gif" | "webp")
}

/// Copies a file, or makes a picture of it that a model can read.
fn copy_into(folder: &Path, source: &Path, name: &str) -> AppResult<PathBuf> {
    let same = folder.join(name);
    let picture = same.with_extension("jpg");
    if let (Ok(from), Ok(to)) = (c_path(source), c_path(&picture)) {
        // SAFETY: both are paths that end in a zero byte and live until the call returns.
        match unsafe { crewisle_picture_prepare(from.as_ptr(), to.as_ptr()) } {
            2 => return Ok(picture),
            3 => return Err(AppError::Invalid("the picture is damaged".into())),
            _ => {}
        }
    }
    fs::copy(source, &same)?;
    Ok(same)
}

fn preview(path: &Path, folder: &Path) -> Option<String> {
    let target = folder.join(".preview.png");
    let (from, to) = (c_path(path).ok()?, c_path(&target).ok()?);
    // SAFETY: as above.
    let made = unsafe { crewisle_picture_preview(from.as_ptr(), to.as_ptr(), PREVIEW_SIDE) };
    let bytes = made.then(|| fs::read(&target).ok()).flatten()?;
    let _ = fs::remove_file(&target);
    Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

fn c_path(path: &Path) -> Result<CString, std::ffi::NulError> {
    CString::new(path.as_os_str().as_bytes())
}

/// A file name that can stand between quotes in a prompt.
fn safe(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_control() || matches!(c, '"' | '/') { '-' } else { c }).collect();
    if name.trim_matches(['.', ' ']).is_empty() { "file".into() } else { name }
}

/// The file's own name in `folder`, or one with a number if that is taken.
fn free(folder: &Path, file: &Path) -> PathBuf {
    let text = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, kind) = (text(file.file_stem()), text(file.extension()));
    let dot = if kind.is_empty() { "" } else { "." };
    let mut path = folder.join(text(file.file_name()));
    let mut number = 1;
    while path.exists() {
        number += 1;
        path = folder.join(format!("{stem} {number}{dot}{kind}"));
    }
    path
}

fn private_folder(folder: &Path) -> std::io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

fn delete(folder: &Path) -> AppResult<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
pub mod tests {
    use std::process::Command;

    use super::*;

    /// Makes a picture with the system's own tools.
    pub fn picture(path: &Path, width: u32, height: u32) {
        let bytes: Vec<u8> = (0..width * height * 3).map(|byte| (byte % 251) as u8).collect();
        let plain = path.with_extension("ppm");
        fs::write(&plain, [format!("P6 {width} {height} 255\n").as_bytes(), &bytes].concat()).unwrap();
        let kind = path.extension().unwrap().to_str().unwrap().replace("jpg", "jpeg");
        sips(&["-s", "format", &kind, plain.to_str().unwrap(), "--out", path.to_str().unwrap()]);
        fs::remove_file(plain).unwrap();
    }

    fn sips(arguments: &[&str]) -> String {
        let output = Command::new("/usr/bin/sips").args(arguments).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn size(path: &Path) -> (u32, u32) {
        let text = sips(&["-g", "pixelWidth", "-g", "pixelHeight", path.to_str().unwrap()]);
        let number = |key: &str| text.split(key).nth(1).unwrap().split_whitespace().next().unwrap().parse().unwrap();
        (number("pixelWidth:"), number("pixelHeight:"))
    }

    fn world() -> (tempfile::TempDir, Attachments, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (attachments, desk) = (Attachments::new(dir.path().join("attachments")), dir.path().join("desk"));
        fs::create_dir(&desk).unwrap();
        (dir, attachments, desk)
    }

    #[test]
    fn pictures_become_what_claude_can_read() {
        let (_dir, attachments, desk) = world();
        picture(&desk.join("IMG_1.heic"), 3000, 1500);
        let shot = attachments.hold(&desk.join("IMG_1.heic")).unwrap();
        assert_eq!(shot.name, "IMG_1.jpg");
        assert!(shot.preview.as_ref().unwrap().starts_with("data:image/png;base64,"));
        assert_eq!(size(&attachments.held()[&shot.id].path), (2576, 1288));

        // As a phone stores one taken upright: lying, with a note of how to turn it.
        picture(&desk.join("photo.jpg"), 60, 40);
        let bytes = fs::read(desk.join("photo.jpg")).unwrap();
        let note = b"\xff\xe1\0\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        fs::write(desk.join("photo.jpg"), [&bytes[..2], note, &bytes[2..]].concat()).unwrap();
        let turned = attachments.hold(&desk.join("photo.jpg")).unwrap();
        assert_eq!(size(&attachments.held()[&turned.id].path), (40, 60));

        picture(&desk.join("shot.png"), 60, 40);
        let same = attachments.hold(&desk.join("shot.png")).unwrap();
        assert_eq!(fs::read(&attachments.held()[&same.id].path).unwrap(), fs::read(desk.join("shot.png")).unwrap());
    }

    #[test]
    fn files_are_copied_given_and_deleted() {
        let (_dir, attachments, desk) = world();
        let project = desk.join("project");
        fs::create_dir(&project).unwrap();
        for file in [desk.join("a.csv"), project.join("own.rs")] {
            fs::write(file, "1").unwrap();
        }
        assert!(attachments.hold(&project).unwrap_err().to_string().contains("is a folder"));
        assert!(attachments.hold(&desk.join("none")).is_err());

        let plain = attachments.hold(&desk.join("a.csv")).unwrap();
        assert_eq!((&*plain.name, plain.size, &plain.preview), ("a.csv", 1, &None));
        let own = attachments.hold(&project.join("own.rs")).unwrap();
        let pasted = attachments.hold_pasted("a\".csv", &STANDARD.encode("2")).unwrap();
        assert_eq!(pasted.name, "a-.csv");
        let other = attachments.hold_pasted("a.csv", &STANDARD.encode("3")).unwrap();
        let ids = [plain.id, own.id, pasted.id, other.id];
        let given = attachments.give(&ids, "agent", &project).unwrap();
        let folder = attachments.folder("agent");
        let project = project.canonicalize().unwrap();
        assert_eq!(given, [folder.join("a.csv"), project.join("own.rs"), folder.join("a-.csv"), folder.join("a 2.csv")]);
        assert_eq!(fs::read_to_string(&given[3]).unwrap(), "3");

        attachments.release(&ids);
        assert!(attachments.give(&ids, "agent", &project).is_err(), "they are sent once");
        assert_eq!(fs::read_dir(attachments.root.join("waiting")).unwrap().count(), 0);
        attachments.clear_for("agent").unwrap();
        assert!(!folder.exists() && project.join("own.rs").exists() && desk.join("a.csv").exists());
        attachments.clear().unwrap();
        attachments.clear().unwrap();
    }

    #[test]
    fn a_task_is_known_by_the_persons_own_words() {
        let copy = PathBuf::from("/h/.crewisle/attachments/0b8f7a52-6c1e-4f8e-9a51-2f3a4b5c6d7e/my shot.png");
        let sent = instruction("fix\n\nthis", &[copy.clone(), "/p/a.rs".into()]);
        assert_eq!(words(&sent), "fix\n\nthis");
        assert_eq!(words(&format!("\n\n<pasted_content id=\"df58\">\n{sent}\n</pasted_content>")), "fix\n\nthis");
        assert_eq!(words(&format!("[Image #1] {} what is it", mention(&copy))), "my shot.png what is it");
        assert_eq!(words("[Image #1][Image #2] compare [Image #1] with it"), "compare [Image #1] with it");
        assert_eq!(words("[Image #1]"), "[Image #1]");
        assert_eq!(words("see @\"src/a b.rs\" first"), "see @\"src/a b.rs\" first");
        assert_eq!(instruction("go", &[]), "go");
    }
}
