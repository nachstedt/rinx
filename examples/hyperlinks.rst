########################
Hyperlinks and Targets
########################

This page demonstrates the various hyperlink and target features now supported
by Rinx.

External Targets
================

You can define explicit external targets using the ``.. _name: URL`` syntax.
These can be on a single line or indented on the next line.

.. _Google: https://www.google.com
.. _Rust Language:
   https://www.rust-lang.org

Now we can link to Google_ or the `Rust Language`_ easily.

Embedded URIs
=============

You can also embed URIs directly within a phrased link using the 
``` `Text <URL>`_ ``` syntax.

Check out the `Sphinx Documentation <https://www.sphinx-doc.org>`_ for more 
details on reStructuredText.

Relative and Wrapped Embedded URIs
----------------------------------

An embedded URI may be relative, such as a fragment of this page:
`back to the top <#hyperlinks-and-targets>`_. The link text may also wrap
over a line break before its `embedded
URI <https://docutils.sourceforge.io/docs/ref/rst/restructuredtext.html#embedded-uris-and-aliases>`_,
and a URI that is all there is shows itself: `<https://www.python.org>`_.

The text of an embedded reference names a target of its own, so
`Sphinx Documentation`_ links to the URI embedded above.

Aliases and Indirect Targets
----------------------------

Text ending in an underscore inside ``<…>`` names another target instead of
a URI: `the language <Rust Language_>`_ links where ``Rust Language`` does.
A target can point at another target in the same way:

.. _Rust: `Rust Language`_

so Rust_ leads to the Rust site as well.

A target without a destination, directly above another target, leads where that
one does:

.. _Cargo's home:
.. _Cargo: https://doc.rust-lang.org/cargo/

so `Cargo's home`_ and Cargo_ are the same link. Above an alias of a label or a
section, it is a name for that place, which ``:ref:`` reaches too:

.. _hyperlinks-aliases-top:
.. _hyperlinks-aliases-start: `External Targets`_

:ref:`hyperlinks-aliases-top` and :ref:`the same section
<hyperlinks-aliases-start>`.

Phrased and Simple Links
========================

Phrased links use backticks and an underscore: `Python Website`_.
Simple links are just a word followed by an underscore: Sphinx_. The word
may be in any script, and may join its parts with single hyphens, periods,
underscores, plus signs or colons: Größe_ or C+1_.

.. _Python Website: https://www.python.org
.. _Sphinx: https://www.sphinx-doc.org
.. _Größe: https://de.wikipedia.org/wiki/Gr%C3%B6%C3%9Fe
.. _C+1: https://en.cppreference.com/w/c

Ordinary identifiers that merely contain underscores, such as
``my_variable_name`` or ``foo_bar_baz``, are left as plain text and are not
treated as references, since they don't end in a trailing underscore. Nor is
a word set inside other text, as in x=foo_=y: a reference starts and ends
only where inline markup may.

.. _hyperlinks-own-targets:

Targets Belong to Their Page
============================

An external target is local to the page that writes it, as in docutils:
the :doc:`seealso` page defines its own ``Sphinx`` target with a different
URL, and each page's ``Sphinx_`` links use that page's definition. A named
reference never reaches another page — that is what ``:ref:`` is for, as in
:ref:`home-index`.

Section titles are targets of their own page too: `Embedded URIs`_ links to
the section above.

Wrapped Targets
===============

A long name or URI may continue on indented lines, up to a blank one. The
whitespace a URI is wrapped with is dropped: `a target with a rather long name`_
and `long URI`_.

.. _a target with a
   rather long name: https://example.com/name

.. _long URI: https://example.com/a/very/
   long/path

Case Insensitivity and Normalization
====================================

Target names are normalized. This means `GOOGLE`_, `google`_, and `Google`_ 
all point to the same target defined above. 

Internal References
===================

Of course, standard internal references still work: :ref:`home-index`.

Inline Targets
--------------

A target can also be a phrase of a sentence: _`this very phrase` is one, written
as its text in backquotes with an underscore before them. `This very phrase`_
links it, as does an embedded alias, `the phrase above <this very phrase_>`_,
and ``:ref:`` reaches it from any page when given a title:
:ref:`the same phrase <this very phrase>`.

Another target may lead to it, as phrase_ does:

.. _phrase: `this very phrase`_

- An inline target works wherever inline markup does, such as _`in a list`.

`In a list`_ links that one. A quoted start-string, (_`), stays text.

Anonymous Hyperlinks
====================

Anonymous hyperlinks use a double underscore (``__``). They are resolved 
based on their order of appearance.

The first anonymous link points to the first anonymous target: `Example 1`__.
The second anonymous link points to the second anonymous target: link2__.

.. __: https://example.com/one
.. __: https://example.com/two

The dots and the colon may be left out: this is `Example 3`__.

__ https://example.com/three

Without a destination, an anonymous target leads to what follows it, as a label
does: `the next paragraph`__ and `the one after it`__.

.. __:

This paragraph is where the first of these links leads.

__

And this one is where the second does.

You can also use embedded URIs anonymously: `Google Search <https://google.com>`__.
These do not consume targets from the list above.
