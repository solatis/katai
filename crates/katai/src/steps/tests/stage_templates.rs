//! The test of the files below `stages/`, the templates of the stage texts.

use std::fs;
use std::path::{Path, PathBuf};

/// Returns the path of each file below `folder`.
fn files_below(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .expect("the folder is readable")
        .map(|entry| entry.expect("an entry of the folder is readable").path())
        .flat_map(|path| {
            if path.is_dir() {
                files_below(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

/// Checks that a template holds no block but a loop, because the stage's
/// definition decides which case holds, and a text does not (ADR-10).
/// A condition inside a loop's tag or a value passes, as in
/// `{% for p in pulls if p.open %}`, and is left to the review of a change.
#[test]
fn a_template_holds_no_block_but_a_loop() {
    for path in files_below(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stages")) {
        let text = fs::read_to_string(&path).expect("a file below `stages/` is readable text");
        for block in text.split("{%").skip(1) {
            // A `-`, `+` or `~` beside the mark only trims the space there.
            let block = block.trim_start_matches(['-', '+', '~', ' ']);
            assert!(
                block.starts_with("for ") || block.starts_with("endfor"),
                "{}: {block}",
                path.display()
            );
        }
    }
}
