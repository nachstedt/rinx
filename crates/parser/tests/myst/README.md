# The nodes MyST-Parser makes

The files beside this one are from
[MyST-Parser](https://github.com/executablebooks/MyST-Parser) 5.2.1
(`tests/test_renderers/fixtures/`), unchanged and under the MIT licence
(`THIRD_PARTY.md`). Each case of a `.md` file is a title, a text and docutils'
nodes, with a `.` on the lines around and between the last two.
`docutil_syntax_extensions.txt` is about the extensions and `myst-config.txt` about
the settings, which the title of a case names as options of a command.

`../myst_fixtures/` compares them with the nodes of rinx, and lists the cases
that differ with the reason. `../myst_warning_fixtures.rs` does so for the lines
of the problems in `reporter_warnings.md`.

`html_to_nodes.md`, from `tests/test_html/`, is about images and admonitions
written in HTML. `src/myst/html/fixture_tests.rs` runs it.

`directive_parsing.txt` says what a fence is split into, and the two `.yaml` files
what a block of options holds. `src/directives/fence_block/fixture_tests.rs` runs
them.

`../myst_role_fixtures.rs` runs the files about roles, and
`../myst_include_fixtures.rs` the two about includes.

These of MyST-Parser's files are not here:

- `docutil_link_resolution.md` and `sphinx_link_resolution.md`: where a link
  leads is known when all pages are, so their cases are in
  `crates/worker/tests/integration/markdown_links.rs`.
- `docutil_section_refs.md` and `section_ref_resolution.md`: about the extension
  `section_ref`, which rinx refuses (`docs/decisions/054-myst-markdown.md`).
- `directive_options.md`: about a directive that exists only for tests.
  `directive_parsing.txt` has the same forms of a fence.
- `html_ast.md` and `html_round_trip.md`, from `tests/test_html/`: about a tree of
  HTML elements that is internal to MyST-Parser.
