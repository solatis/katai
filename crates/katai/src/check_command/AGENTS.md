# crates/katai/src/check_command/

The tests of `src/check_command.rs`.

| File       | What                                                                                                                                                                                                                                                                                                                          | When to open                                                                                  |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| `tests.rs` | The runs of `katai check` through a real server and a real repository: what a reader, the subagent that makes a check, gets, the calls that are refused, and the calls that wait for each other. It also declares checks that only the tests have, because no check of katai has to run by some of the rules that katai knows | Testing what a command of `katai check` writes, refuses or waits for, using a check in a test |
