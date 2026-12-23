Includes
========

``.. include::`` splices another file of reStructuredText into this one, parsed
as if it had been typed here. To show a source file verbatim, see
:doc:`../code/literalinclude`.

It reads its file **while parsing**, so under Bazel the file has to be
declared in the library's ``parse_data`` attribute. A file that is included
must *not* also appear in ``srcs``, or it would be published as a page of its
own as well as being spliced in here.

Including reStructuredText
--------------------------

The whole of a fragment, parsed in place:

.. include:: ../shared/parameters.rst

Selecting part of a fragment
----------------------------

The same fragment carries ``BEGIN``/``END`` markers, so a document can take
just the part it wants. Note that the markers themselves stay out:

.. include:: ../shared/parameters.rst
   :start-after: BEGIN PARAMETERS
   :end-before: END PARAMETERS

docutils' ``:start-line:``/``:end-line:`` select by index instead. They are
0-based and the end is exclusive — the one place in reStructuredText that
counts from zero. A negative index counts from the end of the file:

.. include:: ../shared/parameters.rst
   :start-line: 5
   :end-line: 7

.. include:: ../shared/parameters.rst
   :start-line: -2

Including a generated file
--------------------------

A file a Bazel rule generates is declared in ``parse_data`` and named like any
other, by its path in the workspace, whichever package generates it:

.. include:: generated/generated_note.rst

Including a file verbatim
-------------------------

``:literal:`` shows the fragment's own markup rather than interpreting it,
and ``:code:`` does the same with a language for highlighting:

.. include:: ../shared/parameters.rst
   :code: rst
   :start-after: BEGIN PARAMETERS
   :end-before: .. END PARAMETERS

A marker is cut out at its very characters and the rest of its line is kept,
hence the ``..`` in the end marker above.

``:number-lines:`` numbers the lines of either, from the number given if any.
It counts the lines shown, so an excerpt names the number of its first line:

.. include:: ../shared/parameters.rst
   :literal:
   :number-lines: 8
   :start-line: 7
   :end-line: 16
