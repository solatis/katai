# crates/katai/fixtures/

The curated logs that the tests read, one file per case.

| File                                       | What                                                            | When to open                                            |
| ------------------------------------------ | --------------------------------------------------------------- | ------------------------------------------------------- |
| `README.md`                                | How a test may use a fixture                                    | Before you write a test that opens a fixture as a log   |
| `.gitattributes`                           | Keeps a checkout from rewriting the line ends of the logs       | Adding a fixture that is no `.jsonl` file               |
| `logs/empty.jsonl`                         | A log without a line                                            | Testing a log without an event                          |
| `logs/missing-file.jsonl`                  | An event that names a file which is gone                        | Testing the warning of a missing file                   |
| `logs/three-versions-of-a-test-kind.jsonl` | One kind in three versions, which exists only in the tests      | Testing how an old version of a kind is read            |
| `logs/truncated-mid-line.jsonl`            | A log that ends in the middle of a line                         | Testing what a crash in a write leaves                  |
| `logs/unknown-kind.jsonl`                  | A line of a kind that katai does not have                       | Testing a log with a kind that this katai does not know |
| `logs/unreadable-line.jsonl`               | A second line that is no JSON, and a last line that a crash cut | Testing which line an error names, or a damaged unit    |
| `logs/whole-json-no-line-feed.jsonl`       | A last line that is whole and has no line feed                  | Testing what a crash before the line feed leaves        |
