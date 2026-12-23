Includes
========

Two directives splice another file into this one: ``.. include::`` brings in
reStructuredText, which is parsed as if it had been typed here, and
``.. literalinclude::`` brings in a source file, which is shown verbatim.

Both read their file **while parsing**, so under Bazel the file has to be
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

.. literalinclude:: ../data/generated_harvest.csv
   :diff: ../data/fruits.csv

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

Including source files
----------------------

``.. literalinclude::`` takes a path as its argument and the language as an
*option*, unlike ``.. code-block::``:

.. literalinclude:: ../shared/greeter.py
   :language: python
   :caption:

With no ``:language:`` it inherits from the enclosing ``.. highlight::``,
exactly as a ``.. code-block::`` with no argument does.

Selecting lines
~~~~~~~~~~~~~~~

``:lines:`` takes numbers and ranges, and ``:lineno-match:`` numbers the
result from the line it really starts at in the file:

.. literalinclude:: ../shared/greeter.py
   :language: python
   :lines: 7-11
   :lineno-match:
   :emphasize-lines: 3

Either end of a range may be left open: ``14-`` runs to the last line of the
file, and ``-3`` starts at the first:

.. literalinclude:: ../shared/greeter.py
   :language: python
   :lines: 14-
   :lineno-match:

The marker comments in the file are the more maintainable way to say the same
thing, since they survive an edit above them:

.. literalinclude:: ../shared/greeter.py
   :language: python
   :start-after: # [greet]
   :end-before: # [/greet]

The end marker is searched below the start marker, so one marker may serve for
both ends. ``:start-at:`` and ``:end-at:`` keep the marker's own line:

.. literalinclude:: ../shared/greeter.py
   :language: python
   :start-at: def
   :end-before: def

``:lines:`` beside markers counts within the lines they select, and
``:lineno-match:`` still numbers by the file:

.. literalinclude:: ../shared/greeter.py
   :language: python
   :start-at: def greet
   :end-at: return
   :lines: 1,2
   :lineno-match:

Selected lines keep their indentation unless ``:dedent:`` removes it:

.. literalinclude:: ../shared/greeter.py
   :language: python
   :start-at: line =
   :end-at: return
   :dedent:

Framing the excerpt
~~~~~~~~~~~~~~~~~~~

``:prepend:`` and ``:append:`` add lines around the selection, which is how an
excerpt from the middle of a file is made to stand on its own:

.. literalinclude:: ../shared/greeter.py
   :language: python
   :start-after: # [greet]
   :end-before: # [/greet]
   :prepend: import sys
   :append: # ... and so on

Showing a change
~~~~~~~~~~~~~~~~

``:diff:`` shows the patch between another file and this one, rather than
either file's contents:

.. literalinclude:: ../shared/greeter.py
   :diff: ../shared/greeter_before.py

Line numbers and captions
~~~~~~~~~~~~~~~~~~~~~~~~~

``:linenos:``, ``:lineno-start:``, ``:name:`` and ``:class:`` mean exactly
what they do on a ``.. code-block::``, and a ``:caption:`` with no value takes
the filename:

.. literalinclude:: ../shared/greeter.py
   :language: python
   :lines: 14-16
   :linenos:
   :lineno-start: 100
   :name: greeter-main
   :caption: The entry point

A reference to :ref:`greeter-main` resolves to the block above.
