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

Definition lists in and around other blocks (+deflist)
.
Term *a*
: b
  lazy
c

T1
T2
: d

: e

  f

> q
> : r

- i
  : j
  : k

    l

# h
: m

| a |
|---|
: n

[k]: /k
: o
.
definitions 0-5
 term 0 "Term *a*"
 = "Term " em( "a" )
 definition -5
  text 1-4 "b\nlazy\nc"
  = "b" soft "lazy" soft "c"
paragraph 5-8 "T1\nT2\n: d"
= "T1" soft "T2" soft ": d"
paragraph 9-10 ": e"
= ": e"
paragraph 11-12 "f"
= "f"
quote 13-15
 definitions 13-15
  term 13 "q"
  = "q"
  definition -15
   text 14-15 "r"
   = "r"
list - 16-22
 item - 16-22
  definitions 16-22
   term 16 "i"
   = "i"
   definition -18
    paragraph 17-18 "j"
    = "j"
   definition -22
    paragraph 18-19 "k"
    = "k"
    paragraph 20-21 "l"
    = "l"
heading1 22-23 "h"
= "h"
paragraph 23-24 ": m"
= ": m"
table 25-28
 row 25-26
  cell 25-26 "a"
  = "a"
 row 27-28
  cell 27-28 ": n"
  = ": n"
paragraph 30-31 ": o"
= ": o"
definition 29-30 "K" "/k" ""
.

What starts no definition (+deflist)
.
:a
b

a
:b

a
:

a

b


: c

a
    : code

: first
.
paragraph 0-2 ":a\nb"
= ":a" soft "b"
paragraph 3-5 "a\n:b"
= "a" soft ":b"
paragraph 6-8 "a\n:"
= "a" soft ":"
paragraph 9-10 "a"
= "a"
paragraph 11-12 "b"
= "b"
paragraph 14-15 ": c"
= ": c"
definitions 16-20
 term 16 "a"
 = "a"
 definition -19
  paragraph 17-18 "code"
  = "code"
 definition -20
  paragraph 19-20 "first"
  = "first"
.

Definitions with other blocks in them (+deflist)
.
a
: - b
  - c
~ ```
  d
  ```
:     e

      f
: > g
h

: [r]: /r
: a
  : nested
.
definitions 0-15
 term 0 "a"
 = "a"
 definition -3
  list - 1-3
   item - 1-2
    text 1-2 "b"
    = "b"
   item - 2-3
    text 2-3 "c"
    = "c"
 definition -6
  fence "```" 3-6 "d"
 definition -9
  code 6-9 "e\n\nf"
 definition -12
  quote 9-11
   paragraph 9-11 "g\nh"
   = "g" soft "h"
 definition -13
 definition -15
  definitions 13-15
   term 13 "a"
   = "a"
   definition -15
    text 14-15 "nested"
    = "nested"
definition 12-13 "R" "/r" ""
.

A definition list ends other blocks (+deflist)
.
a
: b
# c

a
: b
- c

a
: b
***

a
: b
(t)=
c
.
definitions 0-2
 term 0 "a"
 = "a"
 definition -2
  text 1-2 "b"
  = "b"
heading1 2-3 "c"
= "c"
definitions 4-6
 term 4 "a"
 = "a"
 definition -6
  text 5-6 "b"
  = "b"
list - 6-8
 item - 6-8
  text 6-7 "c"
  = "c"
definitions 8-10
 term 8 "a"
 = "a"
 definition -10
  text 9-10 "b"
  = "b"
hr 10-11
definitions 12-14
 term 12 "a"
 = "a"
 definition -14
  text 13-14 "b"
  = "b"
target "t" 14-15
paragraph 15-16 "c"
= "c"
.

Definitions without the rule (-code)
.
a
: b

~ c
.
paragraph 0-2 "a\n: b"
= "a" soft ": b"
paragraph 3-4 "~ c"
= "~ c"
.

Task lists (+tasklist)
.
- [ ] a
- [x] *b*
- [X] c
- [ ]
- [] d
- [ ]e
- [-] f
-   [ ] g

  h
- # [ ] i
- > [ ] j

1. [ ] k
2. l

[ ] m

* [x] n
  - [ ] o

- [ ](/u) p
- [ ][r] q
- [x]	tab

[r]: /r
[x]: /x
.
list - 0-9
 item - [ ] 0-1
  text 0-1 "a"
  = "a"
 item - [x] 1-2
  text 1-2 "*b*"
  = em( "b" )
 item - [x] 2-3
  text 2-3 "c"
  = "c"
 item - 3-4
  text 3-4 "[ ]"
  = "[ ]"
 item - 4-5
  text 4-5 "[] d"
  = "[] d"
 item - 5-6
  text 5-6 "[ ]e"
  = "[ ]e"
 item - 6-7
  text 6-7 "[-] f"
  = "[-] f"
 item - [ ] 7-9
  text 7-8 "g"
  = "g"
paragraph 9-10 "h"
= "h"
list - 10-13
 item - 10-11
  heading1 10-11 "[ ] i"
  = "[ ] i"
 item - 11-13
  quote 11-12
   paragraph 11-12 "[ ] j"
   = "[ ] j"
list 1. 13-16
 item 1. [ ] 13-14
  text 13-14 "k"
  = "k"
 item 2. 14-16
  text 14-15 "l"
  = "l"
paragraph 16-17 "[ ] m"
= "[ ] m"
list * 18-21
 item * [x] 18-21
  text 18-19 "n"
  = "n"
  list - 19-21
   item - [ ] 19-21
    text 19-20 "o"
    = "o"
list - 21-25
 item - 21-22
  text 21-22 "[ ](/u) p"
  = link "/u" ""( " " ) " p"
 item - 22-23
  text 22-23 "[ ][r] q"
  = link "/r" ""( " " ) " q"
 item - [x] 23-25
  text 23-24 "tab"
  = "tab"
definition 25-26 "R" "/r" ""
definition 26-27 "X" "/x" ""
.

Task lists without the extension (+deflist)
.
- [ ] a
- [x] b

[x]: /x
.
list - 0-3
 item - 0-1
  text 0-1 "[ ] a"
  = "[ ] a"
 item - 1-3
  text 1-2 "[x] b"
  = link "/x" ""( "x" ) " b"
definition 3-4 "X" "/x" ""
.

Struck text and other markup (+strikethrough)
.
~~a **b~~ c**, ~~`d~~`~~, a~~b~~c, ~one~, ~~~three~~~, ~~~~four~~~~
{r}`~~a~~`, ~~{r}`a`~~, ~~[a~~](u)~~, [^~~n~~] ~~<b>~~</b>~~
~~~x

~~a
b~~
.
paragraph 0-2 "~~a **b~~ c**, ~~`d~~`~~, a~~b~~c, ~one~, ~~~three~~~, ~~~~four~~~~\n{r}`~~a~~`, ~~{r}`a`~~, ~~[a~~](u)~~, [^~~n~~] ~~<b>~~</b>~~"
= s( "a **b" ) " c**, " s( ` "d~~" ) ", a" s( "b" ) "c, ~one~, ~" s( "three" ) "~, " s( s( "four" ) ) soft role r "~~a~~" ", " s( role r "a" ) ", " s( link "u" ""( "a~~" ) ) ", " footnote "~~n~~" " " s( html "<b>" ) html "</b>" "~~"
fence "~~~x" 2-6 "\n~~a\nb~~"
.

Struck text by one character (+strikethrough +strikethrough_single_tilde)
.
~a~ ~~b~~ ~c~~ ~~d~ ~~~e~~~ ~a ~~b~~ c~ ~~a ~b~ c~~ a~b~c \~d~ ~*e~*
.
paragraph 0-1 "~a~ ~~b~~ ~c~~ ~~d~ ~~~e~~~ ~a ~~b~~ c~ ~~a ~b~ c~~ a~b~c \\~d~ ~*e~*"
= s( "a" ) " " s( "b" ) " ~c~~ ~~d~ ~~~e~~~ " s( "a " s( "b" ) " c" ) " " s( "a " s( "b" ) " c" ) " a" s( "b" ) "c " escaped "~" "d~ " s( "*e" ) "*"
.

One character without struck text (+strikethrough_single_tilde)
.
~a~ ~~b~~
.
paragraph 0-1 "~a~ ~~b~~"
= "~a~ ~~b~~"
.

What stands behind the box of a task (+tasklist)
.
- [x] # heading
- [x] > quote
- [x] - child
- [x] ---
- [x]   foo
- [x] 	 foo
- [x] 　foo
- [x]　foo
- [x] 
  foo

* [x] 
foo

1. [x] 

2. b

- [x] heading
  ---
- [ ] a
  : b
.
list - 0-11
 item - [x] 0-1
  text 0-1 "# heading"
  = "# heading"
 item - [x] 1-2
  text 1-2 "> quote"
  = "> quote"
 item - [x] 2-3
  text 2-3 "- child"
  = "- child"
 item - [x] 3-4
  text 3-4 "---"
  = "---"
 item - [x] 4-5
  text 4-5 "foo"
  = "foo"
 item - [x] 5-6
  text 5-6 "foo"
  = "foo"
 item - [x] 6-7
  text 6-7 "　foo"
  = "　foo"
 item - 7-8
  text 7-8 "[x]　foo"
  = "[x]　foo"
 item - [x] 8-11
  text 8-10 "foo"
  = "foo"
list * 11-14
 item * [x] 11-14
  text 11-13 "foo"
  = "foo"
list 1. 14-18
 item 1. [x] 14-16
  paragraph 14-15 ""
  =
 item 2. 16-18
  paragraph 16-17 "b"
  = "b"
list - 18-22
 item - 18-20
  heading2 18-20 "[x] heading"
  = "[x] heading"
 item - [ ] 20-22
  text 20-22 "a\n: b"
  = "a" soft ": b"
.

Math between dollar signs (+dollarmath)
.
a $b$ $ c $ d\$e$f\$g$ 1$h$2

You pay $5 and $10.

*$i*$* [$j$](/u) ![$k$](/u) `$`l$` $m`$` <http://a$b$>

$n
o$ \\$p$ $$

$$q$$ r $$s
.
paragraph 0-1 "a $b$ $ c $ d\\$e$f\\$g$ 1$h$2"
= "a " $ "b" " " $ " c " " d" escaped "$" "e" $ "f\\$g" " 1" $ "h" "2"
paragraph 2-3 "You pay $5 and $10."
= "You pay " $ "5 and " "10."
paragraph 4-5 "*$i*$* [$j$](/u) ![$k$](/u) `$`l$` $m`$` <http://a$b$>"
= em( $ "i*" ) " " link "/u" ""( $ "j" ) " " image "/u" ""( $ "k" ) " " ` "$" "l" $ "` " "m" ` "$" " " autolink "http://a$b$" "http://a$b$"
paragraph 6-8 "$n\no$ \\\\$p$ $$"
= $ "n\no" " " escaped "\\" $ "p" " $$"
paragraph 9-10 "$$q$$ r $$s"
= "$" $ "q" $ " r " "$s"
.

Math as a block (+dollarmath)
.
$$a$$

$$ b
  c

$$

$$
d \$$

$$e$$ f

$$$$

$$$g
$$

    $$h$$

i
$$
j
$$
.
math 0-1 "a"
math 2-6 " b\n  c\n\n"
math 7-9 "\nd \\"
paragraph 10-11 "$$e$$ f"
= "$" $ "e" "$ f"
math 12-13 ""
math 14-16 "$g\n"
code 17-18 "$$h$$"
paragraph 19-23 "i\n$$\nj\n$$"
= "i" soft "$" $ "\nj\n" "$"
.

Math with a label (+dollarmath)
.
$$a$$ (b)

$$
c
$$(d  e f)

$$ g $$ (h)i)

$$ (j)

$$ k $$ ( l (m)

$$ n (o)

$$
p (q)
$$ ()
$$
.
math "b" 0-1 "a"
math "d-e-f" 2-5 "\nc\n"
paragraph 6-7 "$$ g $$ (h)i)"
= "$" $ " g " "$ (h)i)"
math "j" 8-9 ""
math "-l-(m" 10-11 " k "
math 12-15 " n (o)\n\n"
paragraph 15-18 "p (q)\n$$ ()\n$$"
= "p (q)" soft "$" $ " ()\n" "$"
.

Math in other blocks (+dollarmath)
.
# a $b$

$c$
===

> $$
> d
>
> e
> $$
f

- $$g$$
- $$
  h
  $$ (i)
- $$
j
  $$

| $k$ | $l\|m$ |
| --- | ------ |
| $n | o$ |

1. $$
   p

$$
.
heading1 0-1 "a $b$"
= "a " $ "b"
heading1 2-4 "$c$"
= $ "c"
quote 5-10
 math 5-10 "\nd\n\ne\n"
paragraph 10-11 "f"
= "f"
list - 12-20
 item - 12-13
  math 12-13 "g"
 item - 13-16
  math "i" 13-16 "\n  h\n  "
 item - 16-20
  math 16-19 "\nj\n  "
table 20-23
 row 20-21
  cell 20-21 "$k$"
  = $ "k"
  cell 20-21 "$l|m$"
  = $ "l|m"
 row 22-23
  cell 22-23 "$n"
  = "$n"
  cell 22-23 "o$"
  = "o$"
list 1. 24-28
 item 1. 24-28
  math 24-28 "\n   p\n\n"
.

Math has no labels (+dollarmath -dmath_allow_labels)
.
$$a$$ (b)

$$
c
$$ (d)
$$
.
paragraph 0-1 "$$a$$ (b)"
= "$" $ "a" "$ (b)"
math 2-6 "\nc\n$$ (d)\n"
.

Math has no spaces beside its dollar signs (+dollarmath -dmath_allow_space)
.
$a$ $ b$ $c $ $d
$ e$ f$

$$ g $$
.
paragraph 0-2 "$a$ $ b$ $c $ $d\n$ e$ f$"
= $ "a" " $ b$ $c $ $d" soft "$ e$ f$"
math 3-4 " g "
.

Math has no digits beside its dollar signs (+dollarmath -dmath_allow_digits)
.
You pay $5 and $10, or $a$1 or 1$b$ and $2$.
.
paragraph 0-1 "You pay $5 and $10, or $a$1 or 1$b$ and $2$."
= "You pay $5 and " $ "10, or " "a" $ "1 or 1" "b$ and " $ "2" "."
.

Two dollar signs within a text (+dollarmath +dmath_double_inline)
.
a $$b$$ $$ c $ d $$ $$$$ $$e$ $$f\$$$ $g$

$$h$$ i
.
paragraph 0-1 "a $$b$$ $$ c $ d $$ $$$$ $$e$ $$f\\$$$ $g$"
= "a " $$ "b" " " $$ " c $ d " " $" $$ "$ " "e" $ " " $ "f\\$" $ " " "g$"
paragraph 2-3 "$$h$$ i"
= $$ "h" " i"
.

Two dollar signs within a text without spaces and digits (+dollarmath +dmath_double_inline -dmath_allow_space -dmath_allow_digits)
.
a $$ b $$ c$$d$$1 1$$e$$
.
paragraph 0-1 "a $$ b $$ c$$d$$1 1$$e$$"
= "a " $$ " b " " c$" $ "d" $ "1 1" $ "e" "$"
.

Only math within a text (+dollarmath -math_block)
.
$$a$$

$b$
.
paragraph 0-1 "$$a$$"
= "$" $ "a" "$"
paragraph 2-3 "$b$"
= $ "b"
.

Only math as a block (+dollarmath -math_inline)
.
$$a$$

$b$
.
math 0-1 "a"
paragraph 2-3 "$b$"
= "$b$"
.

Escaped dollar signs without escapes (+dollarmath -escape)
.
\$a$b$ \\$c$
.
paragraph 0-1 "\\$a$b$ \\\\$c$"
= "\\$a" $ "b" " \\\\" $ "c"
.

Without either extension
.
$a$ \$

$$
b *c*
$$ (d)
.
paragraph 0-1 "$a$ \\$"
= "$a$ " escaped "$"
paragraph 2-5 "$$\nb *c*\n$$ (d)"
= "$$" soft "b " em( "c" ) soft "$$ (d)"
.

Environments (+amsmath)
.
\begin{align}
a

 b
\end{align}
b
\begin{gather*}c\end{gather*}
.
amsmath numbered 0-5 "\\begin{align}\na\n\n b\n\\end{align}"
paragraph 5-6 "b"
= "b"
amsmath 6-7 "\\begin{gather*}c\\end{gather*}"
.

Environments in quotes, lists, notes and tables (+amsmath)
.
> \begin{align}
>   a
> \end{align}

- \begin{align}
  a
  \end{align}

[^a]: \begin{align}
    a
    \end{align}

| a |
| - |
\begin{align} | \end{align}
.
quote 0-3
 amsmath numbered 0-3 "\\begin{align}\n  a\n\\end{align}"
list - 4-8
 item - 4-8
  amsmath numbered 4-7 "\\begin{align}\na\n\\end{align}"
footnote "a" 8-12
 amsmath numbered 8-11 "\\begin{align}\na\n\\end{align}"
table 12-14
 row 12-13
  cell 12-13 "a"
  = "a"
amsmath numbered 14-15 "\\begin{align} | \\end{align}"
.

An environment with a line that lacks its > (+amsmath)
.
> \begin{align}
a
> \end{align}

\begin{align}
\end{align*}
.
quote 0-3
 amsmath numbered 0-3 "\\begin{align}\na\n\\end{align}"
paragraph 4-6 "\\begin{align}\n\\end{align*}"
= "\\begin{align}" soft "\\end{align*}"
.

Environments between items and in dollars (+amsmath +dollarmath)
.
- a
\begin{align}
\end{align}
- $$
  \begin{align}
  \end{align}
  $$
.
list - 0-7
 item - 0-3
  text 0-3 "a\n\\begin{align}\n\\end{align}"
  = "a" soft "\\begin{align}" soft "\\end{align}"
 item - 3-7
  math 3-7 "\n  \\begin{align}\n  \\end{align}\n  "
.

An environment closed outside of its item (+amsmath)
.
- \begin{align}
a
\end{align}

b
.
list - 0-4
 item - 0-4
  amsmath numbered 0-3 "\\begin{align}\na\n\\end{align}"
paragraph 4-5 "b"
= "b"
.

No environments by the name of the rule (+amsmath -amsmath)
.
\begin{align}
\end{align}
.
paragraph 0-2 "\\begin{align}\n\\end{align}"
= "\\begin{align}" soft "\\end{align}"
.

Signs for characters (+replacements)
.
(c) (TM)--a ... ?.... !!!!! ,,, +- a---b -- \... &#46;.. `...` ![--](--) [--](/-- "--")

<http://a--b> <b c="--"> {a--b}`--` a *b--*c -- *--* ?!… ----
.
paragraph 0-1 "(c) (TM)--a ... ?.... !!!!! ,,, +- a---b -- \\... &#46;.. `...` ![--](--) [--](/-- \"--\")"
= "© ™–a … ?.. !!! , ± a—b – " escaped "." "… " entity "." "… " ` "..." " " image "--" ""( "--" ) " " link "/--" "--"( "–" )
paragraph 2-3 "<http://a--b> <b c=\"--\"> {a--b}`--` a *b--*c -- *--* ?!… ----"
= autolink "http://a--b" "http://a--b" " " html "<b c=\"--\">" " " role a--b "--" " a *b–*c – " em( "–" ) " ?!.. ----"
.

Curly quotes (+smartquotes)
.
"a 'b' c" it's 6'2" *"a*" "`a`" \"a" &quot;a" ("a") “"a"” "[a"](/u 'a "b"')

"a

b" <b c='d'> '<b>'a' '{a}`'b'` ![a "b" 'c'](/u) "<http://a>" ' "
.
paragraph 0-1 "\"a 'b' c\" it's 6'2\" *\"a*\" \"`a`\" \\\"a\" &quot;a\" (\"a\") “\"a\"” \"[a\"](/u 'a \"b\"')"
= "“a ‘b’ c” it’s 6’2\" " em( "\"a" ) "\" “" ` "a" "” " escaped "\"" "a\" " entity "\"" "a\" (“a”) ““a”” \"" link "/u" "a \"b\""( "a\"" )
paragraph 2-3 "\"a"
= "\"a"
paragraph 4-5 "b\" <b c='d'> '<b>'a' '{a}`'b'` ![a \"b\" 'c'](/u) \"<http://a>\" ' \""
= "b\" " html "<b c='d'>" " '" html "<b>" "‘a’ '" role a "'b'" " " image "/u" ""( "a \"b\" 'c'" ) " “" autolink "http://a" "http://a" "” ’ \""
.

Curly quotes and signs (+smartquotes +replacements +strikethrough)
.
"a"-- '--' "~~a"~~ "...a..." a--"b" (c)'d'

| "a" | 'b |
| --- | ---- |
| c' | "...\|" |
.
paragraph 0-1 "\"a\"-- '--' \"~~a\"~~ \"...a...\" a--\"b\" (c)'d'"
= "“a”-- ‘–’ \"" s( "a\"" ) " “…a…” a–“b” ©‘d’"
table 2-5
 row 2-3
  cell 2-3 "\"a\""
  = "“a”"
  cell 2-3 "'b"
  = "'b"
 row 4-5
  cell 4-5 "c'"
  = "c’"
  cell 4-5 "\"...|\""
  = "“…|”"
.

One of the two (+smartquotes +replacements -replacements)
.
"a..."
.
paragraph 0-1 "\"a...\""
= "“a...”"
.

Addresses without brackets (+linkify)
.
See https://example.org/a_b_(c), http://a b.org. //c.de/?a=&amp; mailto:d@e "f@g.com" h@i xhttp://j.k l.m

example.org/*n* *example.org* `example.org` \example.org http\://example.org <b title="example.org"> \*example.org

[example.org](/u) ![example.org *a*](/u) <a href="/u">example.org</a> <https://example.org> {a}`example.org`

| example.org\|a | http://a\|b.org |
| --- | --- |

[http://a.b/*c*&amp;](/u) [http://a.b/*c*]
.
paragraph 0-1 "See https://example.org/a_b_(c), http://a b.org. //c.de/?a=&amp; mailto:d@e \"f@g.com\" h@i xhttp://j.k l.m"
= "See " autolink "https://example.org/a_b_(c)" "https://example.org/a_b_(c)" ", " autolink "http://a" "http://a" " " autolink "http://b.org" "b.org" ". " autolink "//c.de/?a=" "//c.de/?a=" entity "&" " " autolink "mailto:d@e" "mailto:d@e" " \"" autolink "mailto:f@g.com" "f@g.com" "\" h@i xhttp://j.k l.m"
paragraph 2-3 "example.org/*n* *example.org* `example.org` \\example.org http\\://example.org <b title=\"example.org\"> \\*example.org"
= autolink "http://example.org/" "example.org/" em( "n" ) " " em( autolink "http://example.org" "example.org" ) " " ` "example.org" " \\example.org http" escaped ":" "//example.org " html "<b title=\"example.org\">" " " escaped "*" "example.org"
paragraph 4-5 "[example.org](/u) ![example.org *a*](/u) <a href=\"/u\">example.org</a> <https://example.org> {a}`example.org`"
= link "/u" ""( "example.org" ) " " image "/u" ""( "example.org " em( "a" ) ) " " html "<a href=\"/u\">" "example.org" html "</a>" " " autolink "https://example.org" "https://example.org" " " role a "example.org"
table 6-8
 row 6-7
  cell 6-7 "example.org|a"
  = "example.org|a"
  cell 6-7 "http://a|b.org"
  = autolink "http://a%7Cb.org" "http://a|b.org"
paragraph 9-10 "[http://a.b/*c*&amp;](/u) [http://a.b/*c*]"
= link "/u" ""( "http://a.b/" em( "c" ) entity "&" ) " [" autolink "http://a.b/*c" "http://a.b/*c" "*]"
.

Addresses with a scheme only (+linkify -linkify_fuzzy_links)
.
example.org me@example.org https://example.org //example.org
.
paragraph 0-1 "example.org me@example.org https://example.org //example.org"
= "example.org " autolink "mailto:me@example.org" "me@example.org" " " autolink "https://example.org" "https://example.org" " " autolink "//example.org" "//example.org"
.

The rule turned off (+linkify -linkify)
.
https://example.org
.
paragraph 0-1 "https://example.org"
= "https://example.org"
.

Addresses as on GitHub (+gfm_autolink)
.
www.example.org/a(b), (www.example.org/c)) https://d me@example.org mailto:e@f.g/h xmpp:e@f.g/h, ftp://i.j

*www.example.org* "www.example.org" [www.example.org](/u) \www.example.org <a>www.example.org</a> example.org
.
paragraph 0-1 "www.example.org/a(b), (www.example.org/c)) https://d me@example.org mailto:e@f.g/h xmpp:e@f.g/h, ftp://i.j"
= autolink "http://www.example.org/a(b)" "www.example.org/a(b)" ", (" autolink "http://www.example.org/c" "www.example.org/c" ")) " autolink "https://d" "https://d" " " autolink "mailto:me@example.org" "me@example.org" " " autolink "mailto:e@f.g" "mailto:e@f.g" "/h " autolink "xmpp:e@f.g/h" "xmpp:e@f.g/h" ", ftp://i.j"
paragraph 2-3 "*www.example.org* \"www.example.org\" [www.example.org](/u) \\www.example.org <a>www.example.org</a> example.org"
= em( autolink "http://www.example.org" "www.example.org" ) " \"www.example.org\" " link "/u" ""( "www.example.org" ) " \\www.example.org " html "<a>" "www.example.org" html "</a>" " example.org"
.

Without one of its rules (+gfm_autolink -gfm_autolink_www)
.
www.example.org http://example.org me@example.org
.
paragraph 0-1 "www.example.org http://example.org me@example.org"
= "www.example.org " autolink "http://example.org" "http://example.org" " " autolink "mailto:me@example.org" "me@example.org"
.

Without the two others (+gfm_autolink -gfm_autolink_protocol -gfm_autolink_email)
.
www.example.org http://example.org me@example.org
.
paragraph 0-1 "www.example.org http://example.org me@example.org"
= autolink "http://www.example.org" "www.example.org" " http://example.org me@example.org"
.

Both kinds of addresses (+gfm_autolink +linkify)
.
www.example.org/a) example.org https://example.org/b. me@example.org
.
paragraph 0-1 "www.example.org/a) example.org https://example.org/b. me@example.org"
= autolink "http://www.example.org/a" "www.example.org/a" ") " autolink "http://example.org" "example.org" " " autolink "https://example.org/b" "https://example.org/b" ". " autolink "mailto:me@example.org" "me@example.org"
.

Signs and quotes beside addresses (+linkify +replacements +smartquotes)
.
"example.org/a--b" -- 'https://example.org/(c)' (c)... "me@example.org"...
.
paragraph 0-1 "\"example.org/a--b\" -- 'https://example.org/(c)' (c)... \"me@example.org\"..."
= "“" autolink "http://example.org/a--b" "example.org/a--b" "” – ‘" autolink "https://example.org/(c)" "https://example.org/(c)" "’ ©… “" autolink "mailto:me@example.org" "me@example.org" "”…"
.

Substitutions (+substitution)
.
{{ a }}
{{b|join("}, {")}}
c {{ d.e
  [0] }}} *{{ *f* }}* `{{g}}` \{{h}} [{{ ] }}](/u) ![{{i}}](/u)
{{j}}

# {{ k }}

    {{ l }}

> {{m}}

|{{n}}|{{ o | p }}|
|-|-|
```{{q}}
{{r}}
```
{{}} {{ s
.
substitution "a" 0-1
substitution "b|join(\"}, {\")" 1-2
paragraph 2-5 "c {{ d.e\n  [0] }}} *{{ *f* }}* `{{g}}` \\{{h}} [{{ ] }}](/u) ![{{i}}](/u)\n{{j}}"
= "c " substitution "d.e\n  [0]" "} " em( substitution "*f*" ) " " ` "{{g}}" " " escaped "{" "{h}} " link "/u" ""( substitution "]" ) " " image "/u" ""( substitution "i" ) soft substitution "j"
heading1 6-7 "{{ k }}"
= substitution "k"
code 8-9 "{{ l }}"
quote 10-11
 substitution "m" 10-11
paragraph 12-14 "|{{n}}|{{ o | p }}|\n|-|-|"
= "|" substitution "n" "|" substitution "o | p" "|" soft "|-|-|"
fence "```{{q}}" 14-17 "{{r}}"
paragraph 17-18 "{{}} {{ s"
= substitution "" " {{ s"
.

Not where a rule is turned off (+substitution -substitution_block)
.
{{ a }}

b {{ c }}
.
paragraph 0-1 "{{ a }}"
= substitution "a"
paragraph 2-3 "b {{ c }}"
= "b " substitution "c"
.

Nor within a text (+substitution -substitution_inline)
.
{{ a }}

b {{ c }}
.
substitution "a" 0-1
paragraph 2-3 "b {{ c }}"
= "b {{ c }}"
.

Substitutions beside other extensions (+substitution +colon_fence +dollarmath +smartquotes +replacements +linkify)
.
{{ a }}
:::{b} c
$${{d}}$$ $e{{$ f }}
:::
"{{ g }}" '{{"h"}}' {{(c)}}... https://example.org/{{i}} https://example.org{{j}} [https://a.org/{{k}}](/u)
.
substitution "a" 0-1
fence ":::{b} c" 1-4 "$${{d}}$$ $e{{$ f }}"
paragraph 4-5 "\"{{ g }}\" '{{\"h\"}}' {{(c)}}... https://example.org/{{i}} https://example.org{{j}} [https://a.org/{{k}}](/u)"
= "“" substitution "g" "” ‘" substitution "\"h\"" "’ " substitution "(c)" "… " autolink "https://example.org/%7B%7Bi%7D" "https://example.org/{{i}" "} " autolink "https://example.org" "https://example.org" substitution "j" " " link "/u" ""( "https://a.org/" substitution "k" )
.

Attributes behind other markup (+attrs_inline)
.
`a`{#i .b c="d e"}f [g](/h){.i .j} ![k](/l){width=1}{.m
.n} <http://o>{#p}
.
paragraph 0-2 "`a`{#i .b c=\"d e\"}f [g](/h){.i .j} ![k](/l){width=1}{.m\n.n} <http://o>{#p}"
= ` "a" {"c":"d e","class":"b","id":"i"} "f " link "/h" "" {"class":"i j"}( "g" ) " " image "/l" "" {"class":"m n","width":"1"}( "k" ) " " autolink "http://o" "http://o" {"id":"p"}
.

A span is what has attributes and is no link (+attrs_inline)
.
[a *b*]{.c} [d]{.e} [f]{} [g [h]{.i} j]{#k} [l] {.m} [n]{o}

[d]: /d
.
paragraph 0-1 "[a *b*]{.c} [d]{.e} [f]{} [g [h]{.i} j]{#k} [l] {.m} [n]{o}"
= span {"class":"c"}( "a " em( "b" ) ) " " link "/d" "" {"class":"e"}( "d" ) " " span( "f" ) " " span {"id":"k"}( "g " span {"class":"i"}( "h" ) " j" ) " [l] {.m} [n]{o}"
definition 2-3 "D" "/d" ""
.

A span is no link's text but an image's (+attrs_inline)
.
[a [b]{.c}](/d) ![a [b]{.c}](/d) [`e`{.f}](/g)
.
paragraph 0-1 "[a [b]{.c}](/d) ![a [b]{.c}](/d) [`e`{.f}](/g)"
= "[a " span {"class":"c"}( "b" ) "](/d) " image "/d" ""( "a " span {"class":"c"}( "b" ) ) " " link "/g" ""( ` "e" {"class":"f"} )
.

Attributes stand directly behind what may have some (+attrs_inline +strikethrough +dollarmath +substitution)
.
a{.b} *c*{.d} ~~e~~{.f} $g${.h} {{ i }}{.j} {k}`l`{.m} [^n]{.o} <p>{.q} \`r`{.s}
.
paragraph 0-1 "a{.b} *c*{.d} ~~e~~{.f} $g${.h} {{ i }}{.j} {k}`l`{.m} [^n]{.o} <p>{.q} \\`r`{.s}"
= "a{.b} " em( "c" ) "{.d} " s( "e" ) "{.f} " $ "g" "{.h} " substitution "i" "{.j} " role k "l" "{.m} " footnote "n" "{.o} " html "<p>" "{.q} " escaped "`" "r`{.s}"
.

Comments in attributes (+attrs_inline)
.
`a`{.b % c } % .d} `e`{.f % g}

`h`{.i % j}
.
paragraph 0-1 "`a`{.b % c } % .d} `e`{.f % g}"
= ` "a" {"class":"b d"} " " ` "e" {"class":"f"}
paragraph 2-3 "`h`{.i % j}"
= ` "h" {"class":"i"}
.

What is no attribute (+attrs_inline)
.
`a`{.b,c} `d`{e=f.g} `h`{i="j{k"} `l`{=m} `n`{o='p'} `q`{r
.
paragraph 0-1 "`a`{.b,c} `d`{e=f.g} `h`{i=\"j{k\"} `l`{=m} `n`{o='p'} `q`{r"
= ` "a" "{.b,c} " ` "d" "{e=f.g} " ` "h" "{i=\"j{k\"} " ` "l" "{=m} " ` "n" "{o='p'} " ` "q" "{r"
.

Behind addresses without brackets (+attrs_inline +gfm_autolink)
.
me@example.org{.a} www.example.org {.b}
.
paragraph 0-1 "me@example.org{.a} www.example.org {.b}"
= autolink "mailto:me@example.org" "me@example.org" {"class":"a"} " " autolink "http://www.example.org" "www.example.org" " {.b}"
.

In curly quotes (+attrs_inline +smartquotes)
.
"[a "b"]{.c} 'd'"
.
paragraph 0-1 "\"[a \"b\"]{.c} 'd'\""
= "“" span {"class":"c"}( "a “b”" ) " ‘d’”"
.

Of images alone (+attrs_image)
.
![a](/b){.c}{.d} [e](/f){.g} `h`{.i} [j]{.k}
.
paragraph 0-1 "![a](/b){.c}{.d} [e](/f){.g} `h`{.i} [j]{.k}"
= image "/b" "" {"class":"c d"}( "a" ) " " link "/f" ""( "e" ) "{.g} " ` "h" "{.i} [j]{.k}"
.

Not without their rule (+attrs_inline -attr)
.
`a`{.b} [c]{.d}{.e}
.
paragraph 0-1 "`a`{.b} [c]{.d}{.e}"
= ` "a" "{.b} " span {"class":"d"}( "c" ) "{.e}"
.

Nor spans without theirs (+attrs_inline -span)
.
`a`{.b} [c]{.d}
.
paragraph 0-1 "`a`{.b} [c]{.d}"
= ` "a" {"class":"b"} " [c]{.d}"
.

Attributes above blocks (+attrs_block)
.
{#a .b}
{.c d=e}
f

{.g}

- {.h}
  i

{.j}
> k

{.l}
# m

{.n}
```o
p
```

{.q}
r | s
--|--

{.t}
1. u
.
paragraph 2-3 "f" {"class":"b c","d":"e","id":"a"}
= "f"
list - 6-9 {"class":"g"}
 item - 6-9
  text 7-8 "i" {"class":"h"}
  = "i"
quote 10-11 {"class":"j"}
 paragraph 10-11 "k"
 = "k"
heading1 13-14 "m" {"class":"l"}
= "m"
fence "```o" 16-19 "p" {"class":"n"}
table 21-23 {"class":"q"}
 row 21-22
  cell 21-22 "r"
  = "r"
  cell 21-22 "s"
  = "s"
list 1. 25-26 {"class":"t"}
 item 1. 25-26
  text 25-26 "u"
  = "u"
.

They do not end a paragraph (+attrs_block)
.
a
{.b}

{.c}
d
{.e}
.
paragraph 0-2 "a\n{.b}"
= "a" soft "{.b}"
paragraph 4-6 "d\n{.e}" {"class":"c"}
= "d" soft "{.e}"
.

They are about nothing at the end (+attrs_block)
.
> a
>
> {.b}

c

{.d}
.
quote 0-3
 paragraph 0-1 "a"
 = "a"
paragraph 4-5 "c"
= "c"
.

They pass over link definitions (+attrs_block)
.
{.a}
[b]: /c

d
.
paragraph 3-4 "d" {"class":"a"}
= "d"
definition 1-2 "B" "/c" ""
.

Attributes above other blocks (+attrs_block +deflist +dollarmath +alert +colon_fence)
.
{.a}
***

{.b}
% c

{.d}
(e)=
{.f}
+++
{.g}
h
: i

{.j}
$$k$$

{.l}
> [!NOTE]
> m

{.n}
:::{o}
:::

{.p}
<div>
.
hr 1-2 {"class":"a"}
comment 4-5 " c" {"class":"b"}
target "e" 7-8 {"class":"d"}
break "" 9-10 {"class":"f"}
definitions 11-14 {"class":"g"}
 term 11 "h"
 = "h"
 definition -14
  text 12-13 "i"
  = "i"
math 15-16 "k" {"class":"j"}
alert note 18-20 {"class":"l"}
 paragraph 19-20 "m"
 = "m"
fence ":::{o}" 22-24 "" {"class":"n"}
html 26-27 "<div>" {"class":"p"}
.

What is no line of attributes (+attrs_block)
.
{.a

{a}

    {.b}

b {.c}
.
paragraph 0-1 "{.a"
= "{.a"
paragraph 2-3 "{a}"
= "{a}"
code 4-5 "{.b}"
paragraph 6-7 "b {.c}"
= "b {.c}"
.

Without their rule (+attrs_block -attr)
.
{.a}
b
.
paragraph 0-2 "{.a}\nb"
= "{.a}" soft "b"
.
