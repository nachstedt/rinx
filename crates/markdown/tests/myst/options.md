Without indented code, a block may be indented as far as it likes (-code)
.
    a

      # b

    ```x
     c
    ```

    > d

    | e |
    | - |
    | f |

- g

        h
.
paragraph 0-1 "a"
= "a"
heading1 2-3 "b"
= "b"
fence "```x" 4-7 " c"
quote 8-9
 paragraph 8-9 "d"
 = "d"
table 10-13
 row 10-11
  cell 10-11 "e"
  = "e"
 row 12-13
  cell 12-13 "f"
  = "f"
list - 14-17
 item - 14-17
  paragraph 14-15 "g"
  = "g"
  paragraph 16-17 "h"
  = "h"
.

Without indented code, lines below a paragraph still go on with it (-code)
.
a
    # b
c
    ===

[d]:
    # e

- f
      - g
.
paragraph 0-4 "a\n    # b\nc\n    ==="
= "a" soft "# b" soft "c" soft "==="
paragraph 5-7 "[d]:\n    # e"
= "[d]:" soft "# e"
list - 8-10
 item - 8-10
  text 8-10 "f\n    - g"
  = "f" soft "- g"
.

Without fences (-fence)
.
```x
a
```

~~~ b
.
paragraph 0-3 "```x\na\n```"
= ``` "x a "
paragraph 4-5 "~~~ b"
= "~~~ b"
.

Without quotes, lists and rules (-blockquote -list -hr)
.
> a
- b
1. c

***
- - -
.
paragraph 0-3 "> a\n- b\n1. c"
= "> a" soft "- b" soft "1. c"
paragraph 4-6 "***\n- - -"
= "***" soft "- - -"
.

Without rules, but lists (-hr)
.
- - -
***
.
list - 0-1
 item - 0-1
  list - 0-1
   item - 0-1
    list - 0-1
     item - 0-1
paragraph 1-2 "***"
= "***"
.

Without headings by a line of signs (-heading)
.
# a
b
===
.
heading1 0-3 "# a\nb"
= "# a" soft "b"
.

Without underlined headings (-lheading)
.
a
===
b
---
# c
.
paragraph 0-3 "a\n===\nb"
= "a" soft "===" soft "b"
hr 3-4
heading1 4-5 "c"
= "c"
.

Without link definitions and block HTML (-reference -html_block)
.
[a]: /b

<div>
c
.
paragraph 0-1 "[a]: /b"
= "[a]: /b"
paragraph 2-4 "<div>\nc"
= html "<div>" soft "c"
.

Without line endings (-newline)
.
a   
  b\
c *d
e*
.
paragraph 0-4 "a   \n  b\\\nc *d\ne*"
= "a\nb" hard "c " em( "d\ne" )
.

Without escapes and entities (-escape -entity)
.
\*a* \`b\` &amp; [c\]](/d&amp;) \
e
.
paragraph 0-2 "\\*a* \\`b\\` &amp; [c\\]](/d&amp;) \\\ne"
= "\\" em( "a" ) " \\" ` "b\\" " &amp; [c\\]](/d&amp;) \\" soft "e"
.

Without code, but roles (-backticks)
.
`a` {b}`c` *`d*`
.
paragraph 0-1 "`a` {b}`c` *`d*`"
= "`a` " role b "c" " " em( "`d" ) "`"
.

Without roles, but code (-myst_role)
.
{b}`c`
.
paragraph 0-1 "{b}`c`"
= "{b}" ` "c"
.

Without emphasis (-emphasis)
.
*a* __b__ [*c*](/d)
.
paragraph 0-1 "*a* __b__ [*c*](/d)"
= "*a* __b__ " link "/d" ""( "*c*" )
.

Without links, but images (-link)
.
[a](/b) ![c](/d) [![e](/f)](/g) ![[h](/i)](/j) [k] ![k] [l][k] [^m](/n) <http://o>

[k]: /k
.
paragraph 0-1 "[a](/b) ![c](/d) [![e](/f)](/g) ![[h](/i)](/j) [k] ![k] [l][k] [^m](/n) <http://o>"
= "[a](/b) " image "/d" ""( "c" ) " [" image "/f" ""( "e" ) "](/g) " image "/j" ""( "[h](/i)" ) " [k] " image "/k" ""( "k" ) " [l][k] " footnote "m" "(/n) " autolink "http://o" "http://o"
definition 2-3 "K" "/k" ""
.

Without images, but links (-image)
.
[a](/b) ![c](/d) [![e](/f)](/g) ![[h](/i)](/j) ![k] [l][k]

[k]: /k
.
paragraph 0-1 "[a](/b) ![c](/d) [![e](/f)](/g) ![[h](/i)](/j) ![k] [l][k]"
= link "/b" ""( "a" ) " !" link "/d" ""( "c" ) " [!" link "/f" ""( "e" ) "](/g) ![" link "/i" ""( "h" ) "](/j) !" link "/k" ""( "k" ) " " link "/k" ""( "l" )
definition 2-3 "K" "/k" ""
.

Without links and images (-link -image)
.
[a](/b) ![c](/d) *[e*](/f) [k][k] [^a]

[k]: /k
.
paragraph 0-1 "[a](/b) ![c](/d) *[e*](/f) [k][k] [^a]"
= "[a](/b) ![c](/d) " em( "[e" ) "](/f) [k][k] " footnote "a"
definition 2-3 "K" "/k" ""
.

Without autolinks and HTML (-autolink -html_inline)
.
<http://a> <b> <c@d.e>
.
paragraph 0-1 "<http://a> <b> <c@d.e>"
= "<http://a> <b> <c@d.e>"
.

Without autolinks (-autolink)
.
<http://a> <b> <c@d.e>
.
paragraph 0-1 "<http://a> <b> <c@d.e>"
= "<http://a> " html "<b>" " <c@d.e>"
.

Without footnotes (-footnote_def)
.
[^a] b

[^a]: c
.
paragraph 0-1 "[^a] b"
= link "c" ""( "^a" ) " b"
definition 2-3 "^A" "c" ""
.

Without references to footnotes (-footnote_ref)
.
[^a] [b][^a] [^a](/c)

[^a]: d
.
paragraph 0-1 "[^a] [b][^a] [^a](/c)"
= "[^a] [b][^a] " link "/c" ""( "^a" )
footnote "a" 2-3
 paragraph 2-3 "d"
 = "d"
.

Without front matter (-front_matter)
.
---
a: b
---
.
hr 0-1
heading2 1-3 "a: b"
= "a: b"
.

Without tables, comments, breaks and targets (-table -myst_line_comment -myst_block_break -myst_target)
.
| a |
| - |
| b |

% c

+++

(d)=
.
paragraph 0-3 "| a |\n| - |\n| b |"
= "| a |" soft "| - |" soft "| b |"
paragraph 4-5 "% c"
= "% c"
paragraph 6-7 "+++"
= "+++"
paragraph 8-9 "(d)="
= "(d)="
.

A fence of colons in and around other blocks (+colon_fence)
.
a
:::b c
*d*

::::
e

> :::{f}
> g
:::

- ::::
  :::h
  i
  :::
j

[k]: /k
:::
l
```
:::
m
```
.
paragraph 0-1 "a"
= "a"
fence ":::b c" 1-5 "*d*\n"
paragraph 5-6 "e"
= "e"
quote 7-9
 fence ":::{f}" 7-9 "g"
fence ":::" 9-15 "\n- ::::\n  :::h\n  i"
paragraph 15-16 "j"
= "j"
fence ":::" 18-22 "l\n```"
paragraph 22-23 "m"
= "m"
fence "```" 23-24 ""
definition 17-18 "K" "/k" ""
.

Fences of colons within each other close by their length (+colon_fence +colon_fence_exact_match)
.
:::{a}
::::{b}
::::
c
:::::
:::

::: d
.
fence ":::{a}" 0-6 "::::{b}\n::::\nc\n:::::"
fence "::: d" 7-8 ""
.

Without the option, a longer one closes too (+colon_fence)
.
:::{a}
::::{b}
::::
c
:::
.
fence ":::{a}" 0-3 "::::{b}"
paragraph 3-4 "c"
= "c"
fence ":::" 4-5 ""
.

No fence of colons without the extension
.
:::{a}
b
:::
.
paragraph 0-3 ":::{a}\nb\n:::"
= ":::{a}" soft "b" soft ":::"
.

Alerts, and quotes that are none (+alert)
.
> [!NOTE]
> *a*
>
> - b

> [!tIp]	 
c

> [!WARNING] d
> e

> [!NOTES]

> f
> [!NOTE]

>
> [!NOTE]
.
alert note 0-4
 paragraph 1-2 "*a*"
 = em( "a" )
 list - 3-4
  item - 3-4
   text 3-4 "b"
   = "b"
alert tip 5-6
paragraph 6-7 "c"
= "c"
quote 8-10
 paragraph 8-10 "[!WARNING] d\ne"
 = "[!WARNING] d" soft "e"
quote 11-12
 paragraph 11-12 "[!NOTES]"
 = "[!NOTES]"
quote 13-15
 paragraph 13-15 "f\n[!NOTE]"
 = "f" soft "[!NOTE]"
quote 16-18
 paragraph 17-18 "[!NOTE]"
 = "[!NOTE]"
.

An alert may hold others, and stand in a list (+alert)
.
- > [!NOTE]
  > > [!TIP]
  > > a
  > > # b
  > c

> > [!IMPORTANT]
> [!CAUTION]

    > [!NOTE]
.
list - 0-6
 item - 0-6
  alert note 0-5
   alert tip 1-4
    paragraph 2-3 "a"
    = "a"
    heading1 3-4 "b"
    = "b"
   paragraph 4-5 "c"
   = "c"
quote 6-8
 alert important 6-7
 paragraph 7-8 "[!CAUTION]"
 = "[!CAUTION]"
code 9-10 "> [!NOTE]"
.

An alert ends where a quote does (+alert +colon_fence)
.
> [!CAUTION]
> a
b
:::
> [!NOTE]
:::
.
alert caution 0-3
 paragraph 1-3 "a\nb"
 = "a" soft "b"
fence ":::" 3-6 "> [!NOTE]"
.

No alert without the extension
.
> [!NOTE]
> a
.
quote 0-2
 paragraph 0-2 "[!NOTE]\na"
 = "[!NOTE]" soft "a"
.

No alert without quotes (+alert -blockquote)
.
> [!NOTE]
> a
.
paragraph 0-2 "> [!NOTE]\n> a"
= "> [!NOTE]" soft "> a"
.

