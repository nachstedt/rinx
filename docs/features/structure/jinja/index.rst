{% set topic = "harvest" %}
{% include "docs/features/structure/jinja/_templates/box.rst" with context %}

.. _jinja-index:

Jinja templates
===============

The pages of a library can be `Jinja <https://jinja.palletsprojects.com>`_
templates, in reStructuredText or Markdown. They are filled in before the markup is
read. Sphinx projects do this with a ``source-read`` hook in ``conf.py``.

A loop writes what repeats itself:

.. code-block:: jinja

   {% raw %}{% for month, fruit in [("August", "Plums"), ("September", "Pears"),
                           ("October", "Quinces")] %}
   {{ month }}
      {{ fruit }}
   {% endfor %}{% endraw %}

{% for month, fruit in [("August", "Plums"), ("September", "Pears"),
                        ("October", "Quinces")] %}
{{ month }}
   {{ fruit }}
{% endfor %}

**Bazel setup:** set ``jinja`` for the library. ``jinja_context`` holds values for
all of its pages. Files that the templates include go into ``parse_data``.

.. code-block:: python

   rinx_library(
       name = "harvest",
       srcs = ["index.rst"],
       jinja = True,
       jinja_context = {"year": "2031"},
       parse_data = ["_templates/box.rst"],
   )

Without ``jinja = True``, braces are ordinary text.

A line with a tag leaves an empty line behind, which would end a table in
Markdown. There, start each row behind the tag of the loop:

.. code-block:: jinja

   {% raw %}| Month | Fruit |
   | ----- | ----- |
   {% for month, fruit in harvest %}| {{ month }} | {{ fruit }} |
   {% endfor %}{% endraw %}

Shared templates
----------------

The box at the top of this page comes from a template that any page can include:

.. code-block:: jinja

   {% raw %}.. note::

      This page is about the {{ topic }} of {{ year }}.{% endraw %}

The page sets ``topic`` itself. ``year`` comes from ``jinja_context``.

.. code-block:: jinja

   {% raw %}{% set topic = "harvest" %}
   {% include "docs/features/structure/jinja/_templates/box.rst" with context %}{% endraw %}

The path of a template starts at the root of the workspace, on every page.

Braces as text
--------------

To show braces on a page that is a template, put them between these two:

.. code-block:: jinja

   {{ "{% raw %}" }}{% raw %}{{ this is not filled in }}{% endraw %}{{ "{% endraw %}" }}

Differences from Sphinx
-----------------------

- ``jinja_context`` takes the place of ``html_context``.
- A value that is not defined is reported. Jinja leaves it out silently.
- The variants that remove spaces, ``{% raw %}{%-{% endraw %}`` and
  ``{% raw %}-%}{% endraw %}``, are not supported.
- The name of an included template must be written out. It cannot be computed.
- A warning names the line that you wrote, also in a loop or an included template.

See also
--------

- :doc:`../generated/index`, for pages that need more than a template.
- ``jinja.undefined-value`` and ``jinja.template-not-found`` in
  :ref:`diagnostics`.
