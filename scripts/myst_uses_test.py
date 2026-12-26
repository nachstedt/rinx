from collections import Counter

import pytest

from myst_uses import Content, Fence, UseCounter, Uses


def count(text: str, directives: tuple[str, ...] = (), roles: tuple[str, ...] = ()) -> UseCounter:
    counter = UseCounter(directives, roles)
    counter.read(text)
    return counter


class TestFence:
    @pytest.mark.parametrize(
        ("marker", "info", "expected"),
        [("```", "", True), ("````", " ", True), ("``", "", False), (":::", "", False)],
    )
    def test_a_fence_ends_at_one_as_long_without_a_word(
        self, marker: str, info: str, *, expected: bool
    ) -> None:
        # Given / When / Then
        assert Fence("```", Content.LITERAL, is_read=True).is_closed_by(marker, info) == expected

    def test_a_fence_does_not_end_at_the_start_of_another(self) -> None:
        # Given / When / Then
        assert not Fence("```", Content.LITERAL, is_read=True).is_closed_by("```", "python")


class TestUses:
    def test_share_is_that_of_the_uses_not_of_the_names(self) -> None:
        # Given
        uses = Uses()

        # When
        for _ in range(3):
            uses.add("note", is_supported=True)
        uses.add("card", is_supported=False)

        # Then
        assert uses.share() == "3 of 4 uses (75 %)"
        assert Uses().share() == "0 of 0 uses (100 %)"


class TestUseCounter:
    def test_directives_are_counted_in_either_fence_and_inside_each_other(self) -> None:
        # Given
        text = "::::{note}\n- ```{tip}\n  x\n  ```\n> :::{tip}\n> y\n> :::\n::::\n```{tip}\n```\n"

        # When
        counter = count(text)

        # Then
        assert counter.directives.supported == Counter(tip=3, note=1)

    def test_what_an_unknown_directive_holds_is_unsupported(self) -> None:
        # Given
        text = "::::{card}\n:::{note}\n{ref}`a`\n:::\n::::\n:::{note}\n{ref}`a` {kbd}`b`\n:::\n"

        # When
        counter = count(text, directives=("card",), roles=("kbd",))

        # Then
        assert counter.directives == Uses(Counter(note=1), Counter(card=1, note=1))
        assert counter.roles == Uses(Counter(ref=1), Counter(ref=1, kbd=1))

    def test_what_an_uncounted_directive_holds_is_counted(self) -> None:
        # Given
        counter = UseCounter(uncounted=("myst-example",))

        # When
        counter.read("::::{myst-example}\n:::{note}\n:::\n::::\n")

        # Then
        assert counter.directives == Uses(Counter(note=1))

    def test_code_holds_neither(self) -> None:
        # Given a fence of code, a directive for code, and code in a line
        text = (
            "```md\n:::{note}\n{ref}`a`\n```\n"
            "````{code-block} md\n```{tip}\n```\n{ref}`a`\n````\n"
            "`` {ref}`a` `` and `{doc}` and {term}`b`\n"
        )

        # When
        counter = count(text)

        # Then
        assert counter.directives.supported == Counter({"code-block": 1})
        assert counter.roles.supported == Counter(term=1)

    def test_a_fence_of_colons_without_a_directive_holds_markdown(self) -> None:
        # Given / When / Then
        assert count(":::name\n{ref}`a`\n:::\n").roles.supported == Counter(ref=1)

    def test_restructuredtext_is_read_as_such(self) -> None:
        # Given
        text = "```{eval-rst}\n.. note:: :ref:`a` :kbd:`b`\n.. card::\n```\n:ref:`a`\n"

        # When
        counter = count(text, directives=("card",), roles=("kbd",))

        # Then
        assert counter.directives == Uses(Counter({"eval-rst": 1, "note": 1}), Counter(card=1))
        assert counter.roles == Uses(Counter(ref=1), Counter(kbd=1))
