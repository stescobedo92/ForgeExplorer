// Only the MIT UI source is vendored. Use real files in a fresh private
// directory next to this test binary, without the upstream workspace fixture.
use std::fs::{self, DirBuilder, File};
use std::io::{self, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;

struct Themes(PathBuf);

impl Themes {
    fn new(name: &str) -> io::Result<Self> {
        let root = std::env::current_exe()?
            .with_file_name(format!("ferric-themes-{}-{name}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&root)?;
        Ok(Self(root))
    }

    fn mkdir(&self, relative: &str) -> io::Result<()> {
        fs::create_dir_all(self.0.join(relative))
    }

    fn index(&self, relative: &str, content: &str) -> io::Result<()> {
        File::create_new(self.0.join(relative))?.write_all(content.as_bytes())
    }
}

impl Drop for Themes {
    fn drop(&mut self) {
        // Only the exclusively created root can be owned by this guard.
        let _ = fs::remove_dir_all(&self.0);
    }
}

use super::CursorThemeCrawler;

#[test]
fn test_no_themes_found() -> io::Result<()> {
    let dirs = Themes::new("test_no_themes_found")?;
    dirs.mkdir("icons")?;
    let crawler = CursorThemeCrawler {
        directories: vec![dirs.0.join("icons")],
    };

    assert_eq!(crawler.determine_cursor_theme(), None);
    Ok(())
}

#[test]
fn test_default_theme_found() -> io::Result<()> {
    let dirs = Themes::new("test_default_theme_found")?;
    dirs.mkdir("icons/default/cursors")?;
    let crawler = CursorThemeCrawler {
        directories: vec![dirs.0.join("icons")],
    };

    assert_eq!(
        crawler.determine_cursor_theme(),
        Some("default".to_string())
    );
    Ok(())
}

#[test]
fn test_known_theme_found() -> io::Result<()> {
    let dirs = Themes::new("test_known_theme_found")?;
    dirs.mkdir("icons/Yaru/cursors")?;
    let crawler = CursorThemeCrawler {
        directories: vec![dirs.0.join("icons")],
    };

    assert_eq!(crawler.determine_cursor_theme(), Some("Yaru".to_string()));
    Ok(())
}

#[test]
fn test_default_theme_found_via_index() -> io::Result<()> {
    let dirs = Themes::new("test_default_theme_found_via_index")?;
    dirs.mkdir("icons/Darmok/cursors")?;
    dirs.mkdir("icons/default")?;
    dirs.index(
        "icons/default/index.theme",
        r#"
            [Icon Theme]
            Inherits=Darmok
            "#,
    )?;
    let crawler: CursorThemeCrawler = CursorThemeCrawler {
        directories: vec![dirs.0.join("icons")],
    };

    assert_eq!(
        crawler.determine_cursor_theme(),
        Some("default".to_string())
    );
    Ok(())
}

#[test]
fn test_default_theme_is_prioritized_over_known_theme() -> io::Result<()> {
    let dirs = Themes::new("test_default_theme_is_prioritized_over_known_theme")?;
    dirs.mkdir("icons/Darmok/cursors")?;
    dirs.mkdir("icons/Yaru/cursors")?;
    dirs.mkdir("icons/default")?;
    dirs.index(
        "icons/default/index.theme",
        r#"
            [Icon Theme]
            Inherits=Darmok
            "#,
    )?;
    let crawler = CursorThemeCrawler {
        directories: vec![dirs.0.join("icons")],
    };

    assert_eq!(
        crawler.determine_cursor_theme(),
        Some("default".to_string())
    );
    Ok(())
}

#[test]
fn test_multiple_directories() -> io::Result<()> {
    let dirs = Themes::new("test_multiple_directories")?;
    dirs.mkdir("icons2/Darmok/cursors")?;
    dirs.mkdir("icons/default")?;
    dirs.index(
        "icons/default/index.theme",
        r#"
            [Icon Theme]
            Inherits=Darmok
            "#,
    )?;
    let crawler = CursorThemeCrawler {
        directories: vec![dirs.0.join("icons"), dirs.0.join("icons2")],
    };

    assert_eq!(
        crawler.determine_cursor_theme(),
        Some("default".to_string())
    );
    Ok(())
}
#[test]
fn test_resolution_order() -> io::Result<()> {
    let dirs = Themes::new("test_resolution_order")?;
    dirs.mkdir("icons2/Darmok/cursors")?;
    dirs.mkdir("icons/default")?;
    dirs.mkdir("icons2/default")?;
    dirs.index(
        "icons/default/index.theme",
        r#"
                [Icon Theme]
                Inherits=Jalad
                "#,
    )?;
    dirs.index(
        "icons2/default/index.theme",
        r#"
                [Icon Theme]
                Inherits=Darmok
                "#,
    )?;

    // Case 1: we find the index file in icons first.
    // The index file points to a non-existent theme Jalad,
    // so we return None
    let crawler = CursorThemeCrawler {
        directories: vec![dirs.0.join("icons"), dirs.0.join("icons2")],
    };

    assert_eq!(crawler.determine_cursor_theme(), None);

    // Case 2: we find the index file in icons first.
    // The index file points to the valid theme Darmok,
    // so we return Some("default")
    let crawler = CursorThemeCrawler {
        directories: vec![dirs.0.join("icons2"), dirs.0.join("icons")],
    };

    assert_eq!(
        crawler.determine_cursor_theme(),
        Some("default".to_string())
    );
    Ok(())
}
