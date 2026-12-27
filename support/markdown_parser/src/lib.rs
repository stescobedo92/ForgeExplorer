//! Inert, preformatted text data consumed by WarpUI. The crate name is a Cargo
//! compatibility requirement. No input parser, resource loader or link opener is present.

use std::any::Any;
use std::ops::Range;
use std::sync::Arc;

pub mod weight {
    /// The normal font weight is represented by `None`.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum CustomWeight {
        Thin,
        ExtraLight,
        Light,
        Medium,
        Semibold,
        Bold,
        ExtraBold,
        Black,
    }
}

use weight::CustomWeight;

/// A typed payload supplied by the application, with no execution method.
pub trait Action: Any + Send + Sync {}

impl<T: Any + Send + Sync> Action for T {}

impl dyn Action {
    pub fn as_any(&self) -> &dyn Any {
        self
    }
}

#[derive(Clone)]
pub enum Hyperlink {
    Url(String),
    Action(Arc<dyn Action>),
}

#[derive(Clone, Default)]
pub struct Styles {
    pub weight: Option<CustomWeight>,
    pub italic: bool,
    pub strikethrough: bool,
    pub underline: bool,
    pub inline_code: bool,
}

#[derive(Clone)]
pub struct FormattedTextFragment {
    pub text: String,
    pub styles: Styles,
    pub link: Option<Hyperlink>,
}

impl FormattedTextFragment {
    /// O(1) for an owned string or O(bytes) for borrowed text. Markup stays literal.
    pub fn plain_text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            styles: Styles::default(),
            link: None,
        }
    }
}

#[derive(Clone)]
pub struct Heading {
    pub heading_size: usize,
    pub text: Vec<FormattedTextFragment>,
}

#[derive(Clone)]
pub struct IndentedText {
    pub indent_level: usize,
    pub text: Vec<FormattedTextFragment>,
}

#[derive(Clone)]
pub struct OrderedItem {
    pub number: Option<usize>,
    pub indented_text: IndentedText,
}

#[derive(Clone)]
pub struct CodeBlock {
    pub code: String,
}

#[derive(Clone)]
pub struct Table {
    pub rows: Vec<Vec<String>>,
}

impl Table {
    /// O(rows + cells + UTF-8 bytes). Preserve empty cells and empty rows.
    pub fn to_plain_text(&self) -> String {
        let mut result = String::new();
        for (row_index, row) in self.rows.iter().enumerate() {
            if row_index > 0 {
                result.push('\n');
            }
            for (column, cell) in row.iter().enumerate() {
                if column > 0 {
                    result.push('\t');
                }
                result.push_str(cell);
            }
        }
        result
    }
}

#[derive(Clone)]
pub enum FormattedTextLine {
    Line(Vec<FormattedTextFragment>),
    Heading(Heading),
    OrderedList(OrderedItem),
    UnorderedList(IndentedText),
    TaskList(IndentedText),
    CodeBlock(CodeBlock),
    Table(Table),
    LineBreak,
    HorizontalRule,
    Embedded(String),
    Image(String),
}

impl FormattedTextLine {
    /// O(fragments). WarpUI renders code and tables as plain text.
    pub fn set_weight(&mut self, weight: Option<CustomWeight>) {
        let fragments = match self {
            Self::Line(text) => text,
            Self::Heading(header) => &mut header.text,
            Self::OrderedList(item) => &mut item.indented_text.text,
            Self::UnorderedList(item) | Self::TaskList(item) => &mut item.text,
            _ => return,
        };
        for fragment in fragments {
            fragment.styles.weight = weight;
        }
    }

    /// Return disjoint ranges in Unicode scalars (WarpUI) or UTF-8 bytes.
    /// O(fragments + text bytes + linked URL bytes), excluding generated list labels.
    pub fn hyperlinks(&self, byte_indices: bool) -> Vec<(Range<usize>, Hyperlink)> {
        let fragments = match self {
            Self::Line(text) => text,
            Self::Heading(header) => &header.text,
            Self::OrderedList(item) => &item.indented_text.text,
            Self::UnorderedList(item) | Self::TaskList(item) => &item.text,
            _ => return Vec::new(),
        };
        let mut offset = 0;
        let mut links = Vec::new();
        for fragment in fragments {
            let start = offset;
            offset += if byte_indices {
                fragment.text.len()
            } else {
                fragment.text.chars().count()
            };
            if start != offset
                && let Some(link) = &fragment.link
            {
                links.push((start..offset, link.clone()));
            }
        }
        links
    }
}

#[derive(Clone)]
pub struct FormattedText {
    pub lines: Vec<FormattedTextLine>,
}

impl FormattedText {
    /// O(lines). Move the supplied lines into a contiguous buffer.
    pub fn new(lines: impl IntoIterator<Item = FormattedTextLine>) -> Self {
        Self {
            lines: lines.into_iter().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::borrow::Cow;

    #[test]
    fn names_remain_inert_and_keep_their_spelling() {
        fn display_line(text: impl Into<Cow<'static, str>>) -> FormattedTextLine {
            FormattedTextLine::Line(vec![FormattedTextFragment::plain_text(text.into())])
        }

        let name = "[read](file:///target) ![image](https://invalid.example)";
        let mut line = display_line(name);
        line.set_weight(Some(CustomWeight::Semibold));
        assert!(line.hyperlinks(false).is_empty());
        assert!(matches!(line, FormattedTextLine::Line(ref fragments)
            if matches!(fragments.as_slice(), [f] if f.text == name
                && f.styles.weight == Some(CustomWeight::Semibold))));
    }

    #[test]
    fn explicit_links_have_correct_unicode_ranges() {
        let linked = |label: &str| FormattedTextFragment {
            link: Some(Hyperlink::Action(Arc::new(7u32))),
            ..FormattedTextFragment::plain_text(label)
        };
        let line = FormattedTextLine::OrderedList(OrderedItem {
            number: Some(1),
            indented_text: IndentedText {
                indent_level: 0,
                text: vec![
                    FormattedTextFragment::plain_text("🌿"),
                    linked(""),
                    linked("e\u{301}"),
                    linked("漢"),
                ],
            },
        });
        let links = line.hyperlinks(false);
        assert!(
            matches!(links.as_slice(), [(a, Hyperlink::Action(action)), (b, _)]
            if *a == (1..3) && *b == (3..4) && action.as_any().downcast_ref::<u32>() == Some(&7))
        );
        assert!(matches!(line.hyperlinks(true).as_slice(), [(a, _), (b, _)]
            if *a == (4..7) && *b == (7..10)));
    }

    #[test]
    fn presentation_changes_preserve_links_and_literal_blocks() {
        let fragments = vec![FormattedTextFragment {
            link: Some(Hyperlink::Url("https://invalid.example".into())),
            ..FormattedTextFragment::plain_text("字")
        }];
        let item = IndentedText {
            indent_level: 1,
            text: fragments.clone(),
        };
        let mut document = FormattedText::new([
            FormattedTextLine::Heading(Heading {
                heading_size: 2,
                text: fragments,
            }),
            FormattedTextLine::UnorderedList(item.clone()),
            FormattedTextLine::TaskList(item.clone()),
            FormattedTextLine::OrderedList(OrderedItem {
                number: None,
                indented_text: item,
            }),
            FormattedTextLine::CodeBlock(CodeBlock {
                code: "[]()".into(),
            }),
        ]);
        for line in &mut document.lines {
            line.set_weight(Some(CustomWeight::Bold));
            let links = line.hyperlinks(false);
            match line {
                FormattedTextLine::CodeBlock(block) => {
                    assert!(links.is_empty());
                    assert_eq!(block.code, "[]()");
                }
                _ => assert!(matches!(links.as_slice(), [(range, Hyperlink::Url(url))]
                    if *range == (0..1) && url == "https://invalid.example")),
            }
        }
    }

    #[test]
    fn table_projection_preserves_empty_fields() {
        let table = Table {
            rows: vec![vec!["A".into(), String::new()], vec![], vec!["B".into()]],
        };
        assert_eq!(table.to_plain_text(), "A\t\n\nB");
    }
}
