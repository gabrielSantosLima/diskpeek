#!/usr/bin/env python3
"""Read an ncdu JSON export and print the scan totals as JSON.

Usage: parse-ncdu.py <export.json>

The ncdu export format represents a directory as an array whose first element
is the directory info block, followed by its children: a child directory is
another array, a file is an info object.
"""
import json
import sys


def walk(node):
    total = 0
    files = 0
    folders = 0
    for child in node[1:]:
        if isinstance(child, list):
            size, child_files, child_folders = walk(child)
            total += size
            files += child_files
            folders += child_folders + 1
        else:
            total += child.get("asize", 0)
            files += 1
    return total, files, folders


with open(sys.argv[1], encoding="utf-8", errors="surrogateescape") as handle:
    data = json.load(handle)

size, files, folders = walk(data[3])
print(json.dumps({"bytes": size, "files": files, "folders": folders}))
