use orisu_ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::ffi::OsStr;
use std::sync;

/// The entries of a fixture list, one per line, skipping blank lines and `#` comments.
pub fn list(text: &'static str) -> impl Iterator<Item = &'static str> {
    text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#'))
}

fn joined(entries: &[String]) -> String {
    entries.join(",")
}

fn owned(text: &'static str) -> Vec<String> {
    list(text).map(str::to_owned).collect()
}

/// The ignore rules of auto source detection: which directories, extensions and files the walk skips,
/// and which extensions count as templates when resolving globs.
pub struct IgnoreRules {
    content_dirs: Vec<String>,
    template_extensions: Vec<String>,
    rules: Vec<Gitignore>,
    binary_glob: String,
}

impl std::fmt::Debug for IgnoreRules {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IgnoreRules").finish_non_exhaustive()
    }
}

impl Default for IgnoreRules {
    fn default() -> Self {
        Self::builtin()
    }
}

impl IgnoreRules {
    pub fn new(
        content_dirs: Vec<String>,
        ignored_extensions: Vec<String>,
        ignored_files: Vec<String>,
        binary_extensions: Vec<String>,
        template_extensions: Vec<String>,
    ) -> Self {
        let mut builder = GitignoreBuilder::new("");
        builder.add_line(None, &format!("{{{}}}/", content_dirs.join(","))).unwrap();
        builder.add_line(None, &format!("*.{{{}}}", joined(&ignored_extensions))).unwrap();
        builder.add_line(None, &format!("{{{}}}", joined(&ignored_files))).unwrap();

        let mut file_only_builder = GitignoreBuilder::new("");
        file_only_builder.only_on_files(true).add_line(None, &format!("*.{{{}}}", joined(&binary_extensions))).unwrap();

        Self {
            rules: vec![builder.build().unwrap(), file_only_builder.build().unwrap()],
            binary_glob: format!("*.{{{}}}", joined(&binary_extensions)),
            content_dirs,
            template_extensions,
        }
    }

    pub fn builtin() -> Self {
        Self::new(
            owned(include_str!("fixtures/ignored-content-dirs.txt")),
            owned(include_str!("fixtures/ignored-extensions.txt")),
            owned(include_str!("fixtures/ignored-files.txt")),
            owned(include_str!("fixtures/binary-extensions.txt")),
            owned(include_str!("fixtures/template-extensions.txt")),
        )
    }

    pub fn rules(&self) -> &[Gitignore] {
        &self.rules
    }

    pub fn binary_glob(&self) -> &str {
        &self.binary_glob
    }

    pub fn template_extensions(&self) -> &[String] {
        &self.template_extensions
    }

    /// Whether a directory named `name` holds dependencies, build output or version control data rather than sources.
    pub fn is_ignored_content_dir(&self, name: &OsStr) -> bool {
        self.content_dirs.iter().any(|dir| name == dir.as_str())
    }
}

static BUILTIN: sync::LazyLock<IgnoreRules> = sync::LazyLock::new(IgnoreRules::builtin);

/// Whether a directory named `name` is ignored by the built-in rules.
pub fn is_ignored_content_dir(name: &OsStr) -> bool {
    BUILTIN.is_ignored_content_dir(name)
}
