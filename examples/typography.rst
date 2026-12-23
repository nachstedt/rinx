Smart Typography
=================

Rinx automatically converts a few plain-text punctuation patterns
into their typographic equivalents, mirroring Sphinx's default
``smartquotes`` behavior.

Em Dash
-------

Three consecutive hyphens become an em dash: wait---that's the point.

En Dash
-------

Two consecutive hyphens become an en dash, e.g. for ranges: see pages 10--20.

Ellipsis
--------

Three consecutive dots become an ellipsis: to be continued...

Quotes
------

Straight double quotes become curly ones: "quoted", ("in brackets") and
"'nested' in another quotation". So do 'single quotes', and an apostrophe, as
in it's, the dogs' or the '80s.

A quotation may hold markup: "*emphasis*", "``a literal``" and
"`a link <https://example.com>`_".

Across Names
------------

What's in a name? A title keeps the name it was written with, so
`What's in a Name -- or a Title`_ is linked as it is typed.

What's in a Name -- or a Title
------------------------------

It shows a curly apostrophe and a dash.

Inside Emphasis
----------------

The conversion also applies inside emphasis and strong emphasis: this is
**really---important**, or *wait... really?*

Not Inside Literals
--------------------

Literal text is left untouched: ``git log a---b``, ``10--20`` and
``print("it's")`` stay verbatim inside ``double backtick`` spans.

As Written
----------

A backslash keeps a single character as it is: \"straight\" and it\'s. A
library turns the conversion off for all its documents with
``smartquotes = false``; see :ref:`smartquotes-off-index`.
