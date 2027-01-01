//! The check of the links of a Markdown document.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;
use url::Url;

use crate::lint::markdown::{
    MarkdownBlock, MarkdownLink, collect_html, parse_markdown_blocks, parse_markdown_links,
};
use crate::lint::{LintDiagnostic, LintRule};

/// A link of a document that leads to a path.
#[derive(Debug)]
pub struct LinkTarget {
    pub path: PathBuf,
    /// What stands behind the `#`, decoded, where it names a place in a Markdown file.
    pub anchor: Option<String>,
    link: MarkdownLink,
}

/// What is there of the targets of a document's links.
#[derive(Debug, Default)]
pub struct ExistingLinkTargets {
    pub paths: BTreeSet<PathBuf>,
    /// The ids of the headings and the anchors of each Markdown file to which a link with an
    /// anchor leads.
    pub anchor_ids: BTreeMap<PathBuf, BTreeSet<String>>,
}

/// Says whether the name of `path` is that of a Markdown file.
pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

/// Finds the path to which `link` of the document at `file` leads. Returns `None` for a link
/// that leads to no path, or to one that katai cannot know.
fn resolve_link(
    file: &Path,
    link: MarkdownLink,
    repository_root: Option<&Path>,
) -> Option<LinkTarget> {
    // A link to the web would need the network, which the linter does not use. Only a target
    // with a scheme, such as `https:`, is a URL by itself, and `//host/a` takes the scheme of
    // its page.
    if Url::parse(&link.target).is_ok() || link.target.starts_with("//") {
        return None;
    }
    // A target that starts with `/` leads to the root of the repository, as GitHub reads it.
    // Outside a repository nothing says what it means.
    let url = match link.target.strip_prefix('/') {
        Some(below) => Url::from_directory_path(repository_root?).ok()?.join(below),
        None => Url::from_file_path(file).ok()?.join(&link.target),
    }
    .ok()?;
    let path = url.to_file_path().ok()?;
    // Only the page of a Markdown file has places that its text makes. In `main.rs#L143`, and
    // in `a.md?plain=1#L143`, which shows the source of the file, the host makes them. `#` and
    // `#top` lead to the top of any page.
    let anchor = url
        .fragment()
        .filter(|f| is_markdown(&path) && url.query().is_none() && !matches!(*f, "" | "top"))
        .map(|f| percent_decode_str(f).decode_utf8_lossy().into_owned());
    Some(LinkTarget { path, anchor, link })
}

/// Lists where the links of the document `text` at `file` lead. A link to the web is left out.
/// `repository_root` is `None` outside a repository.
pub fn collect_link_targets(
    file: &Path,
    text: &str,
    repository_root: Option<&Path>,
) -> Vec<LinkTarget> {
    parse_markdown_links(text)
        .into_iter()
        .filter_map(|link| resolve_link(file, link, repository_root))
        .collect()
}

/// Returns the value of the attribute `name` of an HTML tag, whose text without its angle
/// brackets is `tag`.
fn find_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    // We go from one attribute to the next, because a value can hold `id=5` too.
    let mut rest = tag;
    while let Some((before, after)) = rest.split_once('=') {
        let after = after.trim_start();
        let (value, behind) = match after.chars().next()? {
            quote @ ('"' | '\'') => after[1..].split_once(quote)?,
            _ => after.split_once(char::is_whitespace).unwrap_or((after, "")),
        };
        let key = before.split_whitespace().next_back();
        if key.is_some_and(|key| key.eq_ignore_ascii_case(name)) {
            return Some(value);
        }
        rest = behind;
    }
    None
}

/// Makes the id of a heading with the text `heading` as GitHub does: in lower case, with a
/// hyphen for each space and without punctuation other than `-` and `_`, so `What's new?` gives
/// `whats-new`.
fn format_heading_id(heading: &str) -> String {
    heading
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Lists the ids to which a link into the document `text` can lead: those of its headings and
/// those of its HTML.
pub fn collect_anchor_ids(text: &str) -> BTreeSet<String> {
    let html = collect_html(text);
    let tags = html.split('<').filter_map(|t| t.split('>').next());
    let mut ids: BTreeSet<String> = tags
        .flat_map(|tag| {
            // An old form of an anchor is `<a name="words">`.
            let element = tag.split_whitespace().next().unwrap_or_default();
            let name = find_attribute(tag, "name").filter(|_| element.eq_ignore_ascii_case("a"));
            [find_attribute(tag, "id"), name]
        })
        .flatten()
        .map(str::to_owned)
        .collect();
    let mut of_headings = BTreeSet::new();
    for block in parse_markdown_blocks(text) {
        let MarkdownBlock::Heading(heading) = block else {
            continue;
        };
        // The second heading with the text `Tests` has the id `tests-1`.
        let id = format_heading_id(&heading.text);
        let numbered = (1..).map(|n| format!("{id}-{n}"));
        let free = std::iter::once(id.clone())
            .chain(numbered)
            .find(|id| !of_headings.contains(id));
        of_headings.extend(free);
    }
    ids.append(&mut of_headings);
    ids
}

/// Returns the number of the decision record at `path`, as `0021`, or `None` where no record
/// is there. A record is a file in a folder `adr` whose name starts with four digits.
fn record_number(path: &Path) -> Option<&str> {
    let folder = path.parent()?.file_name()?;
    let number = path.file_name()?.to_str()?.get(..4)?;
    (folder == "adr" && number.bytes().all(|b| b.is_ascii_digit())).then_some(number)
}

/// Checks the links `targets` of the document at `file`. A link gets one diagnostic at most,
/// on the first of these that is wrong: its path, its anchor and the number in its text.
pub fn check_document(
    file: &Path,
    targets: &[LinkTarget],
    existing: &ExistingLinkTargets,
) -> Vec<LintDiagnostic> {
    let check_target = |t: &LinkTarget| {
        let MarkdownLink { target, text, .. } = &t.link;
        if !existing.paths.contains(&t.path) {
            let message = format!("the link `{target}` leads to no file and no folder");
            return Some((LintRule::DeadLink, message));
        }
        if let Some(anchor) = &t.anchor
            && !existing
                .anchor_ids
                .get(&t.path)
                .is_some_and(|ids| ids.contains(anchor))
        {
            let message = format!("the link `{target}` leads to no heading and no HTML anchor");
            return Some((LintRule::BrokenAnchor, message));
        }
        // Another text, such as the name of the record, makes no claim about the number.
        let is_number = text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit());
        let number = record_number(&t.path).filter(|n| is_number && n != text)?;
        let message = format!("the link has the text `{text}` and leads to the record {number}");
        Some((LintRule::WrongRecordNumber, message))
    };
    targets
        .iter()
        .filter_map(|t| {
            let (rule, message) = check_target(t)?;
            Some(LintDiagnostic::new(file, t.link.line, rule, message))
        })
        .collect()
}
