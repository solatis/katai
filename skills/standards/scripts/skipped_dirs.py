"""The directories that the step check and the part list both leave out.

For a git range, check_steps.py names on stderr each of these directories
that holds a changed file, and change_parts.py puts no file under one of them
into a part. Both import the set from here, so no reader gets a file that the
step check reports as skipped.
"""

# Version control data, build output, vendored code and virtual environments,
# which a reader does not review.
SKIP_DIRS = frozenset({".git", "target", "node_modules", "vendor", "thirdparty",
                       "third_party", "build", "dist", ".env", "venv"})
