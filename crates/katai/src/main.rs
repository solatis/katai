// Temporary: no command calls a module of this list yet. Each pair of
// attributes is removed with the first commands that call its module. Once
// every item of a module has a caller, `expect` warns, and clippy's
// `-D warnings` turns the warning into a failed build.
// The test build allows dead code and expects none, because there the
// tests may call every item of a module, and an `expect` that finds no
// dead code fails.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no command calls the events yet")
)]
#[cfg_attr(test, allow(dead_code))]
mod event;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no command calls the folders yet")
)]
#[cfg_attr(test, allow(dead_code))]
mod folders;
#[cfg_attr(not(test), expect(dead_code, reason = "no command calls the log yet"))]
#[cfg_attr(test, allow(dead_code))]
mod log;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no command calls the settings yet")
)]
#[cfg_attr(test, allow(dead_code))]
mod settings;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no command calls the state yet")
)]
#[cfg_attr(test, allow(dead_code))]
mod state;

fn main() {}
