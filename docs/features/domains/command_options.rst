.. _command-options:

Options of a program
====================

``.. program::`` names a program, and ``.. option::`` describes one of its options:

.. rst-example::

   .. program:: cider-press

   .. option:: -s <bar>, --strength <bar>

      How hard to press.

   .. option:: -q
               --quiet

      No singing at work.

   Try :option:`-s` or :option:`--strength` with care.

Options with a comma between them share a line. Each line is one of its own.

From another page
-----------------

Name the program in front of the option:

.. rst-example::

   See :option:`the strength <cider-press --strength>`.

Without a program
-----------------

``.. program:: None`` ends the description of a program. Options then belong to
none:

.. rst-example::

   .. program:: None

   .. option:: -X <what>

      Whatever this may do.

   :option:`-X` is not :option:`cider-press -s`.

``.. cmdoption::`` is an old name for ``.. option::``. All of them may start with
``std:``, as in ``.. std:option::``.

Differences from Sphinx
-----------------------

- Environment variables (``.. envvar::``) and settings (``.. confval::``) are not
  supported.

See also
--------

:ref:`option-lists`, for a plain list of options without links.
