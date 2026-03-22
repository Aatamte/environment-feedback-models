use crate::classifier::head::LinearHead;
use crate::error::{EfmError, Result};
use std::path::{Path, PathBuf};

const MAX_CLASSIFIERS: usize = 5;
const CLASSIFIERS_DIR: &str = "classifiers";

/// Persistent storage for classifier heads in `.efms/classifiers/`.
pub struct ClassifierStore {
    dir: PathBuf,
}

impl ClassifierStore {
    /// Create a new store rooted at `{root}/.efms/classifiers/`.
    pub fn new(root: &Path) -> Self {
        Self {
            dir: root.join(".efms").join(CLASSIFIERS_DIR),
        }
    }

    /// Save a classifier head to disk.
    ///
    /// Enforces a max of 5 classifiers. Returns error if limit reached and name is new.
    pub fn save(&self, name: &str, head: &LinearHead) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;

        let path = self.path_for(name);
        if !path.exists() && self.count()? >= MAX_CLASSIFIERS {
            return Err(EfmError::Classifier(format!(
                "max {} classifiers reached — delete one first",
                MAX_CLASSIFIERS
            )));
        }

        let json = serde_json::to_string_pretty(head)?;
        std::fs::write(&path, json)?;
        Ok(())
    }

    /// Load a classifier head from disk. Returns `None` if not found.
    pub fn load(&self, name: &str) -> Result<Option<LinearHead>> {
        let path = self.path_for(name);
        if !path.exists() {
            return Ok(None);
        }
        let json = std::fs::read_to_string(&path)?;
        let head: LinearHead = serde_json::from_str(&json)?;
        Ok(Some(head))
    }

    /// List all saved classifier names.
    pub fn list(&self) -> Result<Vec<String>> {
        if !self.dir.exists() {
            return Ok(Vec::new());
        }
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&self.dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    names.push(stem.to_string());
                }
            }
        }
        names.sort();
        Ok(names)
    }

    /// Delete a saved classifier.
    pub fn delete(&self, name: &str) -> Result<()> {
        let path = self.path_for(name);
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        Ok(())
    }

    /// Count saved classifiers.
    pub fn count(&self) -> Result<usize> {
        Ok(self.list()?.len())
    }

    /// Get the file size of a saved classifier in bytes.
    pub fn file_size(&self, name: &str) -> Result<u64> {
        let path = self.path_for(name);
        Ok(std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0))
    }

    fn path_for(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.json"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = ClassifierStore::new(dir.path());
        let head = LinearHead::new(4, 0.01);

        store.save("test", &head).unwrap();
        let loaded = store.load("test").unwrap().unwrap();
        assert_eq!(loaded.num_classes(), head.num_classes());
    }

    #[test]
    fn load_missing_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let store = ClassifierStore::new(dir.path());
        assert!(store.load("nonexistent").unwrap().is_none());
    }

    #[test]
    fn list_empty() {
        let dir = tempfile::tempdir().unwrap();
        let store = ClassifierStore::new(dir.path());
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn list_returns_sorted_names() {
        let dir = tempfile::tempdir().unwrap();
        let store = ClassifierStore::new(dir.path());
        let head = LinearHead::new(4, 0.01);

        store.save("beta", &head).unwrap();
        store.save("alpha", &head).unwrap();
        let names = store.list().unwrap();
        assert_eq!(names, vec!["alpha", "beta"]);
    }

    #[test]
    fn delete_removes_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = ClassifierStore::new(dir.path());
        let head = LinearHead::new(4, 0.01);

        store.save("doomed", &head).unwrap();
        assert!(store.load("doomed").unwrap().is_some());

        store.delete("doomed").unwrap();
        assert!(store.load("doomed").unwrap().is_none());
    }

    #[test]
    fn delete_nonexistent_is_ok() {
        let dir = tempfile::tempdir().unwrap();
        let store = ClassifierStore::new(dir.path());
        assert!(store.delete("nope").is_ok());
    }

    #[test]
    fn max_classifiers_enforced() {
        let dir = tempfile::tempdir().unwrap();
        let store = ClassifierStore::new(dir.path());
        let head = LinearHead::new(4, 0.01);

        for i in 0..MAX_CLASSIFIERS {
            store.save(&format!("clf{i}"), &head).unwrap();
        }
        // 6th should fail.
        assert!(store.save("one_too_many", &head).is_err());
    }

    #[test]
    fn overwrite_existing_doesnt_count_as_new() {
        let dir = tempfile::tempdir().unwrap();
        let store = ClassifierStore::new(dir.path());
        let head = LinearHead::new(4, 0.01);

        for i in 0..MAX_CLASSIFIERS {
            store.save(&format!("clf{i}"), &head).unwrap();
        }
        // Overwriting existing should succeed.
        assert!(store.save("clf0", &head).is_ok());
    }

    #[test]
    fn save_with_trained_head() {
        let dir = tempfile::tempdir().unwrap();
        let store = ClassifierStore::new(dir.path());
        let mut head = LinearHead::new(4, 0.01);
        head.add_class("good");
        head.add_class("bad");
        head.train_step(&[1.0, 0.0, 0.0, 0.0], "good");

        store.save("trained", &head).unwrap();
        let loaded = store.load("trained").unwrap().unwrap();
        assert_eq!(loaded.labels(), &["good", "bad"]);

        // Predictions should match.
        let emb = vec![1.0, 0.0, 0.0, 0.0];
        let pred1 = head.predict(&emb);
        let pred2 = loaded.predict(&emb);
        assert_eq!(pred1.label, pred2.label);
    }
}
