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
