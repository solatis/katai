// Temporary: no command calls the folders yet. The commands that read and
// write katai's folders replace this attribute. Once every item of the
// module has a caller, `expect` warns, and clippy's `-D warnings` turns the
// warning into a failed build.
#[expect(dead_code, reason = "no command calls the folders yet")]
mod folders;

fn main() {}
