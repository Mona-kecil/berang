import io
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

import appcast

# What Sparkle's generate_appcast writes for the Mac's zip, signed with a throwaway key: build 123 is version 0.2.0, and
# there is no `sparkle:os`.
MAC_FEED = (Path(__file__).parent / "fixtures" / "mac-appcast.xml").read_text()

SETUP = "https://example.test/v0.2.0/Berang-Setup.exe"


def feed(*, mark=True, windows=True, minimum=True):
    tree = ET.parse(io.StringIO(MAC_FEED))
    if not minimum:
        for item in tree.getroot().iter("item"):
            for field in item.findall(appcast.MINIMUM_SYSTEM):
                item.remove(field)
    if mark:
        appcast.mark_macos(tree)
    if windows:
        appcast.add_windows(tree, "0.2.0", SETUP, "win", 1000)
    return tree


class WhichItemEachSystemPicks(unittest.TestCase):
    def test_the_mac_picks_its_zip_and_windows_its_installer(self):
        tree = feed()
        self.assertEqual(appcast.pick(tree, "macos", "100"), "https://github.com/Mona-kecil/berang/releases/download/v0.2.0/Berang.zip")
        self.assertEqual(appcast.pick(tree, "windows", "0.1.0"), SETUP)

    def test_a_build_that_is_current_is_offered_nothing(self):
        tree = feed()
        self.assertIsNone(appcast.pick(tree, "macos", "123"))
        self.assertIsNone(appcast.pick(tree, "windows", "0.2.0"))
        self.assertIsNone(appcast.pick(tree, "windows", "0.10.0"))

    def test_windows_never_takes_the_macs_zip_even_when_its_build_number_is_higher(self):
        # Build 123 sorts above 9.9.9, so an unfiltered WinSparkle would offer the zip. Take away the Mac's minimum
        # system version, so that only the name keeps the zip from Windows.
        for minimum in (True, False):
            self.assertIsNone(appcast.pick(feed(minimum=minimum), "windows", "9.9.9"))

    def test_the_mac_never_takes_the_windows_installer(self):
        tree = feed()
        for build in ("1", "122"):
            self.assertTrue(appcast.pick(tree, "macos", build).endswith("Berang.zip"))
        # Even an installer with a higher number than the zip stays out of the Mac's way.
        windows = tree.getroot().find("channel").findall("item")[-1]
        windows.find(appcast.VERSION).text = "999"
        self.assertTrue(appcast.pick(tree, "macos", "122").endswith("Berang.zip"))
        self.assertIsNone(appcast.pick(tree, "macos", "999"))

    def test_an_unmarked_mac_zip_with_no_minimum_system_is_what_winsparkle_would_take(self):
        # The reason for mark-macos: without the name and without the minimum, Windows is offered the zip.
        unmarked = feed(mark=False, windows=False, minimum=False)
        self.assertTrue(appcast.pick(unmarked, "windows", "0.1.0").endswith("Berang.zip"))
        self.assertIsNone(appcast.pick(feed(windows=False, minimum=False), "windows", "0.1.0"))

    def test_winsparkle_skips_the_macs_item_for_its_minimum_system_even_unmarked(self):
        self.assertIsNone(appcast.pick(feed(mark=False, windows=False), "windows", "0.1.0"))

    def test_which_minimum_systems_windows_meets(self):
        for minimum in ("", "10", "10.0", "10.0.19045"):
            self.assertTrue(appcast.windows_runs(minimum), minimum)
        for minimum in ("11.0", "15.0", "10.15", "10.1"):
            self.assertFalse(appcast.windows_runs(minimum), minimum)

    def test_a_feed_with_only_the_mac_item_offers_windows_nothing(self):
        self.assertIsNone(appcast.pick(feed(windows=False), "windows", "0.0.1"))

    def test_the_newest_item_for_a_system_wins(self):
        tree = feed()
        appcast.add_windows(tree, "0.3.0", "https://example.test/v0.3.0/Berang-Setup.exe", "w3", 1)
        appcast.add_windows(tree, "0.1.5", "https://example.test/v0.1.5/Berang-Setup.exe", "w1", 1)
        self.assertTrue(appcast.pick(tree, "windows", "0.1.0").endswith("v0.3.0/Berang-Setup.exe"))
        self.assertIsNone(appcast.pick(tree, "windows", "0.3.0"))


class EditingTheFeed(unittest.TestCase):
    def test_adding_the_same_windows_version_twice_keeps_one_item(self):
        tree = feed()
        appcast.add_windows(tree, "0.2.0", SETUP, "again", 2000)
        windows = [
            e for e in tree.getroot().iter("enclosure") if e.get(appcast.OS) == appcast.WINDOWS
        ]
        self.assertEqual([e.get(appcast.SIGNATURE) for e in windows], ["again"])

    def test_marking_the_mac_twice_changes_nothing_more(self):
        tree = feed(windows=False)
        appcast.mark_macos(tree)
        self.assertEqual(
            [e.get(appcast.OS) for e in tree.getroot().iter("enclosure")], ["macos"]
        )

    def test_the_windows_item_carries_what_winsparkle_reads(self):
        item = feed().getroot().find("channel").findall("item")[-1]
        enclosure = item.find("enclosure")
        self.assertEqual(item.findtext(appcast.VERSION), "0.2.0")
        self.assertEqual(item.findtext(appcast.SHORT_VERSION), "0.2.0")
        self.assertEqual(enclosure.get("url"), SETUP)
        self.assertEqual(enclosure.get("length"), "1000")
        self.assertEqual(enclosure.get(appcast.SIGNATURE), "win")
        self.assertIn("/LAUNCH=1", enclosure.get(appcast.ARGUMENTS))

    def test_the_saved_feed_keeps_the_sparkle_prefix_and_loses_the_old_signature(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder, "appcast.xml")
            path.write_text(MAC_FEED)
            tree = appcast.load(path)
            appcast.mark_macos(tree)
            appcast.save(tree, path)
            text = path.read_text()
        self.assertIn("xmlns:sparkle=", text)
        self.assertIn("<sparkle:version>123</sparkle:version>", text)
        self.assertNotIn("sparkle-signatures", text)
        self.assertNotIn("sparkle-sign-warning", text)


class ANewReleaseOutranksTheLiveOne(unittest.TestCase):
    """The live feed here is 0.2.0 at build 123, with the Windows installer beside it."""

    def test_a_higher_build_and_version_are_accepted(self):
        self.assertIsNone(appcast.outranks(feed(), "macos", "124", "0.2.1"))

    def test_the_same_or_a_lower_build_is_refused_even_with_a_higher_version(self):
        for build in ("123", "99"):
            self.assertIn("build", appcast.outranks(feed(), "macos", build, "0.3.0"))

    def test_a_version_that_is_not_higher_is_refused_even_with_a_higher_build(self):
        for version in ("0.2.0", "0.1.15"):
            self.assertIn("version", appcast.outranks(feed(), "macos", "500", version))

    def test_the_windows_item_does_not_count_for_the_mac(self):
        tree = feed()
        windows = tree.getroot().find("channel").findall("item")[-1]
        windows.find(appcast.VERSION).text = "999"
        windows.find(appcast.SHORT_VERSION).text = "9.9.9"
        self.assertIsNone(appcast.outranks(tree, "macos", "124", "0.2.1"))

    def test_an_empty_feed_accepts_any_build(self):
        tree = ET.parse(io.StringIO("<rss><channel></channel></rss>"))
        self.assertIsNone(appcast.outranks(tree, "macos", "1", "0.0.1"))


class Versions(unittest.TestCase):
    def test_order(self):
        order = ["0.1.0", "0.1.1", "0.2", "0.2.0", "0.10.0", "1.0rc1", "1.0", "1.0.1", "123"]
        for lower, higher in zip(order, order[1:]):
            self.assertEqual(appcast.compare(lower, higher), -1, (lower, higher))
            self.assertEqual(appcast.compare(higher, lower), 1, (higher, lower))
        self.assertEqual(appcast.compare("1.2.3", "1.2.3"), 0)


if __name__ == "__main__":
    unittest.main()
