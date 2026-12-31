//! Any text as an expression of a substitution, `{{ … }}` in Markdown: it must
//! end soon and take little memory whatever it asks for, since the language
//! server evaluates what is on a page as soon as it is opened. libFuzzer's
//! limits on time and memory, which `run.sh` sets, notice one that does not.

#![no_main]

use std::cell::LazyCell;
use std::collections::BTreeMap;

use libfuzzer_sys::fuzz_target;
use rinx_template::{
    ExpressionEvaluator, Moment, PageFacts, SequenceItem, SequenceKind, TemplateValue, UnreadValues,
};

/// An evaluator with a value of every kind.
fn evaluator() -> ExpressionEvaluator {
    let list = TemplateValue::list(vec!["é b".into(), 1.5.into(), TemplateValue::none()]);
    let mapping =
        TemplateValue::mapping(vec![("k".into(), list.clone()), (true.into(), "".into())]);
    // One key without a known value, and maybe others.
    let pairs = vec![("k".into(), Some(mapping.clone())), ("v".into(), None)];
    let partial = TemplateValue::partial_mapping(pairs, true);
    // Items that are not known: one, and any number.
    let sequence = |kind, last| {
        let items = vec![SequenceItem::Known("a".into()), last];
        TemplateValue::partial_sequence(kind, items)
    };
    let day = Moment {
        year: 2020,
        month: 1,
        day: 2,
        time: None,
    };
    let values = [
        ("t", "word ".repeat(200).as_str().into()),
        ("n", TemplateValue::integer("7")),
        ("l", list.clone()),
        ("u", TemplateValue::tuple(vec!["a".into(), list])),
        ("s", TemplateValue::set(vec!["a".into(), 1.5.into()])),
        ("p", partial),
        ("q", sequence(SequenceKind::List, SequenceItem::Unknown)),
        ("o", sequence(SequenceKind::Tuple, SequenceItem::More)),
        ("x", sequence(SequenceKind::Set, SequenceItem::Unknown)),
        ("m", mapping),
        ("d", day.into()),
    ];
    let values = values.map(|(name, value)| (name.to_string(), value));
    let page = PageFacts {
        docname: "a/b".to_string(),
        metadata: BTreeMap::from([("author".to_string(), "me".to_string())]),
    };
    let unread = UnreadValues {
        names: ["r".to_string()].into(),
        may_have_more: false,
    };
    ExpressionEvaluator::new(&values.into(), unread, &page)
}

thread_local! {
    static EVALUATOR: LazyCell<ExpressionEvaluator> = LazyCell::new(evaluator);
}

fuzz_target!(|expression: &str| {
    EVALUATOR.with(|evaluator| {
        let first = evaluator.evaluate(expression);
        // What a page becomes may not differ from build to build.
        assert_eq!(first, evaluator.evaluate(expression));
    });
});
