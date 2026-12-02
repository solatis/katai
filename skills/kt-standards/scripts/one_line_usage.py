"""The argument parser of the scripts of the standards, which reports a usage
error as each script reports every other error."""

import argparse
import os
import sys


class OneLineParser(argparse.ArgumentParser):
    """An argument parser that reports a usage error as one line
    `<script>: <reason>` on stderr and exits 2, where `<script>` is its `prog`
    without `.py`."""

    def error(self, message):
        print("%s: %s" % (os.path.splitext(self.prog)[0], message), file=sys.stderr)
        sys.exit(2)
