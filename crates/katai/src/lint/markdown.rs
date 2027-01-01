//! The read of a Markdown text into the parts that the linter checks. A part on which there
//! can be a diagnostic comes with its line.

use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, LinkType, OffsetIter, Options, Parser, Tag, TagEnd};

/// A heading, as `## Tests`.
#[derive(Debug)]
pub struct Heading {
    pub line: usize,
    /// The number of `#` in front of it. A heading that is underlined has the level 1 for `=`
    /// and 2 for `-`.
    pub level: HeadingLevel,
    pub text: String,
}

/// A cell of a table.
#[derive(Debug)]
pub struct TableCell {
    pub text: String,
    /// The text of each piece of code in it, as `a.rs` of `` `a.rs` and its tests ``.
    pub code_spans: Vec<String>,
}

/// A row of a table below its columns.
#[derive(Debug)]
pub struct TableRow {
    pub line: usize,
    /// One cell for each column, also where the row has fewer.
    pub cells: Vec<TableCell>,
}

/// A table.
#[derive(Debug)]
pub struct Table {
    pub line: usize,
    pub columns: Vec<String>,
    pub rows: Vec<TableRow>,
}

/// A part of a text that the linter tells from the others.
#[derive(Debug)]
pub enum MarkdownBlock {
    Heading(Heading),
    Table(Table),
    /// The text of a paragraph.
    Paragraph(String),
}

/// Finds the line of a place in a text.
struct LineFinder {
    /// The byte at which each line starts.
    starts: Vec<usize>,
}

impl LineFinder {
    fn new(text: &str) -> Self {
        let after_line_feeds = text.match_indices('\n').map(|(i, _)| i + 1);
        Self {
            starts: std::iter::once(0).chain(after_line_feeds).collect(),
        }
    }

    /// Returns the number of the line, from 1, in which `range` starts.
    fn line_of(&self, range: &Range<usize>) -> usize {
        self.starts.partition_point(|start| *start <= range.start)
    }
}

/// Reads `text` as Markdown. Each part comes with its place in the text.
fn parse_events(text: &str) -> OffsetIter<'_> {
    let options = Options::ENABLE_TABLES
        // Without it the mark of a footnote, as `[^1]`, can read as a link.
        | Options::ENABLE_FOOTNOTES
        // Without it the lines between two `---` at the top read as a heading.
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    Parser::new_ext(text, options).into_offset_iter()
}

/// Lists the headings, the tables and the paragraphs of `text` in their order. What looks
/// like one in a block of code is none. The text of a list is left out where no blank line
/// stands between its items, because it is no paragraph then.
pub fn parse_markdown_blocks(text: &str) -> Vec<MarkdownBlock> {
    let finder = LineFinder::new(text);
    let mut blocks = Vec::new();
    // The text since the start of the heading, the paragraph or the cell that is open.
    let mut words = String::new();
    // The pieces of code in it.
    let mut code_spans = Vec::new();
    // The cells of the row that is open.
    let mut cells = Vec::new();
    for (event, range) in parse_events(text) {
        match event {
            Event::Start(Tag::Heading { .. } | Tag::Paragraph | Tag::TableCell) => {
                words.clear();
                code_spans.clear();
            }
            Event::Text(t) => words.push_str(&t),
            Event::Code(t) => {
                words.push_str(&t);
                code_spans.push(t.into_string());
            }
            Event::SoftBreak | Event::HardBreak => words.push(' '),
            Event::End(TagEnd::Heading(level)) => blocks.push(MarkdownBlock::Heading(Heading {
                line: finder.line_of(&range),
                level,
                text: words.trim().to_owned(),
            })),
            Event::End(TagEnd::Paragraph) => {
                blocks.push(MarkdownBlock::Paragraph(words.trim().to_owned()));
            }
            Event::Start(Tag::Table(_)) => blocks.push(MarkdownBlock::Table(Table {
                line: finder.line_of(&range),
                columns: Vec::new(),
                rows: Vec::new(),
            })),
            Event::End(TagEnd::TableCell) => cells.push(TableCell {
                text: words.trim().to_owned(),
                code_spans: std::mem::take(&mut code_spans),
            }),
            Event::End(end @ (TagEnd::TableHead | TagEnd::TableRow)) => {
                let Some(MarkdownBlock::Table(table)) = blocks.last_mut() else {
                    unreachable!("the parser gives a row only inside a table");
                };
                let cells = std::mem::take(&mut cells);
                if end == TagEnd::TableHead {
                    table.columns = cells.into_iter().map(|c| c.text).collect();
                } else {
                    let line = finder.line_of(&range);
                    table.rows.push(TableRow { line, cells });
                }
            }
            _ => {}
        }
    }
    blocks
}

/// A link or an image, as `[the overview](doc/overview.md#words)`.
#[derive(Debug)]
pub struct MarkdownLink {
    pub line: usize,
    /// Where it leads, as the text has it. An email address in angle brackets has the scheme
    /// `mailto:` in front.
    pub target: String,
    pub text: String,
}

/// Lists the links and the images of `text` in the order of their ends, so an image in a link
/// comes before the link. What looks like one in code is none.
pub fn parse_markdown_links(text: &str) -> Vec<MarkdownLink> {
    let finder = LineFinder::new(text);
    let mut links = Vec::new();
    // The links that are open. A link can hold an image, and the words of the image then
    // belong to both.
    let mut open: Vec<MarkdownLink> = Vec::new();
    for (event, range) in parse_events(text) {
        match event {
            Event::Start(
                Tag::Link {
                    link_type,
                    dest_url,
                    ..
                }
                | Tag::Image {
                    link_type,
                    dest_url,
                    ..
                },
            ) => open.push(MarkdownLink {
                line: finder.line_of(&range),
                target: match link_type {
                    LinkType::Email => format!("mailto:{dest_url}"),
                    _ => dest_url.into_string(),
                },
                text: String::new(),
            }),
            Event::Text(t) | Event::Code(t) => {
                for link in &mut open {
                    link.text.push_str(&t);
                }
            }
            Event::End(TagEnd::Link | TagEnd::Image) => links.extend(open.pop()),
            _ => {}
        }
    }
    links
}

/// Returns the HTML of `text`, each piece on a line of its own.
pub fn collect_html(text: &str) -> String {
    parse_events(text)
        .filter_map(|(event, _)| match event {
            Event::Html(html) | Event::InlineHtml(html) => Some(format!("{html}\n")),
            _ => None,
        })
        .collect()
}
