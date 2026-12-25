# The nodes MyST-Parser makes

`docutil_syntax_elements.md` and `tables.md` are from
[MyST-Parser](https://github.com/executablebooks/MyST-Parser) 5.2.1
(`tests/test_renderers/fixtures/`), unchanged and under the MIT licence
(`THIRD_PARTY.md`). Each case is a title, a text and docutils' nodes, with a `.`
on the lines around and between the last two.

`../myst_fixtures.rs` compares them with the nodes of rinx, and lists the cases
that differ with the reason. A step that adds syntax takes its cases off the list,
and adds the fixture files about it.
