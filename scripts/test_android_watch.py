#!/usr/bin/env python3
"""Tests of `android_watch.py`: python scripts/test_android_watch.py"""

import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import android_watch as watch  # noqa: E402


class Watch(unittest.TestCase):
    def test_the_version_is_read_from_the_page(self):
        page = 'x,null,[[["359.24 - Stable"]],[[[36]],[[[24,"7.0"]]]]],null'
        self.assertEqual(watch.version_of(page), "359.24")
        self.assertEqual(watch.version_of('[[["360.5"]]'), "360.5")

    def test_a_page_without_one_clear_version_gives_none(self):
        for page in ["", '[[["Varies with device"]]', '[[["359.24"]] [[["360.1"]]']:
            self.assertIsNone(watch.version_of(page), page)

    def test_only_a_listed_version_counts_as_tried(self):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "tried.txt")
            with open(path, "w", encoding="utf-8") as f:
                f.write("# 360.1: not this\n359.24  # emulator\n")
            self.assertTrue(watch.tried("359.24", path))
            self.assertFalse(watch.tried("360.1", path))
            self.assertFalse(watch.tried("359.2", path))

    def test_the_title_is_read_back(self):
        for known in (True, False):
            title = watch.report("360.5", known)["title"]
            self.assertEqual(watch.closed(title)["version"], "360.5")
        for title in ["Discord build 2.0.102223 (macOS): 1/2", "a Discord build 360.5 (Android):", ""]:
            self.assertEqual(watch.closed(title)["version"], "", title)

    def test_a_strange_version_is_refused(self):
        with self.assertRaises(SystemExit):
            watch.report("360.5; echo", False)


if __name__ == "__main__":
    unittest.main()
