[attrs_image] --myst-enable-extensions=attrs_image
.
a
.
<document source="<string>">
    <paragraph>
        a
    <section classes="system-messages">
        <title>
            Docutils System Messages
        <system_message level="2" source="<string>" type="WARNING">
            <paragraph>
                The `attrs_image` extension is deprecated, please use `attrs_inline` instead. [myst.deprecated]

<string>:: (WARNING/2) The `attrs_image` extension is deprecated, please use `attrs_inline` instead. [myst.deprecated]
.

[attrs_inline_span] --myst-enable-extensions=attrs_inline
.
[content]{#id .a .b}
.
<document source="<string>">
    <paragraph>
        <inline classes="a b" ids="id" names="id">
            content
.

[attrs_inline_code] --myst-enable-extensions=attrs_inline
.
`content`{#id .a .b language=python}
.
<document source="<string>">
    <paragraph>
        <literal classes="a b code" ids="id" language="python" names="id">
            content
.

[attrs_inline_links] --myst-enable-extensions=attrs_inline
.
<https://example.com>{.a .b}

[hi](abc){.external}

(other)=
[text1](https://example.com){#id1 .a .b}

[text2](other){#id2 .c .d}

[ref]{#id3 .e .f}

[ref]: https://example.com

[text3](https://example.com){target="g"}

[text4](https://example.com){rel="h"}
.
<document source="<string>">
    <paragraph>
        <reference classes="a b" refuri="https://example.com">
            https://example.com
    <paragraph>
        <reference classes="external" refuri="abc">
            hi
    <target refid="other">
    <paragraph ids="other" names="other">
        <reference classes="a b" ids="id1" names="id1" refuri="https://example.com">
            text1
    <paragraph>
        <reference classes="c d" ids="id2" names="id2" refid="other">
            text2
    <paragraph>
        <reference classes="e f" ids="id3" names="id3" refuri="https://example.com">
            ref
    <paragraph>
        <reference refuri="https://example.com" target="g">
            text3
    <paragraph>
        <reference refuri="https://example.com" rel="h">
            text4
.

[attrs_inline_image] --myst-enable-extensions=attrs_inline
.
![a](b){#id .a width="100%" align=center height=20px}{.b}
.
<document source="<string>">
    <paragraph>
        <image align="center" alt="a" classes="a b" height="20px" ids="id" names="id" uri="b" width="100%">
.

[attrs_inline_image_warnings] --myst-enable-extensions=attrs_inline
.
![a](b){width=1x height=2x align=other }
.
<document source="<string>">
    <paragraph>
        <image alt="a" uri="b">
            <system_message level="2" line="1" source="<string>" type="WARNING">
                <paragraph>
                    Invalid 'width' attribute value: '1x' [myst.attribute]
            <system_message level="2" line="1" source="<string>" type="WARNING">
                <paragraph>
                    Invalid 'height' attribute value: '2x' [myst.attribute]
            <system_message level="2" line="1" source="<string>" type="WARNING">
                <paragraph>
                    Invalid 'align' attribute value: 'other' [myst.attribute]

<string>:1: (WARNING/2) Invalid 'width' attribute value: '1x' [myst.attribute]
<string>:1: (WARNING/2) Invalid 'height' attribute value: '2x' [myst.attribute]
<string>:1: (WARNING/2) Invalid 'align' attribute value: 'other' [myst.attribute]
.

[attrs_inline_image_warnings_aliases] --myst-enable-extensions=attrs_inline
.
![a](b){w=1x h=2x a=other }
.
<document source="<string>">
    <paragraph>
        <image alt="a" uri="b">
            <system_message level="2" line="1" source="<string>" type="WARNING">
                <paragraph>
                    Invalid 'width' attribute value: '1x' [myst.attribute]
            <system_message level="2" line="1" source="<string>" type="WARNING">
                <paragraph>
                    Invalid 'height' attribute value: '2x' [myst.attribute]
            <system_message level="2" line="1" source="<string>" type="WARNING">
                <paragraph>
                    Invalid 'align' attribute value: 'other' [myst.attribute]

<string>:1: (WARNING/2) Invalid 'width' attribute value: '1x' [myst.attribute]
<string>:1: (WARNING/2) Invalid 'height' attribute value: '2x' [myst.attribute]
<string>:1: (WARNING/2) Invalid 'align' attribute value: 'other' [myst.attribute]
.

[attrs_inline_image_warnings_alias_and_long] --myst-enable-extensions=attrs_inline
.
![a](b){w=1x width=2x}
.
<document source="<string>">
    <paragraph>
        <image alt="a" uri="b">
            <system_message level="2" line="1" source="<string>" type="WARNING">
                <paragraph>
                    Invalid 'width' attribute value: '1x' [myst.attribute]
            <system_message level="2" line="1" source="<string>" type="WARNING">
                <paragraph>
                    Invalid 'width' attribute value: '2x' [myst.attribute]

<string>:1: (WARNING/2) Invalid 'width' attribute value: '1x' [myst.attribute]
<string>:1: (WARNING/2) Invalid 'width' attribute value: '2x' [myst.attribute]
.

[attrs_block] --myst-enable-extensions=attrs_block
.
{#myid1 .class1 .class2}
{#myid2 .class3}
My paragraph

{attribution="Chris Sewell"}
> Hallo
.
<document source="<string>">
    <paragraph classes="class1 class2 class3" ids="myid2" names="myid2">
        My paragraph
    <block_quote>
        <paragraph>
            Hallo
        <attribution>
            Chris Sewell
.

[table_caption_attrs_block] --myst-enable-extensions=colon_fence,attrs_block
.
:::{table} Cap
{#mytbl}
{.striped}
| a | b |
|---|---|
| 1 | 2 |
:::
.
<document source="<string>">
    <table classes="colwidths-auto striped" ids="mytbl" names="mytbl">
        <title>
            Cap
        <tgroup cols="2">
            <colspec colwidth="50">
            <colspec colwidth="50">
            <thead>
                <row>
                    <entry>
                        <paragraph>
                            a
                    <entry>
                        <paragraph>
                            b
            <tbody>
                <row>
                    <entry>
                        <paragraph>
                            1
                    <entry>
                        <paragraph>
                            2
.

[table_caption_attrs_block_no_argument] --myst-enable-extensions=attrs_block
.
```{table}
:align: center
{.striped}

| a | b |
|---|---|
| 1 | 2 |
```
.
<document source="<string>">
    <table align="center" classes="colwidths-auto striped">
        <tgroup cols="2">
            <colspec colwidth="50">
            <colspec colwidth="50">
            <thead>
                <row>
                    <entry>
                        <paragraph>
                            a
                    <entry>
                        <paragraph>
                            b
            <tbody>
                <row>
                    <entry>
                        <paragraph>
                            1
                    <entry>
                        <paragraph>
                            2
.

[url_schemes] --myst-url-schemes="{'ab': null, 'cd': '{{path}}', 'ef': {'url': 'https://{{path}}#{{fragment}}', 'title': 'My {{query}}', 'classes': ['xyz']}}"
.
<ab:xyz> <cd:xyz> <ef:xyz?text#other>
.
<document source="<string>">
    <paragraph>
        <reference refuri="ab:xyz">
            ab:xyz

        <reference refuri="xyz">
            cd:xyz

        <reference classes="xyz" refuri="https://xyz#other">
            My text
.

[url_schemes_list] --myst-url-schemes=ab
.
[](ab:c) [](http:c)
.
<document source="<string>">
    <paragraph>
        <reference refuri="ab:c">

        <problematic ids="problematic-1" refid="system-message-1">
    <section classes="system-messages">
        <title>
            Docutils System Messages
        <system_message backrefs="problematic-1" ids="system-message-1" level="3" line="1" source="<string>" type="ERROR">
            <paragraph>
                Unknown target name: "http:c".

<string>:1: (ERROR/3) Unknown target name: "http:c".
.

[links-external-new-tab] --myst-links-external-new-tab="true"
.
[text](https://example.com)
.
<document source="<string>">
    <paragraph>
        <reference refuri="https://example.com" rel="noreferrer noopener" target="_blank">
            text
.

[links-external-new-tab-authored] --myst-links-external-new-tab="true" --myst-enable-extensions=attrs_inline
.
[a](https://example.com){target=_self rel=nofollow}

[a](https://example.com){target=_self}

[a](https://example.com){rel=nofollow}

<https://example.com>{rel=nofollow}
.
<document source="<string>">
    <paragraph>
        <reference refuri="https://example.com" rel="nofollow" target="_self">
            a
    <paragraph>
        <reference refuri="https://example.com" rel="noreferrer noopener" target="_self">
            a
    <paragraph>
        <reference refuri="https://example.com" rel="nofollow" target="_blank">
            a
    <paragraph>
        <reference refuri="https://example.com" rel="nofollow" target="_blank">
            https://example.com
.

[fence_as_directive] --myst-fence-as-directive=unknown,admonition --myst-enable-extensions=attrs_block
.
```unknown
```

{#myname .class1}
{a=b}
```admonition title
content
```
.
<document source="<string>">
    <system_message level="2" line="1" source="<string>" type="WARNING">
        <paragraph>
            Unknown directive type: 'unknown' [myst.directive_unknown]
    <system_message level="2" line="6" source="<string>" type="WARNING">
        <paragraph>
            'admonition': Unknown option key: 'a' (allowed: ['class', 'name']) [myst.directive_option]
    <admonition classes="class1" ids="myname" names="myname">
        <title>
            title
        <paragraph>
            content

<string>:1: (WARNING/2) Unknown directive type: 'unknown' [myst.directive_unknown]
<string>:6: (WARNING/2) 'admonition': Unknown option key: 'a' (allowed: ['class', 'name']) [myst.directive_option]
.
