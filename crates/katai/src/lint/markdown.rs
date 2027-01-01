//! The read of a Markdown text into the parts that the linter checks, each with its line.

use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// A heading, as `## Tests`.
#[derive(Debug)]
pub struct Heading {
    pub line: usize,
    /// The number of `#` in front of it.
    pub level: HeadingLevel,
    pub text: String,
}

/// A row of a table below its columns.
#[derive(Debug)]
pub struct TableRow {
    pub line: usize,
    /// The text of each cell. There is one for each column, also where the row has fewer.
    pub cells: Vec<String>,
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

/// Lists the headings, the tables and the paragraphs of `text` in their order. What looks
/// like one in a block of code is none.
pub fn parse_markdown_blocks(text: &str) -> Vec<MarkdownBlock> {
    let lines = LineFinder::new(text);
    let options = Options::ENABLE_TABLES | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut blocks = Vec::new();
    // The text since the start of the heading, the paragraph or the cell that is open.
    let mut words = String::new();
    // The cells of the row that is open.
    let mut cells = Vec::new();
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { .. } | Tag::Paragraph | Tag::TableCell) => words.clear(),
            Event::Text(t) | Event::Code(t) => words.push_str(&t),
            Event::SoftBreak | Event::HardBreak => words.push(' '),
            Event::End(TagEnd::Heading(level)) => blocks.push(MarkdownBlock::Heading(Heading {
                line: lines.line_of(&range),
                level,
                text: words.trim().to_owned(),
            })),
            Event::End(TagEnd::Paragraph) => {
                blocks.push(MarkdownBlock::Paragraph(words.trim().to_owned()));
            }
            Event::Start(Tag::Table(_)) => blocks.push(MarkdownBlock::Table(Table {
                line: lines.line_of(&range),
                columns: Vec::new(),
                rows: Vec::new(),
            })),
            Event::End(TagEnd::TableCell) => cells.push(words.trim().to_owned()),
            Event::End(end @ (TagEnd::TableHead | TagEnd::TableRow)) => {
                let Some(MarkdownBlock::Table(table)) = blocks.last_mut() else {
                    unreachable!("the parser gives a row only inside a table");
                };
                let cells = std::mem::take(&mut cells);
                if end == TagEnd::TableHead {
                    table.columns = cells;
                } else {
                    let line = lines.line_of(&range);
                    table.rows.push(TableRow { line, cells });
                }
            }
            _ => {}
        }
    }
    blocks
}
