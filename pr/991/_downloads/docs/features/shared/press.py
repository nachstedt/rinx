"""Presses apples into cider."""

import sys


# [press]
def press(variety: str, baskets: int = 1) -> str:
    """Return what ``baskets`` of ``variety`` make."""
    litres = baskets * 6
    return f"{litres} litres of {variety} cider"
# [/press]


def main() -> int:
    print(press("Braeburn", 2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
