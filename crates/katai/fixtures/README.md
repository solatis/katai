# The rules of the fixtures

- Copy a log of `logs/` into a temporary folder before a test opens it as a
  log. The open may truncate the file, which would change the fixture for
  every later run. A test inside the crate copies it with `copy_fixture` of
  `src/event/tests.rs`, which a test in `tests/` cannot call. A test that
  only reads the lines may read the fixture in place.
