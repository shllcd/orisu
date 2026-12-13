use crate::GlobEntry;
use crate::scanner::auto_source_detection::{IgnoreRules, is_ignored_content_dir};
use globwalk::DirEntry;
use rustc_hash::FxHashSet;
use std::cmp::Ordering;
use std::path::PathBuf;
use walkdir::WalkDir;

/// The directory of static assets below a base, which like in Tailwind gets no deep glob of its own.
const STATIC_DIR: &str = "public";

fn sort_by_dir_and_name(a: &DirEntry, z: &DirEntry) -> Ordering {
    match (a.file_type().is_dir(), z.file_type().is_dir()) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => a.file_name().cmp(z.file_name()),
    }
}

pub fn resolve_globs(base: PathBuf, dirs: &FxHashSet<PathBuf>, extensions: &FxHashSet<String>, ignore: &IgnoreRules) -> Vec<GlobEntry> {
    let mut found_extensions: FxHashSet<String> = FxHashSet::from_iter(ignore.template_extensions().iter().cloned());
    found_extensions.extend(extensions.iter().cloned());

    let static_dir = base.join(STATIC_DIR);

    let mut deep_globable_directories: FxHashSet<PathBuf> = Default::default();

    let mut shallow_globable_directories: FxHashSet<PathBuf> = Default::default();

    let mut it = WalkDir::new(&base).sort_by(sort_by_dir_and_name).into_iter();

    while let Some(Ok(entry)) = it.next() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }

        if !dirs.contains(path) {
            let mut path = path;
            while let Some(parent) = path.parent() {
                if parent == base {
                    break;
                }

                shallow_globable_directories.insert(parent.to_path_buf());
                path = parent
            }

            it.skip_current_dir();
        }
    }

    let mut it = WalkDir::new(&base).sort_by(sort_by_dir_and_name).into_iter();

    while let Some(Ok(entry)) = it.next() {
        let path = entry.path();
        if path.is_file() {
            continue;
        }

        if path == base {
            continue;
        }

        if path.file_name().is_some_and(is_ignored_content_dir) {
            it.skip_current_dir();
            continue;
        }

        if !dirs.contains(path) {
            continue;
        }

        if shallow_globable_directories.contains(path) {
            continue;
        }

        if path == static_dir {
            it.skip_current_dir();
            continue;
        }

        deep_globable_directories.insert(path.to_path_buf());
        it.skip_current_dir();
    }

    let mut extension_list = found_extensions.clone().into_iter().collect::<Vec<_>>();

    extension_list.sort();

    let extension_list = extension_list.join(",");

    let shallow_globs = shallow_globable_directories
        .iter()
        .map(|path| GlobEntry { base: path.display().to_string(), pattern: format!("*/*.{{{}}}", extension_list) });

    let deep_globs = deep_globable_directories
        .iter()
        .map(|path| GlobEntry { base: path.display().to_string(), pattern: format!("**/*.{{{}}}", extension_list) });

    shallow_globs.chain(deep_globs).chain(vec![GlobEntry { base: base.to_string_lossy().into(), pattern: "*".into() }]).collect::<Vec<_>>()
}
