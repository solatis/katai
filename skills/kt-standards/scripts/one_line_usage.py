"""The argument parser of the scripts of the standards, which reports a usage
error as each script reports every other error."""

import argparse
import os
import sys


class OneLineParser(argparse.ArgumentParser):
    """An argument parser that reports a usage error as one line
    `<script>: <reason>` on stderr and exits 2, where `<script>` is the name
    of the script without `.py`."""

    def error(self, message):
        # argparse gives the parser of a sub-command the `prog` of its script
        # and the sub-command's name, such as `reader_task.py audit`, so the
        # script's name is the first word.
        script = os.path.splitext(self.prog.split()[0])[0]
        print("%s: %s" % (script, message), file=sys.stderr)
        sys.exit(2)
