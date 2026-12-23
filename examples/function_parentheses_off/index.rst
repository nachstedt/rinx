.. _function-parentheses-off-index:

#############################
Functions without Parentheses
#############################

This library's ``rinx_parser.toml`` sets ``add_function_parentheses = false``,
so :py:func:`greet` and :c:func:`add` are shown by their name alone, even where
one is written as a call: :py:func:`greet()`.
