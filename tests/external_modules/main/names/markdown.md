# In Markdown

Its own: [one](#installation), [two](#maindocs:installation), [three](index.rst#installation).

Of extdocs: [one](#extdocs:installation), [two](<project:#extdocs:installation>),
[three](extdocs:/index.rst#installation), [four](inv:extdocs#installation),
{ref}`extdocs:installation`, {external+extdocs:ref}`installation`.

Of every other kind: [one](#extdocs:installer), [two](<#extdocs:ext word>),
[three](#extdocs:pkg.run), [four](inv:extdocs:py:function#pkg.run), [five](<#extdocs:tool --all>),
{eq}`extdocs:euler`, and its own [six](#pkg.run).

Of the handbook: [one](#handbook:installation), [two](handbook/index.rst#installation).
