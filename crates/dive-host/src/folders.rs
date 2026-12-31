//! The user's own folders. They can lie elsewhere and have another name on the disk: the documents may be in `~/Dokumente` or in OneDrive.

use std::path::PathBuf;

const NAMES: [&str; 6] = ["desktop", "documents", "downloads", "pictures", "music", "videos"];

/// Where one of them is, if it is there.
pub fn folder(name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    let place = crate::linux::known_folder(name);
    #[cfg(windows)]
    let place = crate::windows::known_folder(name);
    #[cfg(not(any(target_os = "linux", windows)))]
    let place: Option<PathBuf> = { let _ = name; None };
    place.filter(|p| p.is_dir())
}

/// All that are there.
pub fn all() -> Vec<(&'static str, PathBuf)> { NAMES.into_iter().filter_map(|n| Some((n, folder(n)?))).collect() }

/// "documents" out of "my documents folder". It is a place then and not a program, while "music" alone is rather a program.
pub(crate) fn place(words: &str) -> Option<&str> {
    let words = words.trim();
    let bare = ["my ", "the ", "your "].iter().find_map(|w| words.strip_prefix(w)).unwrap_or(words);
    let short = [" folder", " directory"].iter().find_map(|w| bare.strip_suffix(w));
    short.or_else(|| Some(bare).filter(|n| ["desktop", "documents", "downloads"].contains(n)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_have_many_names_and_programs_are_no_places() {
        for (words, name) in [("documents", "documents"), ("documents folder", "documents"), ("my documents", "documents"), ("the downloads folder", "downloads"), ("pictures directory", "pictures")] {
            assert_eq!(place(words), Some(name), "{words}");
        }
        for program in ["music", "photos", "document viewer", "my notes", "downloader"] { assert_eq!(place(program), None, "{program}"); }
    }
}
