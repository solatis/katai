// Temporary: no command calls the folders yet. The commands that read and
// write katai's folders replace this attribute, and `expect` fails the build
// once every item of the module has a caller.
#[expect(dead_code, reason = "no command calls the folders yet")]
mod folders;

fn main() {}
