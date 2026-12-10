//! The textbooks as the catalogue laid them out in the library folder:
//! languages at the top, then series, textbooks and books, each folder with
//! its `.pocket-dir.json` and maybe a cover. A book's units are folders in
//! it once downloaded. Browsing reads only this tree; how many levels there
//! are and what they are called come from it.

use crate::catalog::{self, Dir, Episode};
use crate::i18n::{lang, Lang};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct Node {
    /// The folder's path under the library folder, `/`-separated.
    pub path: String,
    pub dir: PathBuf,
    pub info: Dir,
    pub cover: Option<PathBuf>,
    pub children: Vec<Node>,
}

/// A title in the interface's language, else in Chinese, else any.
pub fn title_in(titles: &std::collections::BTreeMap<String, String>, fallback: &str) -> String {
    let want = match lang() {
        Lang::Zh => ["zh-Hans", "en"],
        Lang::En => ["en", "zh-Hans"],
    };
    want.iter()
        .find_map(|k| titles.get(*k))
        .or_else(|| titles.values().next())
        .cloned()
        .unwrap_or_else(|| fallback.to_string())
}

impl Node {
    pub fn title(&self) -> String {
        title_in(&self.info.title, self.path.rsplit('/').next().unwrap_or(&self.path))
    }

    pub fn is_book(&self) -> bool {
        catalog::is_book(&self.info)
    }

    /// The node shown when this one is opened: a level with one choice is
    /// skipped, down to the first with several, or a book.
    pub fn opened(&self) -> &Node {
        let mut node = self;
        while !node.is_book() && node.children.len() == 1 {
            node = &node.children[0];
        }
        node
    }

    /// Every book at or below this node.
    pub fn books(&self) -> Vec<&Node> {
        if self.is_book() {
            return vec![self];
        }
        self.children.iter().flat_map(Node::books).collect()
    }

    /// The units of a book, with where each one's folder is.
    pub fn units(&self) -> impl Iterator<Item = (&Episode, PathBuf)> {
        self.info.episodes.iter().map(|e| (e, self.dir.join(&e.dir)))
    }

    pub fn find(&self, path: &str) -> Option<&Node> {
        if self.path == path {
            return Some(self);
        }
        let below = path.strip_prefix(&self.path)?.strip_prefix('/')?;
        let next = below.split('/').next()?;
        self.children.iter().find(|c| c.path.rsplit('/').next() == Some(next))?.find(path)
    }
}

/// Reads the tree under `root`. Folders without a catalogue entry, and
/// groups with no book below them, are left out.
pub fn load(root: &Path) -> Vec<Node> {
    read_children(root, root)
}

fn read_children(root: &Path, dir: &Path) -> Vec<Node> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut nodes: Vec<Node> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.') && e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| read_node(root, &e.path()))
        .collect();
    nodes.sort_by(|a, b| {
        a.info
            .order
            .unwrap_or(i64::MAX)
            .cmp(&b.info.order.unwrap_or(i64::MAX))
            .then_with(|| crate::natural::compare(&a.path, &b.path))
    });
    nodes
}

fn read_node(root: &Path, dir: &Path) -> Option<Node> {
    let info = catalog::read_dir_info(dir)?;
    let path = dir.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/");
    let cover = match &info.extra.book_cover {
        Some(art) => art.cached(root).filter(|p| p.is_file()),
        None => Some(dir.join("cover.jpg")).filter(|p| p.is_file()),
    };
    let children = if catalog::is_book(&info) { Vec::new() } else { read_children(root, dir) };
    let node = Node { path, dir: dir.to_path_buf(), info, cover, children };
    (node.is_book() || !node.children.is_empty()).then_some(node)
}

/// Finds a node anywhere in the tree by its path.
pub fn find<'a>(tree: &'a [Node], path: &str) -> Option<&'a Node> {
    let top = path.split('/').next()?;
    tree.iter().find(|n| n.path == top)?.find(path)
}

/// The language a path is learned in, from its top folder.
pub fn language(tree: &[Node], path: &str) -> Option<String> {
    let top = path.split('/').next()?;
    tree.iter().find(|n| n.path == top)?.info.language.clone()
}

/// The book holding the unit `unit_path` (`<book>/<unit>`), and the unit.
pub fn unit<'a>(tree: &'a [Node], unit_path: &str) -> Option<(&'a Node, &'a Episode)> {
    let (book_path, dir) = unit_path.rsplit_once('/')?;
    let book = find(tree, book_path).filter(|n| n.is_book())?;
    let episode = book.info.episodes.iter().find(|e| e.dir == dir)?;
    Some((book, episode))
}

/// What a unit's folder holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Here {
    /// Not downloaded.
    Missing,
    /// Downloaded and current.
    Ready,
    /// Downloaded, and the catalogue has a newer edition coming.
    Outdated,
}

pub fn here(book: &Node, episode: &Episode) -> Here {
    if !catalog::present(&book.dir, episode) {
        Here::Missing
    } else if catalog::installed(&book.dir, episode) {
        Here::Ready
    } else {
        Here::Outdated
    }
}

/// A unit's name: its label, or for a lesson in a group, its title.
pub fn unit_name(episode: &Episode) -> &str {
    if episode.extra.label.is_empty() {
        &episode.title
    } else {
        &episode.extra.label
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests::{site, temp};

    #[test]
    fn reads_the_synced_tree_and_skips_single_choices() {
        let base = temp("tree");
        let url = site(&base.join("site"), &["u01"], b"picture");
        let root = base.join("library");
        catalog::sync(&url, &root, 1).unwrap();
        std::fs::create_dir_all(root.join("en/stray")).unwrap();
        let tree = load(&root);
        assert_eq!(tree.len(), 1);
        let en = &tree[0];
        assert_eq!((en.path.as_str(), en.info.language.as_deref()), ("en", Some("en")));
        assert_eq!(en.children.len(), 1, "a folder without an entry is not shown");
        let opened = en.opened();
        assert_eq!(opened.path, "en/cambridge/sm/1", "single choices are skipped down to the book");
        assert!(opened.is_book());
        assert_eq!(find(&tree, "en/cambridge/sm").unwrap().cover.as_ref().map(|p| p.is_file()), Some(true));
        let (book, unit) = unit(&tree, "en/cambridge/sm/1/u02").unwrap();
        assert_eq!((book.info.id.as_str(), unit.extra.label.as_str()), ("sm1", "Unit 2"));
        assert_eq!(here(book, unit), Here::Missing);
        assert_eq!(language(&tree, "en/cambridge"), Some("en".into()));
        assert!(super::unit(&tree, "en/cambridge/sm/1/u09").is_none());
        std::fs::remove_dir_all(base).unwrap();
    }
}
