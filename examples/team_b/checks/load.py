"""How the on-call team judges the load of a machine."""

LIMIT = 4


def verdict(load: float) -> str:
    """What the load of a machine means."""
    return "too much" if load > LIMIT else "fine"
