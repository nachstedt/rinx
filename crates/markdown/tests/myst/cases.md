Table: alignment, missing and surplus cells
.
| a | b | *c* | d
|:--|:-:|--:|---
| 1 | 2 | 3 | 4 | 5 |
6
||7|
.
table 0-5
 row 0-1
  cell left 0-1 "a"
  = "a"
  cell center 0-1 "b"
  = "b"
  cell right 0-1 "*c*"
  = em( "c" )
  cell 0-1 "d"
  = "d"
 row 2-3
  cell left 2-3 "1"
  = "1"
  cell center 2-3 "2"
  = "2"
  cell right 2-3 "3"
  = "3"
  cell 2-3 "4"
  = "4"
 row 3-4
  cell left 3-4 "6"
  = "6"
  cell center 3-4 ""
  =
  cell right 3-4 ""
  =
  cell 3-4 ""
  =
 row 4-5
  cell left 4-5 ""
  =
  cell center 4-5 "7"
  = "7"
  cell right 4-5 ""
  =
  cell 4-5 ""
  =
.

Table: escaped lines within markup
.
| `a\|b` | *c*\| | [d\|](u) |
|-|-|-|
| \\| | {e}`f\|g` | <h i="\|"> |
| \| \|\| | x\ | \\\| |
.
table 0-4
 row 0-1
  cell 0-1 "`a|b`"
  = ` "a|b"
  cell 0-1 "*c*|"
  = em( "c" ) "|"
  cell 0-1 "[d|](u)"
  = link "u" ""( "d|" )
 row 2-3
  cell 2-3 "\\|"
  = escaped "|"
  cell 2-3 "{e}`f|g`"
  = role e "f|g"
  cell 2-3 "<h i=\"|\">"
  = html "<h i=\"|\">"
 row 3-4
  cell 3-4 "| ||"
  = "| ||"
  cell 3-4 "x\\"
  = "x\\"
  cell 3-4 "\\\\|"
  = escaped "\\" "|"
.

Table: after a paragraph, in a quote and in a list
.
a
b | c
--|--
d | e

> f|g
> -|-
> h|i
j|k

- l

  m|n
  -|-
  o|p
q
.
paragraph 0-1 "a"
= "a"
table 1-4
 row 1-2
  cell 1-2 "b"
  = "b"
  cell 1-2 "c"
  = "c"
 row 3-4
  cell 3-4 "d"
  = "d"
  cell 3-4 "e"
  = "e"
quote 5-8
 table 5-8
  row 5-6
   cell 5-6 "f"
   = "f"
   cell 5-6 "g"
   = "g"
  row 7-8
   cell 7-8 "h"
   = "h"
   cell 7-8 "i"
   = "i"
paragraph 8-9 "j|k"
= "j|k"
list - 10-15
 item - 10-15
  paragraph 10-11 "l"
  = "l"
  table 12-15
   row 12-13
    cell 12-13 "m"
    = "m"
    cell 12-13 "n"
    = "n"
   row 14-15
    cell 14-15 "o"
    = "o"
    cell 14-15 "p"
    = "p"
paragraph 15-16 "q"
= "q"
.

Table: what ends one
.
a|b
-|-
c
% d

a|b
-|-
(e)=

a|b
-|-
+++

a|b
-|-
[^f]: g

a|b
-|-
<b>
<div>
.
table 0-3
 row 0-1
  cell 0-1 "a"
  = "a"
  cell 0-1 "b"
  = "b"
 row 2-3
  cell 2-3 "c"
  = "c"
  cell 2-3 ""
  =
comment 3-4 " d"
table 5-7
 row 5-6
  cell 5-6 "a"
  = "a"
  cell 5-6 "b"
  = "b"
target "e" 7-8
table 9-11
 row 9-10
  cell 9-10 "a"
  = "a"
  cell 9-10 "b"
  = "b"
break "" 11-12
table 13-16
 row 13-14
  cell 13-14 "a"
  = "a"
  cell 13-14 "b"
  = "b"
 row 15-16
  cell 15-16 "[^f]: g"
  = footnote "f" ": g"
  cell 15-16 ""
  =
table 17-20
 row 17-18
  cell 17-18 "a"
  = "a"
  cell 17-18 "b"
  = "b"
 row 19-20
  cell 19-20 "<b>"
  = html "<b>"
  cell 19-20 ""
  =
html 20-21 "<div>"
.

Table: no header
.
a|b
-

a|b
-|-|-

a|b
- | -

a|b
-|- |x
.
heading2 0-2 "a|b"
= "a|b"
paragraph 3-5 "a|b\n-|-|-"
= "a|b" soft "-|-|-"
paragraph 6-7 "a|b"
= "a|b"
list - 7-9
 item - 7-9
  text 7-8 "| -"
  = "| -"
paragraph 9-11 "a|b\n-|- |x"
= "a|b" soft "-|- |x"
.

Table: a link definition ends above one
.
[a]: /u
b|[a]
-|-

[b
c|d
-|-
.
table 1-3
 row 1-2
  cell 1-2 "b"
  = "b"
  cell 1-2 "[a]"
  = link "/u" ""( "a" )
paragraph 4-5 "[b"
= "[b"
table 5-7
 row 5-6
  cell 5-6 "c"
  = "c"
  cell 5-6 "d"
  = "d"
definition 0-1 "A" "/u" ""
.

Table: Unicode spaces around cells
.
　| a |   |
|-|-|
|  b | c
 
d
.
table 0-3
 row 0-1
  cell 0-1 "a"
  = "a"
  cell 0-1 ""
  =
 row 2-3
  cell 2-3 "b"
  = "b"
  cell 2-3 "c"
  = "c"
paragraph 3-5 " \nd"
= " " soft "d"
.

Table: footnotes and roles
.
| [^a] | {b}`c` |
|---|---|
| [[^a]](u) | {b}`c | d` |
.
table 0-3
 row 0-1
  cell 0-1 "[^a]"
  = footnote "a"
  cell 0-1 "{b}`c`"
  = role b "c"
 row 2-3
  cell 2-3 "[[^a]](u)"
  = "[" footnote "a" "](u)"
  cell 2-3 "{b}`c"
  = "{b}`c"
.

Front matter: text behind the dashes
.
--- a: 1
b: 2
--- c
 -----
.
front_matter 0-4 "b: 2\n--- c"
.

Front matter: not closed
.
---
a: 1

b
.
hr 0-1
paragraph 1-2 "a: 1"
= "a: 1"
paragraph 3-4 "b"
= "b"
.

Front matter: not on the first line
.

---
a: 1
---
.
hr 1-2
heading2 2-4 "a: 1"
= "a: 1"
.

Front matter: in a list item on the first line
.
- --- a
  b
  ---
  c
- d
.
list - 0-5
 item - 0-4
  front_matter 0-3 "  b"
  text 3-4 "c"
  = "c"
 item - 4-5
  text 4-5 "d"
  = "d"
.

Front matter: closed by the end of the item
.
- --- a
  b
c
.
list - 0-2
 item - 0-2
  front_matter 0-2 "  b"
paragraph 2-3 "c"
= "c"
.

Comments, breaks and targets one after another
.
% a
+++ b
(c)=
% d
% e
(f)=
(g)=
+++
+++ {"h": 1}
.
comment 0-1 " a"
break "b" 1-2
target "c" 2-3
comment 3-5 " d\n e"
target "f" 5-6
target "g" 6-7
break "" 7-8
break "{\"h\": 1}" 8-9
.

They end a paragraph, a quote and a list item
.
a
% b
c
(d)=
e
+++
> f
% g

> h
(i)=

- j
(k)=
- l
% m
- n
+++
.
paragraph 0-1 "a"
= "a"
comment 1-2 " b"
paragraph 2-3 "c"
= "c"
target "d" 3-4
paragraph 4-5 "e"
= "e"
break "" 5-6
quote 6-7
 paragraph 6-7 "f"
 = "f"
comment 7-8 " g"
quote 9-10
 paragraph 9-10 "h"
 = "h"
target "i" 10-11
list - 12-13
 item - 12-13
  text 12-13 "j"
  = "j"
target "k" 13-14
list - 14-15
 item - 14-15
  text 14-15 "l"
  = "l"
comment 15-16 " m"
list - 16-17
 item - 16-17
  text 16-17 "n"
  = "n"
break "" 17-18
.

They end a definition
.
[a]:
% b
/c

[d]: /e
(f)=
'g'
.
paragraph 0-1 "[a]:"
= "[a]:"
comment 1-2 " b"
paragraph 2-3 "/c"
= "/c"
target "f" 5-6
paragraph 6-7 "'g'"
= "'g'"
definition 4-5 "D" "/e" ""
.

Indented, they are text or code
.
a
    % b
    (c)=

    % d

    (e)=
.
paragraph 0-3 "a\n    % b\n    (c)="
= "a" soft "% b" soft "(c)="
code 4-7 "% d\n\n(e)="
.

A comment takes lines indented by any number
.
- % a
% b

> % c
       % d
% e
.
list - 0-3
 item - 0-3
  comment 0-2 " a\n b"
quote 3-5
 comment 3-5 " c\n d"
comment 5-6 " e"
.

A break is no list
.
+ + +
+ + a
++++ b +
.
break "" 0-1
list + 1-2
 item + 1-2
  list + 1-2
   item + 1-2
    text 1-2 "a"
    = "a"
break "b +" 2-3
.

Targets that are none
.
(a) =

()=

(a)= b

( a )=

((a)=)=
.
paragraph 0-1 "(a) ="
= "(a) ="
paragraph 2-3 "()="
= "()="
paragraph 4-5 "(a)= b"
= "(a)= b"
target " a " 6-7
target "(a)=" 8-9
.

Roles: their names
.
{a}`b` {A-b_1+c:d}`e` {}`f` {g h}`i` {j.k}`l` {é}`m` { n}`o`
.
paragraph 0-1 "{a}`b` {A-b_1+c:d}`e` {}`f` {g h}`i` {j.k}`l` {é}`m` { n}`o`"
= role a "b" " " role A-b_1+c:d "e" " {}" ` "f" " {g h}" ` "i" " {j.k}" ` "l" " {é}" ` "m" " { n}" ` "o"
.

Roles: longer runs of backticks
.
{a}``b`c`` {a}`b``c` {a}``b``` {a}` `` ` {a}```b`` c``` d
.
paragraph 0-1 "{a}``b`c`` {a}`b``c` {a}``b``` {a}` `` ` {a}```b`` c``` d"
= role a "b`c" " " role a "b" ` "c" " " role a "b" ` " {a}" " " `` " ` {a}```b" " c``` d"
.

Roles: no end
.
{a}`b

{a}``b`

{a}

{a}`
.
paragraph 0-1 "{a}`b"
= "{a}`b"
paragraph 2-3 "{a}``b`"
= "{a}``b`"
paragraph 4-5 "{a}"
= "{a}"
paragraph 6-7 "{a}`"
= "{a}`"
.

Roles: over lines and beside other markup
.
*{a}`b*
c`* [{a}`]`](/u) `{a}`b` {a}`<b>`\
{a}`\`
.
paragraph 0-3 "*{a}`b*\nc`* [{a}`]`](/u) `{a}`b` {a}`<b>`\\\n{a}`\\`"
= em( role a "b* c" ) " " link "/u" ""( role a "]" ) " " ` "{a}" "b" ` " {a}" html "<b>" ` "\\ {a}" escaped "`"
.

Footnotes: links come first
.
[^a](/u) [^a][b] [^a] ![^a](/u) ![^a] [^a][^b]
[b][^a] [b] [^a b](/u)

[b]: /v
.
paragraph 0-2 "[^a](/u) [^a][b] [^a] ![^a](/u) ![^a] [^a][^b]\n[b][^a] [b] [^a b](/u)"
= link "/u" ""( "^a" ) " " link "/v" ""( "^a" ) " " footnote "a" " " image "/u" ""( "^a" ) " !" footnote "a" " " footnote "a" footnote "b" soft "[b]" footnote "a" " " link "/v" ""( "b" ) " " link "/u" ""( "^a b" )
definition 3-4 "B" "/v" ""
.

Footnotes: no link around one
.
[a [^b] c](/u) ![a [^b] c](/u) [![[^b]](/u)](/v)
.
paragraph 0-1 "[a [^b] c](/u) ![a [^b] c](/u) [![[^b]](/u)](/v)"
= "[a " footnote "b" " c](/u) " image "/u" ""( "a " footnote "b" " c" ) " " link "/v" ""( image "/u" ""( footnote "b" ) )
.

Footnotes: labels end at the first bracket
.
[^\] a [^`]`b` [^a[b] [^a[b](/u)](/v) [^<a:b]>c] [^*a] b*
.
paragraph 0-1 "[^\\] a [^`]`b` [^a[b] [^a[b](/u)](/v) [^<a:b]>c] [^*a] b*"
= footnote "\\" " a " footnote "`" ` "b" " " footnote "a[b" " " footnote "a[b" "(/u)](/v) " footnote "<a:b" ">c] " footnote "*a" " b*"
.

Footnotes: no labels
.
[^] [^ a] [^a
b] ^[a]
.
paragraph 0-2 "[^] [^ a] [^a\nb] ^[a]"
= "[^] [^ a] [^a" soft "b] ^[a]"
.

Footnotes: quotes below each other
.
[^a]: > ```
[^b]: > ```
[^c]: >
d
[^e]: > > ```
[^f]: > > g
.
footnote "a" 0-1
 quote 0-1
  fence "```" 0-1 ""
footnote "b" 1-2
 quote 1-2
  fence "```" 1-2 ""
footnote "c" 2-3
 quote 2-3
paragraph 3-4 "d"
= "d"
footnote "e" 4-5
 quote 4-5
  quote 4-5
   fence "```" 4-5 ""
footnote "f" 5-6
 quote 5-6
  quote 5-6
   paragraph 5-6 "g"
   = "g"
.

Footnotes: in a quote and in a list
.
> [^a]: b
>     c
>
>     d

- [^a]: b

      c
  d
.
quote 0-4
 footnote "a" 0-4
  paragraph 0-2 "b\nc"
  = "b" soft "c"
  paragraph 3-4 "d"
  = "d"
list - 5-9
 item - 5-9
  footnote "a" 5-9
   paragraph 5-6 "b"
   = "b"
   paragraph 7-9 "c\nd"
   = "c" soft "d"
.

Footnotes: tabs
.
[^a]:		b

[^a]:	b

	c

> [^a]:		b
.
footnote "a" 0-2
 paragraph 0-1 "b"
 = "b"
footnote "a" 2-6
 paragraph 2-3 "b"
 = "b"
 paragraph 4-5 "c"
 = "c"
quote 6-7
 footnote "a" 6-7
  paragraph 6-7 "b"
  = "b"
.

Footnotes: what they end
.
a
[^b]: c
[d]: /e
[^f]: g
- h
[^i]:

    j
.
paragraph 0-1 "a"
= "a"
footnote "b" 1-3
 paragraph 1-3 "c\n[d]: /e"
 = "c" soft "[d]: /e"
footnote "f" 3-4
 paragraph 3-4 "g"
 = "g"
list - 4-5
 item - 4-5
  text 4-5 "h"
  = "h"
footnote "i" 5-8
 paragraph 7-8 "j"
 = "j"
.

HTML is read as in CommonMark
.
<div>
(a)=

% b
<!-- c
+++
-->
d <e> www.example.org
.
html 0-2 "<div>\n(a)="
comment 3-4 " b"
html 4-7 "<!-- c\n+++\n-->"
paragraph 7-8 "d <e> www.example.org"
= "d " html "<e>" " www.example.org"
.

Footnotes of the plugin: Pandoc example
.
Here is a footnote reference,[^1] and another.[^longnote]

[^1]: Here is the footnote.

[^longnote]: Here's one with multiple blocks.

    Subsequent paragraphs are indented to show that they
belong to the previous footnote.

        { some.code }

    The whole paragraph can be indented, or just the first
    line.  In this way, multi-paragraph footnotes work like
    multi-paragraph list items.

This paragraph won't be part of the note, because it
isn't indented.
.
paragraph 0-1 "Here is a footnote reference,[^1] and another.[^longnote]"
= "Here is a footnote reference," footnote "1" " and another." footnote "longnote"
footnote "1" 2-4
 paragraph 2-3 "Here is the footnote."
 = "Here is the footnote."
footnote "longnote" 4-15
 paragraph 4-5 "Here's one with multiple blocks."
 = "Here's one with multiple blocks."
 paragraph 6-8 "Subsequent paragraphs are indented to show that they\nbelong to the previous footnote."
 = "Subsequent paragraphs are indented to show that they" soft "belong to the previous footnote."
 code 9-10 "{ some.code }"
 paragraph 11-14 "The whole paragraph can be indented, or just the first\nline.  In this way, multi-paragraph footnotes work like\nmulti-paragraph list items."
 = "The whole paragraph can be indented, or just the first" soft "line.  In this way, multi-paragraph footnotes work like" soft "multi-paragraph list items."
paragraph 15-17 "This paragraph won't be part of the note, because it\nisn't indented."
= "This paragraph won't be part of the note, because it" soft "isn't indented."
.

Footnotes of the plugin: 
.
[^1][^2][^3]

[^1]: foo
[^2]: bar
[^3]: baz
.
paragraph 0-1 "[^1][^2][^3]"
= footnote "1" footnote "2" footnote "3"
footnote "1" 2-3
 paragraph 2-3 "foo"
 = "foo"
footnote "2" 3-4
 paragraph 3-4 "bar"
 = "bar"
footnote "3" 4-5
 paragraph 4-5 "baz"
 = "baz"
.

Footnotes of the plugin: They could be inside blockquotes, and are lazy
.
[^foo]

> [^foo]: bar
baz
.
paragraph 0-1 "[^foo]"
= footnote "foo"
quote 2-4
 footnote "foo" 2-4
  paragraph 2-4 "bar\nbaz"
  = "bar" soft "baz"
.

Footnotes of the plugin: 
.
[^ foo]: bar baz

[^foo
]: bar baz
.
paragraph 0-1 "[^ foo]: bar baz"
= "[^ foo]: bar baz"
paragraph 2-4 "[^foo\n]: bar baz"
= "[^foo" soft "]: bar baz"
.

Footnotes of the plugin: 
.
Here is an inline note.^[Inlines notes are easier to write, since
you don't have to pick an identifier and move down to type the
note.]
.
paragraph 0-3 "Here is an inline note.^[Inlines notes are easier to write, since\nyou don't have to pick an identifier and move down to type the\nnote.]"
= "Here is an inline note.^[Inlines notes are easier to write, since" soft "you don't have to pick an identifier and move down to type the" soft "note.]"
.

Footnotes of the plugin: 
.
foo^[ *bar* ]
.
paragraph 0-1 "foo^[ *bar* ]"
= "foo^[ " em( "bar" ) " ]"
.

Footnotes of the plugin: An inline note inside an inline note gets its own id
.
^[outer ^[inner]]
.
paragraph 0-1 "^[outer ^[inner]]"
= "^[outer ^[inner]]"
.

Footnotes of the plugin: Duplicate footnotes
.
[^xxxxx] [^xxxxx]

[^xxxxx]: foo
.
paragraph 0-1 "[^xxxxx] [^xxxxx]"
= footnote "xxxxx" " " footnote "xxxxx"
footnote "xxxxx" 2-3
 paragraph 2-3 "foo"
 = "foo"
.

Footnotes of the plugin: 
.
[^xxxxx] [^yyyyy]

[^xxxxx]: foo
    ---

[^yyyyy]: foo
   ---
.
paragraph 0-1 "[^xxxxx] [^yyyyy]"
= footnote "xxxxx" " " footnote "yyyyy"
footnote "xxxxx" 2-5
 heading2 2-4 "foo"
 = "foo"
footnote "yyyyy" 5-6
 paragraph 5-6 "foo"
 = "foo"
hr 6-7
.

Footnotes of the plugin: 
.
[^xxxxx] [^yyyyy]

[^xxxxx]:       foo

[^yyyyy]:        foo
.
paragraph 0-1 "[^xxxxx] [^yyyyy]"
= footnote "xxxxx" " " footnote "yyyyy"
footnote "xxxxx" 2-4
 paragraph 2-3 "foo"
 = "foo"
footnote "yyyyy" 4-5
 code 4-5 "foo"
.

Footnotes of the plugin: Indents for the first line (tabs)
.
[^xxxxx]

[^xxxxx]:		foo
.
paragraph 0-1 "[^xxxxx]"
= footnote "xxxxx"
footnote "xxxxx" 2-3
 paragraph 2-3 "foo"
 = "foo"
.

Footnotes of the plugin: Security 1
.
[^__proto__]

[^__proto__]: blah
.
paragraph 0-1 "[^__proto__]"
= footnote "__proto__"
footnote "__proto__" 2-3
 paragraph 2-3 "blah"
 = "blah"
.

Footnotes of the plugin: Security 2
.
[^hasOwnProperty]

[^hasOwnProperty]: blah
.
paragraph 0-1 "[^hasOwnProperty]"
= footnote "hasOwnProperty"
footnote "hasOwnProperty" 2-3
 paragraph 2-3 "blah"
 = "blah"
.

Footnotes of the plugin: Should allow links in inline footnotes
.
Example^[this is another example https://github.com]
.
paragraph 0-1 "Example^[this is another example https://github.com]"
= "Example^[this is another example https://github.com]"
.

Footnotes of the plugin: Nested blocks
.
[^a]

[^a]: abc

    def
hij

    - list

    > block

terminates here
.
paragraph 0-1 "[^a]"
= footnote "a"
footnote "a" 2-11
 paragraph 2-3 "abc"
 = "abc"
 paragraph 4-6 "def\nhij"
 = "def" soft "hij"
 list - 7-9
  item - 7-9
   text 7-8 "list"
   = "list"
 quote 9-10
  paragraph 9-10 "block"
  = "block"
paragraph 11-12 "terminates here"
= "terminates here"
.

Footnotes of the plugin: Empty lines after blockquote+footnote (markdown-it-py#133)
.
> b [^1]

Some text

> c

[^1]: d
.
quote 0-1
 paragraph 0-1 "b [^1]"
 = "b " footnote "1"
paragraph 2-3 "Some text"
= "Some text"
quote 4-5
 paragraph 4-5 "c"
 = "c"
footnote "1" 6-7
 paragraph 6-7 "d"
 = "d"
.

Footnotes of the plugin: Newline after footnote identifier
.
[^a]

[^a]:
b
.
paragraph 0-1 "[^a]"
= footnote "a"
footnote "a" 2-3
paragraph 3-4 "b"
= "b"
.

Footnotes of the plugin: Indented by 4 spaces
.
    [^1]

    [^1]: footnote
.
code 0-3 "[^1]\n\n[^1]: footnote"
.

Footnotes of the plugin: Indented by 4 spaces, DISABLE-CODEBLOCKS
.
    [^1]

    [^1]: footnote
.
code 0-3 "[^1]\n\n[^1]: footnote"
.

Footnotes of the plugin: refs with no definition standard
.
[^1]  [^1]
.
paragraph 0-1 "[^1]  [^1]"
= footnote "1" "  " footnote "1"
.

Footnotes of the plugin: refs with no definition, ALWAYS_MATCH-REFS
.
[^1]  [^1]
.
paragraph 0-1 "[^1]  [^1]"
= footnote "1" "  " footnote "1"
.

Front matter of the plugin: should parse empty front matter
.
---
---
# Head
.
front_matter 0-2 ""
heading1 2-3 "Head"
= "Head"
.

Front matter of the plugin: should parse basic front matter
.
---
x: 1
---
# Head
.
front_matter 0-3 "x: 1"
heading1 3-4 "Head"
= "Head"
.

Front matter of the plugin: should parse until triple dots
.
---
x: 1
...
# Head
.
front_matter 0-3 "x: 1"
heading1 3-4 "Head"
= "Head"
.

Front matter of the plugin: should parse triple dots at end of document
.
---
x: 1
...
.
front_matter 0-3 "x: 1"
.

Front matter of the plugin: should ignore spaces after triple dots
.
---
x: 1
...   
# Head
.
front_matter 0-3 "x: 1"
heading1 3-4 "Head"
= "Head"
.

Front matter of the plugin: should not close on indented triple dots
.
---
text: |
  ...
---
# Head
.
front_matter 0-4 "text: |\n  ..."
heading1 4-5 "Head"
= "Head"
.

Front matter of the plugin: should not close on four dots
.
---
x: 1
....
---
# Head
.
front_matter 0-4 "x: 1\n...."
heading1 4-5 "Head"
= "Head"
.

Front matter of the plugin: should not close on triple dots followed by text
.
---
x: 1
...x
---
# Head
.
front_matter 0-4 "x: 1\n...x"
heading1 4-5 "Head"
= "Head"
.

Front matter of the plugin: should parse front matter with indentation
.
---
title: Associative arrays
people:
    name: John Smith
    age: 33
morePeople: { name: Grace Jones, age: 21 }
---
# Head
.
front_matter 0-7 "title: Associative arrays\npeople:\n    name: John Smith\n    age: 33\nmorePeople: { name: Grace Jones, age: 21 }"
heading1 7-8 "Head"
= "Head"
.

Front matter of the plugin: should ignore spaces after front matter delimiters
.
---   
title: Associative arrays
people:
    name: John Smith
    age: 33
morePeople: { name: Grace Jones, age: 21 }
---   
# Head
.
front_matter 0-7 "title: Associative arrays\npeople:\n    name: John Smith\n    age: 33\nmorePeople: { name: Grace Jones, age: 21 }"
heading1 7-8 "Head"
= "Head"
.

Front matter of the plugin: should ignore front matter with less than 3 opening dashes
.
--
x: 1
--
# Head
.
heading2 0-3 "--\nx: 1"
= "--" soft "x: 1"
heading1 3-4 "Head"
= "Head"
.

Front matter of the plugin: should require front matter have matching number of opening and closing dashes
.
----
x: 1
---
# Head
.
hr 0-1
heading2 1-3 "x: 1"
= "x: 1"
heading1 3-4 "Head"
= "Head"
.
