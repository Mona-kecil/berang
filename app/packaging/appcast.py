#!/usr/bin/env python3
"""Edits the update feed that the Mac's Sparkle and Windows' WinSparkle both read, and says which item each picks.

Sparkle skips an item whose enclosure names another system in `sparkle:os`. WinSparkle takes an enclosure with no
`sparkle:os` as its own, unless the item's `sparkle:minimumSystemVersion` is above Windows' 10.0, which every Mac
item's is. So today WinSparkle skips the Mac's item for that reason, and the name is what keeps it skipped if the field
goes away. `mark-macos` names the Mac's system, `add-windows` adds the Windows item, `pick` runs both programs'
rules on a feed (model/Update.tla, SkipOtherOs), and `outranks` says whether a new build is newer than what a feed
offers a system. Each edit drops the old signature comments: sign the feed again
afterward with Sparkle's `sign_update`.
"""

import argparse
import email.utils
import sys
import xml.etree.ElementTree as ET

SPARKLE = "http://www.andymatuschak.org/xml-namespaces/sparkle"
ET.register_namespace("sparkle", SPARKLE)
OS = f"{{{SPARKLE}}}os"
VERSION = f"{{{SPARKLE}}}version"
SHORT_VERSION = f"{{{SPARKLE}}}shortVersionString"
SIGNATURE = f"{{{SPARKLE}}}edSignature"
ARGUMENTS = f"{{{SPARKLE}}}installerArguments"
MINIMUM_SYSTEM = f"{{{SPARKLE}}}minimumSystemVersion"

# The installer is 64-bit only. A Windows process on ARM runs it emulated, as x64.
WINDOWS = "windows-x64"
# Silent, so Windows' update window is the only one; /LAUNCH=1 opens Berang again afterward (berang.iss).
WINDOWS_ARGUMENTS = "/SILENT /SUPPRESSMSGBOXES /CLOSEAPPLICATIONS /LAUNCH=1"


def load(path):
    return ET.parse(path)


def save(tree, path):
    ET.indent(tree, space="    ")
    tree.write(path, encoding="utf-8", xml_declaration=True)


def enclosures(item):
    return item.findall("enclosure")


def mark_macos(tree):
    """Names the Mac's system on every enclosure that names none."""
    for item in tree.getroot().iter("item"):
        for enclosure in enclosures(item):
            enclosure.attrib.setdefault(OS, "macos")


def add_windows(tree, version, url, signature, length):
    """Adds the Windows item for `version`, in place of an earlier one for the same version."""
    channel = tree.getroot().find("channel")
    for item in list(channel.iter("item")):
        if any(e.get(OS, "").startswith("windows") for e in enclosures(item)) and (
            item.findtext(VERSION) == version
        ):
            channel.remove(item)
    item = ET.SubElement(channel, "item")
    ET.SubElement(item, "title").text = version
    ET.SubElement(item, "pubDate").text = email.utils.formatdate(usegmt=False)
    ET.SubElement(item, VERSION).text = version
    ET.SubElement(item, SHORT_VERSION).text = version
    ET.SubElement(
        item,
        "enclosure",
        {
            "url": url,
            "length": str(length),
            "type": "application/octet-stream",
            OS: WINDOWS,
            SIGNATURE: signature,
            ARGUMENTS: WINDOWS_ARGUMENTS,
        },
    )


def kind(part):
    return "." if part[0] == "." else "n" if part[0].isdigit() else "s"


def split_version(version):
    """Sparkle's and WinSparkle's standard comparator: runs of digits, runs of letters, and periods."""
    parts = []
    for char in version:
        if parts and char != "." and kind(parts[-1]) == kind(char):
            parts[-1] += char
        else:
            parts.append(char)
    return parts


def compare(a, b):
    """-1, 0, or 1, as WinSparkle's `CompareVersions` and Sparkle's `SUStandardVersionComparator` order them."""
    left, right = split_version(a), split_version(b)
    for x, y in zip(left, right):
        if kind(x) == kind(y):
            if kind(x) == "s" and x != y:
                return -1 if x < y else 1
            if kind(x) == "n" and int(x) != int(y):
                return -1 if int(x) < int(y) else 1
        elif kind(x) != "s" and kind(y) == "s":
            return 1
        elif kind(x) == "s" and kind(y) != "s":
            return -1
        else:
            return 1 if kind(x) == "n" else -1
    if len(left) == len(right):
        return 0
    longer, sign = (left, 1) if len(left) > len(right) else (right, -1)
    missing = kind(longer[min(len(left), len(right))])
    return -sign if missing == "s" else sign


def for_this_system(system, enclosure_os):
    """Whether a program on `system` takes an enclosure that names `enclosure_os`."""
    if system == "macos":
        # Sparkle: no system means the Mac; any other name is skipped.
        return enclosure_os in (None, "macos")
    # WinSparkle: no system means any system, so it takes the Mac's unmarked zip.
    return enclosure_os in (None, "windows", WINDOWS)


def windows_runs(minimum):
    """Whether WinSparkle takes an item that asks for `minimum` as the system version, as Windows 10 and 11 report it.

    WinSparkle checks the major and the minor number each against 10.0, so even `10.15` fails.
    """
    numbers = [int(n) for n in minimum.split(".") if n.isdigit()][:2]
    if not numbers:
        return True
    return numbers[0] <= 10 and (numbers[1] if len(numbers) > 1 else 0) == 0


def pick(tree, system, current):
    """The enclosure URL the program on `system` offers a build at version `current`, or None.

    Both programs keep the newest of the items made for them, and offer it only if it is newer than the running build.
    """
    best = None
    for item in tree.getroot().iter("item"):
        if system == "windows" and not windows_runs(item.findtext(MINIMUM_SYSTEM) or ""):
            continue
        mine = [e for e in enclosures(item) if for_this_system(system, e.get(OS))]
        version = item.findtext(VERSION)
        if mine and version and (best is None or compare(version, best[0]) > 0):
            best = (version, mine[0].get("url"))
    if best and compare(best[0], current) > 0:
        return best[1]
    return None


def newest(tree, system):
    """The build number and version of the newest item `system` takes, or None."""
    best = None
    for item in tree.getroot().iter("item"):
        build = item.findtext(VERSION)
        if build and any(for_this_system(system, e.get(OS)) for e in enclosures(item)):
            if best is None or compare(build, best[0]) > 0:
                best = (build, item.findtext(SHORT_VERSION) or build)
    return best


def outranks(tree, system, build, version):
    """Why a new build `build`, shown as `version`, would not update copies of the newest one in the feed, or None.

    Sparkle compares build numbers, and shows the version. A version that is not higher would offer an update that
    looks like a downgrade.
    """
    live = newest(tree, system)
    if live is None:
        return None
    if compare(build, live[0]) <= 0:
        return f"build {build} is not above the live build {live[0]}"
    if compare(version, live[1]) <= 0:
        return f"version {version} is not above the live version {live[1]}"
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    mark = commands.add_parser("mark-macos")
    mark.add_argument("feed")
    add = commands.add_parser("add-windows")
    add.add_argument("feed")
    add.add_argument("--version", required=True)
    add.add_argument("--url", required=True)
    add.add_argument("--signature", required=True)
    add.add_argument("--length", required=True, type=int)
    choose = commands.add_parser("pick")
    choose.add_argument("feed")
    choose.add_argument("--system", choices=["macos", "windows"], required=True)
    choose.add_argument("--current", required=True)
    choose.add_argument("--expect", help="a file name the pick must end with, or `none`")
    rank = commands.add_parser("outranks")
    rank.add_argument("feed")
    rank.add_argument("--system", choices=["macos", "windows"], required=True)
    rank.add_argument("--build", required=True)
    rank.add_argument("--version", required=True)
    args = parser.parse_args()

    tree = load(args.feed)
    if args.command == "mark-macos":
        mark_macos(tree)
        save(tree, args.feed)
    elif args.command == "add-windows":
        add_windows(tree, args.version, args.url, args.signature, args.length)
        save(tree, args.feed)
    elif args.command == "outranks":
        problem = outranks(tree, args.system, args.build, args.version)
        if problem:
            sys.exit(problem)
        print(f"build {args.build} and version {args.version} are above the live ones")
    else:
        url = pick(tree, args.system, args.current)
        print(url or "none")
        if args.expect and not (
            url is None if args.expect == "none" else url and url.endswith(args.expect)
        ):
            sys.exit(f"{args.system} at {args.current} picked {url}, not {args.expect}")


if __name__ == "__main__":
    main()
