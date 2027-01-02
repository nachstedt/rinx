.. _overview:

Team A: Logging in
==================

We look after everything that happens before you see your data.

What happens when you log in
----------------------------

.. uml::
   :caption: Every session starts like this
   :name: login-flow

   Alice -> Bob: Auth Request
   Bob --> Alice: Auth Response

If the second arrow of :ref:`login-flow` takes longer than a second, ask
:ref:`Team B <team_b:overview>`. :ref:`Team C <team_c:the-log>` counts how often that happens:
a :term:`team_c:slow login` is a :ref:`metric of theirs <team_c:metric-slow>`.

.. glossary::

   slow login
      One that somebody calls us about. Team C has :term:`a number <team_c:slow login>` for
      it. Each team explains its own words, so both can have a :term:`slow login`.

.. admonition:: Before you call
   :class: tip dropdown
   :name: before-you-call

   Look at the lamp on the server first. Red means that somebody knows.

.. seealso::
   :class: contacts

   :ref:`before-you-call`, which saves most calls.

The C library
-------------

.. function:: int login(const char *name)

   Logs ``name`` in. Returns 0, or an error code.

.. function:: void logout(void)

   Ends the session. Does nothing if there is none.

Call :func:`logout` once for every :func:`login`. Do not count the calls yourself:
:py:func:`team_c:tally.people` does, and :func:`team_c:tally_people` in C. How to use them is on
:doc:`the page of the module <../team_c/tally>`.
