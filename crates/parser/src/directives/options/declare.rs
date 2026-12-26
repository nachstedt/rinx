//! Declaring the options a directive takes: [`directive_options!`], and the
//! trait it implements.

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::spec::{OptionSet, OptionSpec};

use super::OptionLine;

/// The options one directive takes, as an enum its parser matches on.
///
/// Implemented by [`directive_options!`], never by hand: the enum, its
/// spellings and its [`OptionSpec`]s come from one table, so a `match` on it
/// without a `_` arm makes an option that is listed but not read, or read but
/// not listed, fail to compile.
pub(in crate::directives) trait DirectiveOptions: Sized {
    /// The directive's own options.
    const OWN: &'static [OptionSpec<'static>];
    /// Its own options, then each group it shares — what its spec lists.
    const OPTIONS: OptionSet<'static>;
    /// Reads `line` as one of these options: its value parsed, reported when
    /// it does not read, or not one of them at all.
    fn read(
        line: &OptionLine,
        directive: &str,
        diagnostics: &mut Diagnostics,
        ctx: &ParseCtx<'_>,
    ) -> OptionRead<Self>;
}

/// What [`DirectiveOptions::read`] made of one option line.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::directives) enum OptionRead<O> {
    /// One of the options, its value read.
    Read(O),
    /// One of the options, whose value did not read; reported.
    Refused,
    /// None of the options.
    NotTaken,
}

/// Declares one directive's option enum from a table of rows, then the
/// options the reference implementation takes and this build does not, then
/// after a `;` any shared groups as `Variant(GroupEnum)`.
///
/// A row is one of two kinds:
///
/// - `Variant(Type) => (["spelling", "alias"], Code, "doc")` — the value is
///   read into `Type`, an [`OptionValueType`], and the variant carries it;
///   one that does not read is reported under `Code`, or under
///   `directive.invalid-option-value` when the row names none. What
///   completion offers comes from the type.
/// - `Variant => (["spelling"], Value, "doc")` — a flag, or a value the
///   directive reads itself from the line handed over with the variant (a
///   filter, which needs the schema and its column); `Value` says what
///   completion offers.
///
/// Either ends with `in Markdown` when the option exists in that format only;
/// [`classify_options`] reports it as unknown in any other.
///
/// An unsupported row, `_ => (["spelling"], Value, "doc", "advice")` with the
/// advice optional, has no variant, so no parser reads it:
/// [`classify_options`] reports it, with its advice, and completion still
/// knows the name.
///
/// A group is another enum declared by this macro with no groups of its own;
/// its options keep their own variant so a shared reader handles them once
/// for every directive using the group.
///
/// [`OptionValueType`]: crate::directives::option_value::OptionValueType
macro_rules! directive_options {
    (@advice) => {
        None
    };
    (@advice $advice:expr) => {
        Some($advice)
    };
    (@value [] [$kind:ident $(($choices:expr))?]) => {
        $crate::directives::spec::OptionValue::$kind $(($choices))?
    };
    (@value [$ty:ty] [$($code:ident)?]) => {
        <$ty as $crate::directives::option_value::OptionValueType>::VALUE
    };
    (@format) => {
        None
    };
    (@format $format:ident) => {
        Some(rinx_ast::SourceFormat::$format)
    };
    (@code) => {
        rinx_ast::DiagnosticCode::DirectiveInvalidOptionValue
    };
    (@code $code:ident) => {
        rinx_ast::DiagnosticCode::$code
    };
    (@read $variant:ident [] [$($second:tt)*] $line:ident $directive:ident $diagnostics:ident $ctx:ident) => {
        $crate::directives::options::OptionRead::Read(Self::$variant)
    };
    (@read $variant:ident [$ty:ty] [$($code:ident)?] $line:ident $directive:ident $diagnostics:ident $ctx:ident) => {
        match <$ty as $crate::directives::option_value::OptionValueType>::read($line, $ctx) {
            Ok(value) => $crate::directives::options::OptionRead::Read(Self::$variant(value)),
            Err(problem) => {
                $crate::directives::option_value::report_unread_value(
                    $line,
                    $directive,
                    directive_options!(@code $($code)?),
                    &problem,
                    $diagnostics,
                    $ctx,
                );
                $crate::directives::options::OptionRead::Refused
            }
        }
    };
    (
        $(#[doc = $doc:literal])*
        $vis:vis enum $name:ident {
            $( $(#[doc = $variant_doc:literal])*
               $variant:ident $(($ty:ty))? => ([$spelling:literal $(, $alias:literal)*], $( $second:ident $(($choices:expr))? , )? $help:literal $(, in $format:ident)?) $(,)? )*
            $( _ => ([$u_spelling:literal $(, $u_alias:literal)*], $u_value:ident $(($u_choices:expr))?, $u_help:literal $(, $u_advice:expr)?) $(,)? )*
            $( ; $( $group:ident($group_type:ty) ),+ $(,)? )?
        }
    ) => {
        $(#[doc = $doc])*
        #[derive(Debug, Clone, PartialEq)]
        $vis enum $name {
            $( $(#[doc = $variant_doc])* $variant $(($ty))?, )*
            $( $( #[doc = concat!("One of the `", stringify!($group_type), "` options.")] $group($group_type), )+ )?
        }

        impl $crate::directives::options::DirectiveOptions for $name {
            const OWN: &'static [$crate::directives::spec::OptionSpec<'static>] = &[
                $( $crate::directives::spec::OptionSpec {
                    name: $spelling,
                    aliases: &[$($alias),*],
                    value: directive_options!(@value [$($ty)?] [$($second $(($choices))?)?]),
                    doc: $help,
                    support: $crate::directives::spec::OptionSupport::Supported,
                    only_in: directive_options!(@format $($format)?),
                }, )*
                $( $crate::directives::spec::OptionSpec {
                    name: $u_spelling,
                    aliases: &[$($u_alias),*],
                    value: $crate::directives::spec::OptionValue::$u_value $(($u_choices))?,
                    doc: $u_help,
                    support: $crate::directives::spec::OptionSupport::Unsupported {
                        advice: directive_options!(@advice $($u_advice)?),
                    },
                    only_in: None,
                }, )*
            ];
            const OPTIONS: $crate::directives::spec::OptionSet<'static> =
                $crate::directives::spec::OptionSet {
                    own: Self::OWN,
                    shared: &[
                        $( $( <$group_type as $crate::directives::options::DirectiveOptions>::OWN, )+ )?
                    ],
                };

            fn read(
                line: &$crate::directives::options::OptionLine,
                directive: &str,
                diagnostics: &mut $crate::diagnostics::Diagnostics,
                ctx: &$crate::context::ParseCtx<'_>,
            ) -> $crate::directives::options::OptionRead<Self> {
                let name = line.name.as_str();
                $(
                    if matches!(name, $spelling $(| $alias)*) {
                        return directive_options!(
                            @read $variant [$($ty)?] [$($second)?] line directive diagnostics ctx
                        );
                    }
                )*
                $( $(
                    match <$group_type as $crate::directives::options::DirectiveOptions>::read(
                        line, directive, diagnostics, ctx,
                    ) {
                        $crate::directives::options::OptionRead::Read(option) => {
                            return $crate::directives::options::OptionRead::Read(Self::$group(option));
                        }
                        $crate::directives::options::OptionRead::Refused => {
                            return $crate::directives::options::OptionRead::Refused;
                        }
                        $crate::directives::options::OptionRead::NotTaken => {}
                    }
                )+ )?
                // A table of only unsupported rows reads nothing at all.
                let _ = (name, directive, diagnostics, ctx);
                $crate::directives::options::OptionRead::NotTaken
            }
        }
    };
}
pub(in crate::directives) use directive_options;
