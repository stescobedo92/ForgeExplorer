//! In-memory navigation intents. No system calls or inferred paths from display text.
use super::Place;
use std::{
    ffi::OsString,
    path::{Component, Path},
    sync::{Arc, atomic::AtomicBool},
};

#[derive(Clone, Default, Eq, PartialEq)]
pub struct Location {
    place: Place,
    drive: Option<Arc<Path>>,
    relative: Option<Arc<Path>>,
}

impl std::fmt::Debug for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Location")
            .field("place", &self.place)
            .finish_non_exhaustive()
    }
}

impl Location {
    pub fn section(place: Place) -> Self {
        Self {
            place,
            ..Self::default()
        }
    }

    pub fn place(&self) -> Place {
        self.place
    }

    pub fn drive(&self) -> Option<&Path> {
        self.drive.as_deref()
    }

    pub fn relative(&self) -> Option<&Path> {
        self.relative.as_deref()
    }

    pub fn drives(&self) -> bool {
        self.place == Place::Computer && self.drive.is_none()
    }

    pub fn browsable(&self) -> bool {
        self.place == Place::Computer || Place::SHORTCUTS.contains(&self.place)
    }

    /// O(path length). A child is exactly one native name. Never parse a label.
    pub fn enter(&self, entry: &Entry) -> Option<Self> {
        let name = Path::new(&entry.name);
        if self.drives() {
            return (entry.kind == EntryKind::Drive && name.is_absolute()).then(|| Self {
                drive: Some(name.into()),
                ..self.clone()
            });
        }
        if name.as_os_str().as_encoded_bytes().contains(&0)
            || !self.browsable()
            || entry.kind != EntryKind::Folder
            || !matches!(name.components().next(), Some(Component::Normal(part)) if part == name.as_os_str())
        {
            return None;
        }
        let path = self
            .relative()
            .map_or_else(|| name.to_owned(), |p| p.join(name));
        Some(Self {
            relative: Some(path.into()),
            ..self.clone()
        })
    }

    /// O(path length). Up from a drive returns to the list of disks.
    pub fn up(&self) -> Self {
        if let Some(path) = self.relative() {
            let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
            return Self {
                relative: parent.map(Arc::from),
                ..self.clone()
            };
        }
        Self::section(if self.drive.is_some() {
            Place::Computer
        } else {
            Place::Home
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum EntryKind {
    Drive,
    Folder,
    File,
    Link,
    Other,
}

pub struct Entry {
    pub name: OsString,
    pub kind: EntryKind,
}

/// Path-free failures can cross the view boundary without leaking private filenames.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadError {
    Denied,
    Missing,
    Unavailable,
    Cancelled,
    Limit,
}

pub type Entries = Box<dyn Iterator<Item = Result<Entry, ReadError>> + Send>;
pub type Reader = fn(&Location, &AtomicBool) -> Result<Entries, ReadError>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tabs;

    fn folder(name: &str) -> Entry {
        Entry {
            name: name.into(),
            kind: EntryKind::Folder,
        }
    }

    #[test]
    fn folders_keep_independent_histories_and_logical_parents() -> Result<(), &'static str> {
        let mut tabs = Tabs::default();
        tabs.current_mut().visit(Place::Pictures);
        let top = tabs.current().location().clone();
        let child = top.enter(&folder("雪")).ok_or("child")?;
        let nested = child.enter(&folder("nested")).ok_or("nested")?;
        tabs.current_mut().navigate(child.clone());
        tabs.current_mut().navigate(nested.clone());
        tabs.open(Place::Home);
        tabs.select(0);
        assert_eq!(tabs.current().location(), &nested);
        assert_eq!(nested.up(), child);
        assert_eq!(child.up(), top);
        tabs.current_mut().back();
        assert_eq!(tabs.current().location(), &child);
        tabs.current_mut().forward();
        assert_eq!(tabs.current().location(), &nested);
        Ok(())
    }

    #[test]
    fn shell_syntax_in_names_is_inert() {
        let location = Location::section(Place::Documents);
        for name in [
            "--flag",
            "$(test)",
            "a&b",
            "a;b",
            "two words",
            "'quoted'",
            "\x1b",
        ] {
            let entry = Entry {
                name: name.into(),
                kind: EntryKind::File,
            };
            assert!(location.enter(&entry).is_none());
        }
    }

    #[test]
    fn files_links_and_escapes_never_become_navigation() {
        let location = Location::section(Place::Desktop);
        for name in ["", ".", "..", "../elsewhere", "a/b", "a\0b", "/etc", "a/"] {
            assert!(location.enter(&folder(name)).is_none());
        }
        for kind in [
            EntryKind::File,
            EntryKind::Link,
            EntryKind::Other,
            EntryKind::Drive,
        ] {
            assert!(
                location
                    .enter(&Entry {
                        kind,
                        name: "secret".into()
                    })
                    .is_none()
            );
        }
    }
}
