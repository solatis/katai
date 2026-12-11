// Temporary: no command calls the folders or the settings yet. Each
// attribute goes with the first commands that call its module. Once every
// item of a module has a caller, `expect` warns, and clippy's `-D warnings`
// turns the warning into a failed build.
#[expect(dead_code, reason = "no command calls the folders yet")]
mod folders;
#[expect(dead_code, reason = "no command calls the settings yet")]
mod settings;

fn main() {}
