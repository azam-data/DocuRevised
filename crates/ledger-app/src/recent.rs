//! The recent files list (File > Recent), kept in `recent.txt` in the profile
//! folder, one path per line, newest first (no egui).

use std::fs;
use std::path::{Path, PathBuf};

pub const MAX: usize = 10;
const FILE: &str = "recent.txt";

#[derive(Debug, Default)]
pub struct Recent {
    file: Option<PathBuf>,
    list: Vec<PathBuf>,
}

impl Recent {
    /// Load the list from `profile` (empty if there is none yet).
    pub fn load(profile: &Path) -> Self {
        let file = profile.join(FILE);
        let list = fs::read_to_string(&file)
            .map(|t| t.lines().filter(|l| !l.is_empty()).map(PathBuf::from).take(MAX).collect())
            .unwrap_or_default();
        Self { file: Some(file), list }
    }

    pub fn list(&self) -> &[PathBuf] {
        &self.list
    }

    /// Put `path` first, dropping an earlier entry for it and the oldest beyond [`MAX`].
    pub fn add(&mut self, path: &Path) {
        self.list.retain(|p| p != path);
        self.list.insert(0, path.to_path_buf());
        self.list.truncate(MAX);
        self.store();
    }

    /// Forget `path` (the file is gone).
    pub fn remove(&mut self, path: &Path) {
        self.list.retain(|p| p != path);
        self.store();
    }

    fn store(&self) {
        let Some(file) = &self.file else { return };
        let text: String = self.list.iter().map(|p| format!("{}\n", p.to_string_lossy())).collect();
        let _ = file.parent().map(fs::create_dir_all);
        let _ = fs::write(file, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_without_duplicates_and_capped() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = Recent::load(dir.path());
        for i in 0..12 {
            r.add(Path::new(&format!("/f/{i}.ldg")));
        }
        r.add(Path::new("/f/5.ldg"));
        assert_eq!(r.list().len(), MAX);
        assert_eq!(r.list()[0], Path::new("/f/5.ldg"));
        assert_eq!(r.list().iter().filter(|p| *p == Path::new("/f/5.ldg")).count(), 1);
        // Survives a restart.
        let again = Recent::load(dir.path());
        assert_eq!(again.list(), r.list());
        let mut again = again;
        again.remove(Path::new("/f/5.ldg"));
        assert_eq!(Recent::load(dir.path()).list().len(), MAX - 1);
    }
}
