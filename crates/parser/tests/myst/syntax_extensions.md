[deflist] --myst-enable-extensions=deflist
.
term
: definition
.
<document source="<string>">
    <definition_list classes="simple myst">
        <definition_list_item>
            <term>
                term
            <definition>
                <paragraph>
                    definition
.

[colon_fence] --myst-enable-extensions=colon_fence
.
:::{note}
content
:::
.
<document source="<string>">
    <note>
        <paragraph>
            content
.

[strikethrough] --myst-enable-extensions=strikethrough
.
~~foo~~
.
<document source="<string>">
    <paragraph>
        <system_message level="2" line="1" source="<string>" type="WARNING">
            <paragraph>
                Strikethrough is currently only supported in HTML output [myst.strikethrough]
        <raw format="html" xml:space="preserve">
            <s>
        foo
        <raw format="html" xml:space="preserve">
            </s>
.

[strikethrough-single-tilde] --myst-enable-extensions=strikethrough --myst-strikethrough-single-tilde="true"
.
~foo~
.
<document source="<string>">
    <paragraph>
        <system_message level="2" line="1" source="<string>" type="WARNING">
            <paragraph>
                Strikethrough is currently only supported in HTML output [myst.strikethrough]
        <raw format="html" xml:space="preserve">
            <s>
        foo
        <raw format="html" xml:space="preserve">
            </s>
.

[tasklist-tight] --myst-enable-extensions=tasklist
.
- [ ] foo
- [x] bar
.
<document source="<string>">
    <bullet_list bullet="-" classes="contains-task-list">
        <list_item classes="task-list-item">
            <paragraph>
                <raw format="html" xml:space="preserve">
                    <input class="task-list-item-checkbox" disabled="disabled" type="checkbox">
                foo
        <list_item classes="task-list-item">
            <paragraph>
                <raw format="html" xml:space="preserve">
                    <input class="task-list-item-checkbox" checked="checked" disabled="disabled" type="checkbox">
                bar
.

[tasklist-loose] --myst-enable-extensions=tasklist
.
- [ ] loose foo

  extra paragraph

- [x] loose bar
.
<document source="<string>">
    <bullet_list bullet="-" classes="contains-task-list">
        <list_item classes="task-list-item">
            <paragraph>
                <raw format="html" xml:space="preserve">
                    <input class="task-list-item-checkbox" disabled="disabled" type="checkbox">
                loose foo
            <paragraph>
                extra paragraph
        <list_item classes="task-list-item">
            <paragraph>
                <raw format="html" xml:space="preserve">
                    <input class="task-list-item-checkbox" checked="checked" disabled="disabled" type="checkbox">
                loose bar
.

[alert-note] --myst-enable-extensions=alert
.
> [!NOTE]
> This is a note.
.
<document source="<string>">
    <note>
        <paragraph>
            This is a note.
.

[alert-tip] --myst-enable-extensions=alert
.
> [!TIP]
> This is a tip.
.
<document source="<string>">
    <tip>
        <paragraph>
            This is a tip.
.

[alert-important] --myst-enable-extensions=alert
.
> [!IMPORTANT]
> This is important.
.
<document source="<string>">
    <important>
        <paragraph>
            This is important.
.

[alert-warning] --myst-enable-extensions=alert
.
> [!WARNING]
> This is a warning.
.
<document source="<string>">
    <warning>
        <paragraph>
            This is a warning.
.

[alert-caution] --myst-enable-extensions=alert
.
> [!CAUTION]
> This is a caution.
.
<document source="<string>">
    <caution>
        <paragraph>
            This is a caution.
.

[alert-multiline] --myst-enable-extensions=alert
.
> [!NOTE]
> First paragraph.
>
> Second paragraph.
.
<document source="<string>">
    <note>
        <paragraph>
            First paragraph.
        <paragraph>
            Second paragraph.
.

[alert-code-fence] --myst-enable-extensions=alert
.
> [!NOTE]
> Note
>
> ```py
> "code"
> ```
>
> other
>
> ```py
> "other code"
> ```
.
<document source="<string>">
    <note>
        <paragraph>
            Note
        <literal_block classes="code py" xml:space="preserve">
            <inline classes="s2">
                "code"
        <paragraph>
            other
        <literal_block classes="code py" xml:space="preserve">
            <inline classes="s2">
                "other code"
.
