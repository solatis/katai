#!/usr/bin/env python3
"""Keep the earlier versions of the files of a katai unit.

Each stage writes a unit's files under fixed names in the unit's folder, so a
later write replaces the earlier text. At the start of each call for a unit,
a stage's step script calls `keep_versions`, which copies each file of the
unit's folder that changed since its latest copy into a new version folder,
`versions/<number>-<stage>-<step>/`, under its path in the unit folder. The
copy comes before the call or the session acts on its step. So the folder
that the plan stage's call `check` makes holds the unit's plans as the steps
before `check` left them. The files in the unit's folder keep their names
and their newest text, so every stage reads them where it read them before
the versions were kept.
"""

import os
import re
import shutil

# The folder of a unit's folder that holds the kept versions, and the name of
# one version folder: a number of four digits or more, the stage and the
# step, such as `0007-kt-plan-check`.
VERSIONS_FOLDER = "versions"
VERSION_NAME = re.compile(r"([0-9]{4,})-(.+)")


def changed_files(current, kept):
    """Return the paths, in their order, of the files of current whose bytes
    differ from their copy in kept or that kept does not hold. current and
    kept map a path in the unit folder to the file's bytes."""
    # A copy of a file that is gone from the unit folder stays as it is,
    # because no stage removes a file of a unit.
    return [p for p, data in current.items() if kept.get(p) != data]


def next_version_folder(names, stage, step):
    """Return the name of the next version folder among names, the entries of
    the versions folder: the highest number plus one, or 1, in four digits or
    more, then the stage and the step."""
    number = max((int(m.group(1)) for m in map(VERSION_NAME.fullmatch, names) if m),
                 default=0) + 1
    return "%04d-%s-%s" % (number, stage, step)


def read_tree(folder, skip):
    """Return the files below folder, as a mapping from the path below folder,
    with `/` between its parts, to the bytes, leaving out the top-level entry
    named skip. Raises OSError where a file cannot be read."""
    files = {}
    for top, dirs, names in os.walk(folder):
        if top == folder and skip in dirs:
            dirs.remove(skip)
        for name in sorted(names):
            path = os.path.join(top, name)
            with open(path, "rb") as f:
                files[os.path.relpath(path, folder).replace(os.sep, "/")] = f.read()
    return files


def read_unit_files(unit_folder):
    """Return the files of the unit folder outside the versions folder, as a
    mapping from the path in the unit folder to the bytes. Raises OSError
    where a file cannot be read."""
    # The versions folder holds the copies, and a copy of a copy would grow
    # the folder at every step.
    return read_tree(unit_folder, VERSIONS_FOLDER)


def read_version_folders(unit_folder):
    """Return the copies of each version folder of the unit, as a mapping
    from the folder's name to a mapping from the path in the unit folder to
    the bytes. Raises OSError where a copy cannot be read."""
    versions = os.path.join(unit_folder, VERSIONS_FOLDER)
    if not os.path.isdir(versions):
        return {}
    return {name: read_tree(os.path.join(versions, name), None)
            for name in sorted(os.listdir(versions))
            if os.path.isdir(os.path.join(versions, name))}


def latest_copies(folders):
    """Return the latest copy of each file, as a mapping from the path in the
    unit folder to the bytes, from folders, the copies of each version folder
    by its name. A name that is not a version folder is skipped."""
    numbered = sorted((int(m.group(1)), name) for name, m in
                      ((n, VERSION_NAME.fullmatch(n)) for n in folders) if m)
    latest = {}
    # A version folder holds only the files that changed, so the latest copy
    # of a file is in the folder with the highest number that holds it.
    for _, name in numbered:
        latest.update(folders[name])
    return latest


def copy_files(unit_folder, folder_name, paths):
    """Create the version folder folder_name in the unit's versions folder and
    copy each of paths into it, under its path in the unit folder. Raises
    OSError where a file cannot be copied."""
    target = os.path.join(unit_folder, VERSIONS_FOLDER, folder_name)
    for p in paths:
        copy = os.path.join(target, *p.split("/"))
        os.makedirs(os.path.dirname(copy), exist_ok=True)
        shutil.copyfile(os.path.join(unit_folder, *p.split("/")), copy)


def keep_versions(unit_folder, stage, step):
    """Copy each file of the unit folder that changed since its latest copy
    into the next version folder, and return the name of that folder, or None
    where no file changed. Raises OSError where a file cannot be read or
    copied."""
    folders = read_version_folders(unit_folder)
    paths = changed_files(read_unit_files(unit_folder), latest_copies(folders))
    # A call that finds no changed file makes no version folder, so the
    # numbers count the moments where something changed.
    if not paths:
        return None
    name = next_version_folder(list(folders), stage, step)
    copy_files(unit_folder, name, paths)
    return name
