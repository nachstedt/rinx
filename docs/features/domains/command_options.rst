.. _command-options:

Options of a program
====================

The ``program`` directive names a program, and ``option`` describes one of its options:

.. markup-example::

   .. rst-example::

      .. program:: cider-press

      .. option:: -s <bar>, --strength <bar>

         How hard to press.

      .. option:: -q, --quiet

         No singing at work.

      Try :option:`-s` or :option:`--strength` with care.

   .. myst-example::

      ```{program} cider-press
      ```

      ```{option} -s <bar>, --strength <bar>
      How hard to press.
      ```

      ```{option} -q, --quiet
      No singing at work.
      ```

      Try {option}`-s` or {option}`--strength` with care.

Options with a comma between them share a line. In Markdown, always write them like
this. In reStructuredText, a directive can also have several lines, and each is
shown on its own:

.. rst-example::

   .. option:: -p <count>
               --people <count>

      How many press at once.

An argument without a dash is described the same way. The name of every option ends
at the first space or ``=``, and a reference may add a value to it:

.. markup-example::

   .. rst-example::

      .. option:: file ... fileN

         What to press.

      Give each :option:`file`, or set :option:`--strength=9`.

   .. myst-example::

      ```{option} file ... fileN
      What to press.
      ```

      Give each {option}`file`, or set {option}`--strength=9`.

From another page
-----------------

Name the program in front of the option:

.. markup-example::

   .. rst-example::

      See :option:`the strength <cider-press --strength>`.

   .. myst-example::

      See {option}`the strength <cider-press --strength>`.

Without a program
-----------------

The name ``None`` ends the description of a program. Options then belong to
none:

.. markup-example::

   .. rst-example::

      .. program:: None

      .. option:: -X <what>

         Whatever this may do.

      :option:`-X` is not :option:`cider-press -s`.

   .. myst-example::

      ```{program} None
      ```

      ```{option} -X <what>
      Whatever this may do.
      ```

      {option}`-X` is not {option}`cider-press -s`.

``cmdoption`` is an old name for ``option``. All of them may start with ``std:``, as in
``std:option``.

Differences from Sphinx
-----------------------

- Environment variables (``envvar``) and settings (``confval``) are not supported.

See also
--------

:ref:`option-lists`, for a plain list of options without links.
