// Temporary: no command calls the folders yet. The attribute goes with the
// first commands that read and write katai's folders. Once every item of the
// module has a caller, `expect` warns, and clippy's `-D warnings` turns the
// warning into a failed build.
#[expect(dead_code, reason = "no command calls the folders yet")]
mod folders;

fn main() {}
