.. _team-a-index:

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
:ref:`Team B <team-b-index>`.

The C library
-------------

.. function:: int login(const char *name)

   Logs ``name`` in. Returns 0, or an error code.

.. function:: void logout(void)

   Ends the session. Does nothing if there is none.

Call :func:`logout` once for every :func:`login`.
