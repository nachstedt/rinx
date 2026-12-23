"""Presses apples into cider."""

import sys


# [press]
def press(variety: str) -> str:
    """Return what a basket of ``variety`` makes."""
    return f"6 litres of {variety} cider"
# [/press]


def main() -> int:
    print(press("Braeburn"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
