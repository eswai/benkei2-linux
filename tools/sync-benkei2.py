#!/usr/bin/env python3
"""Convert Benkei2's macOS Naginata.yaml into Benkei's Linux naginata.yaml.

Usage: python3 -I tools/sync-benkei2.py path/to/Benkei2/Naginata.yaml > data/naginata.yaml

The kana part is copied as is. Only the actions are rewritten, because some
macOS shortcuts have different Linux equivalents:

  Command+Left/Right        -> Home / End
  Command+Up/Down           -> Control+Home / Control+End
  Shift+Command+Z (redo)    -> Control+Y
  Control+K / Control+J     -> F7 / F6 (katakana / hiragana in mozc)
  JIS_Kana, JIS_Kana (reconvert) -> Henkan
  JIS_Kana / JIS_Eisu            -> ime: on / ime: off
  other Command             -> Control, Option -> Alt
  Delete (backspace on mac) -> BackSpace, ForwardDelete -> Delete

The file is processed line by line so comments and layout survive.
"""

import re
import sys

RENAME = {
    "Command": "Control",
    "RightCommand": "RightControl",
    "Option": "Alt",
    "RightOption": "RightAlt",
    "Delete": "BackSpace",
    "ForwardDelete": "Delete",
}

ACTION = re.compile(r"^(\s+)- (\w+): (.*)$")


def rewrite(actions):
    """actions: list of (kind, value). Returns the Linux list."""
    out = list(actions)

    def replace(pattern, replacement):
        nonlocal out
        n = len(pattern)
        i = 0
        result = []
        while i < len(out):
            if out[i : i + n] == pattern:
                result.extend(replacement)
                i += n
            else:
                result.append(out[i])
                i += 1
        out = result

    cmd = lambda key: [("press", "Command"), ("tap", key), ("release", "Command")]
    ctrl = lambda key: [("press", "Control"), ("tap", key), ("release", "Control")]

    # Order matters: specific shortcuts before the generic Command -> Control.
    replace([("press", "Shift")] + cmd("Z") + [("release", "Shift")], ctrl("Y"))
    replace(cmd("LeftArrow"), [("tap", "Home")])
    replace(cmd("RightArrow"), [("tap", "End")])
    replace(cmd("UpArrow"), ctrl("Home"))
    replace(cmd("DownArrow"), ctrl("End"))
    replace(ctrl("K"), [("tap", "F7")])
    replace(ctrl("J"), [("tap", "F6")])
    replace([("tap", "JIS_Kana"), ("tap", "JIS_Kana")], [("tap", "Henkan")])
    replace([("tap", "Kana"), ("tap", "Kana")], [("tap", "Henkan")])
    replace([("tap", "JIS_Kana")], [("ime", "on")])
    replace([("tap", "JIS_Eisu")], [("ime", "off")])

    return [(k, RENAME.get(v, v) if k in ("tap", "press", "release") else v) for k, v in out]


def main(path):
    with open(path, encoding="utf-8") as f:
        lines = f.read().splitlines()

    out = []
    i = 0
    while i < len(lines):
        line = lines[i]
        out.append(line)
        i += 1
        if line.strip() != "type:":
            continue
        # Collect this entry's action lines.
        actions, indent = [], "    "
        while i < len(lines) and (m := ACTION.match(lines[i])):
            indent = m.group(1)
            actions.append((m.group(2), m.group(3)))
            i += 1
        for kind, value in rewrite(actions):
            out.append(f"{indent}- {kind}: {value}")

    header = (
        "# Benkei (Linux) naginata table, generated from Benkei2's Naginata.yaml\n"
        "# by tools/sync-benkei2.py. Edit the generator, not this file, for\n"
        "# macOS-to-Linux key differences.\n"
    )
    sys.stdout.write(header + "\n".join(out) + "\n")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
