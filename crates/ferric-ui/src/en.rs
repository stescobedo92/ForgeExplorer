//! English source catalogue. Places have stable, language-independent identities.
use ferric_core::{EntryKind, Place, ReadError};
use ferric_settings::Theme;

pub const TITLE: &str = "Ferric Files";
pub const NO_FONT: &str =
    "Ferric Files could not load a system font. Install Noto Sans and restart.";
pub const USAGE: &str =
    "Use ferric-app with an optional --theme=system, --theme=light or --theme=dark.";
pub const NEW: &str = "New";
pub const SORT: &str = "Sort";
pub const ASCENDING: &str = "A–Z";
pub const DESCENDING: &str = "Z–A";
pub const ICONS: &str = "Icons";
pub const SORTING: &str = "Sorting…";
pub const SELECTED: &str = "selected";
pub const VIEW: &str = "View";
pub const DETAILS: &str = "Details";
pub const FAVORITES: &str = "Favorites";
pub const LOCATIONS: &str = "Locations";
pub const QUICK: &str = "Quick access";
pub const RECENT: &str = "Recent";
pub const EMPTY: &str = "No recent files";
pub const EMPTY_HINT: &str = "Files you open will appear here.";
pub const PREVIEW: &str = "Deleted items are not available yet.";
pub const NAME: &str = "Name";
pub const DRIVES: &str = "Devices and drives";
pub const EMPTY_FOLDER: &str = "This folder is empty";
pub const EMPTY_DRIVES: &str = "No local drives available";
pub const LOADING: &str = "Loading…";
pub const REFRESH: &str = "Refresh";
pub const PARTIAL: &str = "Showing a partial list";
pub const LOCAL_DISK: &str = "Local disk";

pub fn kind(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Drive => "Drive",
        EntryKind::Folder => "File folder",
        EntryKind::File => "File",
        EntryKind::Link => "Link",
        EntryKind::Other => "Other",
    }
}

pub fn read_error(error: ReadError) -> &'static str {
    match error {
        ReadError::Denied => "Check folder permissions or choose a local folder.",
        ReadError::Missing => "Check that the folder or drive is still available.",
        ReadError::Limit => "Listing limit reached. Choose a smaller folder.",
        ReadError::Unavailable | ReadError::Cancelled => {
            "Cannot read this location. Try refreshing."
        }
    }
}

pub fn count(n: usize) -> String {
    if n == 1 {
        "1 item".into()
    } else {
        format!("{n} items")
    }
}
pub const PREVIEW_NETWORK: &str = "Network browsing is not available yet.";
pub const HOME_LINK: &str = "Back to Home";
pub const TYPE: &str = "Type";
pub const LOCATION: &str = "Location";
pub const SHORTCUTS: &str = "6 shortcuts";
pub const NONE: &str = "No items loaded";
pub const TAB_LIMIT: &str = "Tabs";

pub fn theme(theme: Theme) -> &'static str {
    match theme {
        Theme::System => "System",
        Theme::Light => "Light",
        Theme::Dark => "Dark",
    }
}

pub fn search(place: Place) -> String {
    format!("Search {}", title(place))
}

pub fn title(place: Place) -> &'static str {
    match place {
        Place::Home => "Home",
        Place::Desktop => "Desktop",
        Place::Downloads => "Downloads",
        Place::Documents => "Documents",
        Place::Pictures => "Pictures",
        Place::Music => "Music",
        Place::Videos => "Videos",
        Place::Computer => "This PC",
        Place::Network => "Network",
        Place::Trash if cfg!(windows) => "Recycle Bin",
        Place::Trash => "Trash",
    }
}

pub fn glyph(place: Place) -> &'static str {
    match place {
        Place::Home => "glyphs/home.svg",
        Place::Desktop => "glyphs/desktop.svg",
        Place::Downloads => "glyphs/downloads.svg",
        Place::Documents => "glyphs/documents.svg",
        Place::Pictures => "glyphs/pictures.svg",
        Place::Music => "glyphs/music.svg",
        Place::Videos => "glyphs/videos.svg",
        Place::Computer => "glyphs/drive.svg",
        Place::Network => "glyphs/network.svg",
        Place::Trash => "glyphs/trash.svg",
    }
}

pub fn illustration(place: Place) -> &'static str {
    match place {
        Place::Desktop => "shortcuts/desktop.svg",
        Place::Downloads => "shortcuts/downloads.svg",
        Place::Documents => "shortcuts/documents.svg",
        Place::Pictures => "shortcuts/pictures.svg",
        Place::Music => "shortcuts/music.svg",
        Place::Videos => "shortcuts/videos.svg",
        _ => "app-icon.svg",
    }
}
