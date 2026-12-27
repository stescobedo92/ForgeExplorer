//! Session appearance. There is deliberately no disk reader or writer in the Phase 1 shell.
use std::ffi::OsString;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    /// Only fixed switches are accepted. No path, URL, arbitrary theme or secondary argument.
    /// O(1) argument count and auxiliary space.
    pub fn from_options(mut args: impl Iterator<Item = OsString>) -> Option<Self> {
        let Some(first) = args.next() else {
            return Some(Self::System);
        };
        if args.next().is_some() {
            return None;
        }
        match first.to_str()? {
            "--theme=light" => Some(Self::Light),
            "--theme=dark" => Some(Self::Dark),
            "--theme=system" => Some(Self::System),
            _ => None,
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }

    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_os_until_appearance_is_explicit() {
        assert_eq!(Theme::from_options(std::iter::empty()), Some(Theme::System));
        for (option, expected) in [
            ("system", Theme::System),
            ("light", Theme::Light),
            ("dark", Theme::Dark),
        ] {
            let args = [OsString::from(format!("--theme={option}"))];
            assert_eq!(Theme::from_options(args.into_iter()), Some(expected));
            assert_eq!(expected.cycle().cycle().cycle(), expected);
            for is_dark in [false, true] {
                assert_eq!(
                    expected.dark(is_dark),
                    expected == Theme::Dark || (expected == Theme::System && is_dark)
                );
            }
        }
    }

    #[test]
    fn reject_paths_unrecognized_or_duplicate_overrides() {
        for arg in [
            "",
            "--theme=",
            "--theme=LIGHT",
            "--theme=../file",
            "file:///etc",
            r"\\server\share",
        ] {
            assert!(Theme::from_options([arg.into()].into_iter()).is_none());
        }
        let args = ["--theme=light".into(), "--theme=dark".into()];
        assert!(Theme::from_options(args.into_iter()).is_none());
    }
}
