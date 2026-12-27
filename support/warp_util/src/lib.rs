//! Clipboard text formatting used by WarpUI. Never feed display strings
//! into a process launcher.

pub mod path {
    use std::borrow::Cow;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum ShellFamily {
        Posix,
        PowerShell,
    }

    impl ShellFamily {
        /// O(n) display of a path as one single-quoted literal. PowerShell
        /// also recognizes typographic apostrophes as quote delimiters.
        pub fn escape(self, path: &str) -> Cow<'_, str> {
            let mut result = String::with_capacity(path.len() + 2);
            result.push('\'');
            for ch in path.chars() {
                match (self, ch) {
                    (Self::Posix, '\'') => result.push_str("'\\''"),
                    (Self::PowerShell, '\'' | '\u{2018}'..='\u{201b}') => {
                        result.push(ch);
                        result.push(ch);
                    }
                    _ => result.push(ch),
                }
            }
            result.push('\'');
            Cow::Owned(result)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::path::ShellFamily::*;

    #[test]
    fn quotes_each_path_as_one_literal() {
        let path = "-a '$(test)' & 1";
        assert_eq!(Posix.escape(path), r"'-a '\''$(test)'\'' & 1'");
        assert_eq!(PowerShell.escape(path), "'-a ''$(test)'' & 1'");
        assert_eq!(PowerShell.escape("a’b"), "'a’’b'");
        assert_eq!(Posix.escape(""), "''");
    }
}
