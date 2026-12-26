# The nodes MyST-Parser makes

The files beside this one are from
[MyST-Parser](https://github.com/executablebooks/MyST-Parser) 5.2.1
(`tests/test_renderers/fixtures/`), unchanged and under the MIT licence
(`THIRD_PARTY.md`). Each case of a `.md` file is a title, a text and docutils'
nodes, with a `.` on the lines around and between the last two.
`syntax_extensions.md` has the cases of `docutil_syntax_extensions.txt` about the
extensions rinx has, `settings.md` cases of `myst-config.txt` about the settings and
about attributes. `amsmath.md`, `attributes.md`, `containers.md`, `definition_lists.md` and
`dollarmath.md` are about one each.

`../myst_fixtures.rs` compares them with the nodes of rinx, and lists the cases
that differ with the reason. A step that adds syntax takes its cases off the list,
and adds the fixture files about it.

`html_to_nodes.md`, from `tests/test_html/`, is about images and admonitions
written in HTML. `src/myst/html/fixture_tests.rs` runs it.

`directive_parsing.txt` says what a fence is split into, and the two `.yaml` files
what a block of options holds. `src/directives/fence_block/fixture_tests.rs` runs
them.

`../myst_role_fixtures.rs` runs the files about roles, and
`../myst_include_fixtures.rs` the two about includes.
