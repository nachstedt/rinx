//! `url_schemes`: which links lead to an address, and to which one.

use std::collections::BTreeMap;

use rinx_template::TemplateValue;

use super::setting::{Setting, SettingValue};

/// The schemes of the addresses that `[text](address)` leads to whatever the
/// project has, and what becomes of an address with each. As in MyST-Parser,
/// their case counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlSchemes(BTreeMap<String, AddressConversion>);

/// What is made of an address with one of the [`UrlSchemes`]. By default it is
/// linked to as written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddressConversion {
    /// `url`: the template of the address to link to.
    pub(crate) url: Option<String>,
    /// `title`: the template of what a link shows that has no text of its own.
    pub(crate) title: Option<String>,
    /// `classes`: those the link gets besides its own.
    pub(crate) classes: Vec<String>,
    /// How many bytes these are, counted once as every link has them.
    pub(crate) length_of_classes: usize,
}

impl UrlSchemes {
    /// Those of `schemes`, whose addresses stay as they are written.
    pub(super) fn as_written<'a>(schemes: impl IntoIterator<Item = &'a str>) -> Self {
        let schemes = schemes.into_iter();
        Self(
            schemes
                .map(|scheme| (scheme.to_string(), AddressConversion::default()))
                .collect(),
        )
    }

    /// Every scheme, in order, and what becomes of its addresses.
    pub(super) fn iter(&self) -> impl Iterator<Item = (&str, &AddressConversion)> {
        self.0.iter().map(|(name, made)| (name.as_str(), made))
    }

    /// The name of every scheme, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.iter().map(|(name, _)| name)
    }

    /// What becomes of the address `destination`, or `None` when it has none of
    /// the schemes.
    pub(crate) fn conversion(&self, destination: &str) -> Option<&AddressConversion> {
        let (scheme, _) = destination.split_once(':')?;
        self.0.get(scheme)
    }
}

impl Default for UrlSchemes {
    /// Those of MyST-Parser.
    fn default() -> Self {
        Self::as_written(["http", "https", "mailto", "ftp"])
    }
}

/// The schemes in `setting`, or `None` when it is neither a list nor a mapping.
/// What is wrong goes to `report`, and its scheme is left out.
pub(super) fn read_url_schemes<P: Copy>(
    setting: &Setting<P>,
    report: &mut impl FnMut(P, String),
) -> Option<UrlSchemes> {
    let items: Vec<(&Setting<P>, Result<AddressConversion, String>)> = match &setting.value {
        SettingValue::List(items) => {
            let as_written = |item| (item, Ok(AddressConversion::default()));
            items.iter().map(as_written).collect()
        }
        SettingValue::Mapping(pairs) => pairs
            .iter()
            .map(|(key, value)| (key, read_conversion(value.as_ref())))
            .collect(),
        _ => {
            let takes = "takes a list of schemes or a mapping of them to templates";
            report(setting.place, takes.to_string());
            return None;
        }
    };
    let mut schemes = BTreeMap::new();
    for (name, conversion) in items {
        let Some(scheme) = name.text() else {
            report(name.place, "takes schemes, which are texts".to_string());
            continue;
        };
        match check_scheme(scheme).and(conversion) {
            Ok(conversion) => {
                schemes.insert(scheme.to_string(), conversion);
            }
            Err(reason) => report(name.place, format!("names `{scheme}`, which {reason}")),
        }
    }
    Some(UrlSchemes(schemes))
}

/// The schemes no link may have, whatever a project says.
///
/// A [`LinkAddress`](rinx_ast::LinkAddress) is what keeps such an address from
/// a page. This says so where one is asked for.
const REFUSED: [&str; 4] = ["javascript", "vbscript", "data", "file"];

/// Whether an address may have `scheme`, or why not.
fn check_scheme(scheme: &str) -> Result<(), String> {
    let of_scheme = |byte: u8| byte.is_ascii_alphanumeric() || b"+.-".contains(&byte);
    if !scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        || !scheme.bytes().all(of_scheme)
    {
        return Err("is no scheme, such as `https`".to_string());
    }
    if REFUSED
        .iter()
        .any(|refused| scheme.eq_ignore_ascii_case(refused))
    {
        return Err(
            "no link may lead to: a script, a local file or a page made of data".to_string(),
        );
    }
    Ok(())
}

/// What `value`, that of a scheme, says to make of its addresses, or what is
/// wrong with it. It is `None` for a value that holds itself.
fn read_conversion(value: Option<&TemplateValue>) -> Result<AddressConversion, String> {
    let mut conversion = AddressConversion::default();
    let takes = || "takes nothing, a template or a mapping of `url`, `title` and `classes`";
    let value = value.ok_or_else(takes)?;
    if value.is_none() {
        return Ok(conversion);
    }
    if let Some(url) = value.as_text() {
        conversion.url = Some(url.to_string());
        return Ok(conversion);
    }
    for (key, value) in value.pairs().ok_or_else(takes)? {
        let template = || {
            let text = value.as_text().map(str::to_string);
            text.ok_or_else(|| {
                format!(
                    "has a `{}` that is no text",
                    key.as_text().unwrap_or_default()
                )
            })
        };
        match key.as_text() {
            Some("url") => conversion.url = Some(template()?),
            Some("title") => conversion.title = Some(template()?),
            Some("classes") => {
                conversion.classes = read_classes(&value)?;
                conversion.length_of_classes = conversion.classes.iter().map(String::len).sum();
            }
            _ => return Err(takes().to_string()),
        }
    }
    Ok(conversion)
}

/// The classes in the list `value`.
fn read_classes(value: &TemplateValue) -> Result<Vec<String>, String> {
    let wrong = || "has `classes` that are no list of texts".to_string();
    let mut classes = Vec::new();
    for item in value.items().ok_or_else(wrong)? {
        let item = item.as_text().ok_or_else(wrong)?;
        classes.extend(item.split_whitespace().map(str::to_string));
    }
    Ok(classes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `text`, TOML, gives as the schemes, and what is wrong in it.
    fn read(text: &str) -> (Option<UrlSchemes>, Vec<String>) {
        let table: toml::Table = format!("a = {text}").parse().expect("valid TOML");
        let mut found = Vec::new();
        let schemes = read_url_schemes(&Setting::from(&table["a"]), &mut |(), message| {
            found.push(message);
        });
        (schemes, found)
    }

    #[test]
    fn test_a_list_has_schemes_whose_addresses_stay_as_written() {
        assert_eq!(
            read("['https', 'tel']"),
            (Some(UrlSchemes::as_written(["https", "tel"])), vec![])
        );
        assert_eq!(read("[]"), (Some(UrlSchemes::as_written([])), vec![]));
    }

    #[test]
    fn test_a_mapping_says_what_becomes_of_an_address() {
        // Given
        let text =
            "{a = {}, b = 'c:{{path}}', d = {url = 'e', title = 'f', classes = ['g h', 'i']}}";

        // When
        let (schemes, faults) = read(text);

        // Then
        let some = |text: &str| Some(text.to_string());
        let expected = [
            ("a", AddressConversion::default()),
            (
                "b",
                AddressConversion {
                    url: some("c:{{path}}"),
                    ..AddressConversion::default()
                },
            ),
            (
                "d",
                AddressConversion {
                    url: some("e"),
                    title: some("f"),
                    classes: ["g", "h", "i"].map(str::to_string).to_vec(),
                    length_of_classes: 3,
                },
            ),
        ];
        let expected = expected.map(|(scheme, conversion)| (scheme.to_string(), conversion));
        assert_eq!(
            (schemes, faults),
            (Some(UrlSchemes(expected.into())), vec![])
        );
    }

    #[test]
    fn test_read_conversion_takes_none_for_as_written() {
        assert_eq!(
            read_conversion(Some(&TemplateValue::none())),
            Ok(AddressConversion::default())
        );
        assert!(read_conversion(None).is_err());
    }

    #[test]
    fn test_what_is_wrong_is_left_out_and_reported() {
        // Given
        let takes = "takes nothing, a template or a mapping of `url`, `title` and `classes`";
        let cases = [
            ("['x', 1]", "takes schemes, which are texts".to_string()),
            (
                "['x', 'a:']",
                "names `a:`, which is no scheme, such as `https`".to_string(),
            ),
            ("{x = {}, y = 1}", format!("names `y`, which {takes}")),
            (
                "{x = {}, y = {href = 'a'}}",
                format!("names `y`, which {takes}"),
            ),
            (
                "{x = {}, y = {url = 1}}",
                "names `y`, which has a `url` that is no text".to_string(),
            ),
            (
                "{x = {}, y = {classes = 'a'}}",
                "names `y`, which has `classes` that are no list of texts".to_string(),
            ),
        ];

        for (text, message) in cases {
            // When / Then
            let expected = Some(UrlSchemes::as_written(["x"]));
            assert_eq!(read(text), (expected, vec![message]), "{text}");
        }
        assert_eq!(read("'x'").0, None);
        assert_eq!(read("'x'").1.len(), 1);
    }

    #[test]
    fn test_a_scheme_that_no_link_may_have_is_refused_in_any_case() {
        for scheme in [
            "javascript",
            "JavaScript",
            "vbscript",
            "data",
            "DATA",
            "file",
        ] {
            // When
            let (listed, faults) = read(&format!("['{scheme}']"));
            let (mapped, others) = read(&format!("{{{scheme} = 'https://a.org'}}"));

            // Then
            let none = Some(UrlSchemes::as_written([]));
            assert_eq!((&listed, &mapped), (&none, &none));
            assert!(faults[0].contains("no link may lead to"), "{faults:?}");
            assert_eq!(faults, others);
        }
        assert_eq!(check_scheme("java-script"), Ok(()));
    }

    #[test]
    fn test_conversion_compares_what_stands_before_the_first_colon() {
        // Given
        let schemes = UrlSchemes::default();
        let destinations = ["https://e.org", "HTTPS://e.org", "https", "a:https:", ""];

        // When / Then
        assert_eq!(
            destinations.map(|destination| schemes.conversion(destination).is_some()),
            [true, false, false, false, false]
        );
    }
}
