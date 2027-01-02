"""Cleans what a stranger wrote on GitHub before an agent reads it: receive.py for an event, and
pull_request.py for what it reads of a pull request.

Characters that nobody sees on GitHub go. Letters of every language, accents and emoji stay. An emoji
that is joined of several comes apart into them.
"""

import re

# What goes without a space in its place: variation selectors, fillers and the empty Braille pattern,
# which Python calls printable, and the soft hyphen and the zero-width joiners, which stand inside a word.
UNSEEN = re.compile(
    "[\u00ad\u034f\u115f\u1160\u17b4\u17b5\u180b-\u180f"
    "\u200c\u200d\u2800\u3164\ufe00-\ufe0f\uffa0\U000e0100-\U000e01ef]"
)


def seen(text):
    """The text without characters that nobody sees. Its lines and tabs stay."""
    text = UNSEEN.sub("", text or "").replace("\r\n", "\n")
    return "".join(char if char.isprintable() or char in "\n\t" else " " for char in text)


def one_line(text):
    return " ".join(seen(text).split())
