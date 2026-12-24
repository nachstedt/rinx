//! The language a site's documents are written in, as `rinx.toml`'s
//! `language` names it: what every page's `<html lang>` says, and through it
//! which language's word forms the full-text search knows
//! (`docs/decisions/053-search.md` §7).

use serde::{Deserialize, Deserializer};

/// A language as the tag HTML writes for it, such as `zh-CN` (BCP 47).
///
/// Only the form of a tag is checked, not whether the language exists: that
/// list grows, and a browser ignores a tag it does not know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteLanguage(String);

impl SiteLanguage {
    /// Reads a tag, or a locale as Sphinx's `language` spells it: `zh_CN` is
    /// `zh-CN`. The two with a modifier it ships, `sr@latin` and `ca@valencia`,
    /// are `sr-Latn` and `ca-valencia`: a script follows the language, a
    /// variant the region.
    ///
    /// # Errors
    ///
    /// Returns a message naming the accepted forms when `raw` is neither, as
    /// the name of a language (`german`) or a locale's encoding
    /// (`de_DE.UTF-8`) is not.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let (locale, script, variant) = match raw.split_once('@') {
            Some((locale, "latin")) => (locale, "-Latn", ""),
            Some((locale, "valencia")) => (locale, "", "-valencia"),
            _ => (raw, "", ""),
        };
        let locale = locale.replace('_', "-");
        let (language, rest) = locale.split_at(locale.find('-').unwrap_or(locale.len()));
        let tag = format!("{language}{script}{rest}{variant}");
        if is_language_tag(&tag) {
            Ok(Self(tag))
        } else {
            Err(format!(
                "'{raw}' is no language code such as 'en', 'de' or 'pt-BR'"
            ))
        }
    }

    /// The BCP 47 tag.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whether `tag` has the form of a language tag: a language of two or three
/// letters, then parts of up to eight letters and digits. A part of a single
/// character introduces the next one, so none ends the tag.
///
/// BCP 47 also allows a longer language, but has never registered one.
fn is_language_tag(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let is_language = parts.next().is_some_and(|language| {
        (2..=3).contains(&language.len()) && language.bytes().all(|b| b.is_ascii_alphabetic())
    });
    is_language
        && parts.all(|part| {
            (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
        })
        && tag.rsplit('-').next().is_some_and(|last| last.len() > 1)
}

impl Default for SiteLanguage {
    /// English, Sphinx's default too.
    fn default() -> Self {
        Self("en".to_string())
    }
}

impl<'de> Deserialize<'de> for SiteLanguage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(|error| D::Error::custom(format!("invalid language: {error}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(raw: &str) -> String {
        SiteLanguage::parse(raw)
            .expect("a language")
            .as_str()
            .to_string()
    }

    #[test]
    fn test_parse_keeps_a_language_tag() {
        // Given / When / Then
        for raw in ["en", "de", "cak", "pt-BR", "zh-Hant-TW", "es-419"] {
            assert_eq!(tag(raw), raw);
        }
    }

    #[test]
    fn test_parse_writes_sphinxs_spelling_as_a_tag() {
        // Given / When / Then
        assert_eq!(tag("zh_CN"), "zh-CN");
        assert_eq!(tag("nb_NO"), "nb-NO");
        assert_eq!(tag("sr@latin"), "sr-Latn");
        assert_eq!(tag("sr_RS@latin"), "sr-Latn-RS");
        assert_eq!(tag("ca@valencia"), "ca-valencia");
        assert_eq!(tag("ca_ES@valencia"), "ca-ES-valencia");
    }

    #[test]
    fn test_parse_refuses_what_is_no_language_tag() {
        // Given / When / Then
        for raw in [
            "",
            " de",
            "d",
            "german",
            "de_",
            "de--AT",
            "de-x",
            "de_DE.UTF-8",
            "de@euro",
            "@latin",
            "de\"><script>",
            "dé",
        ] {
            let error = SiteLanguage::parse(raw).expect_err(raw);
            assert!(error.contains(&format!("'{raw}'")), "{error}");
        }
    }

    #[test]
    fn test_is_language_tag_checks_each_part() {
        // Given / When / Then
        assert!(is_language_tag("de-DE-u-co-phonebk"));
        assert!(!is_language_tag("de-toolongpart"));
        assert!(!is_language_tag("12"));
    }

    #[test]
    fn test_default_is_english() {
        // Given / When / Then
        assert_eq!(SiteLanguage::parse("en"), Ok(SiteLanguage::default()));
    }

    #[test]
    fn test_deserialize_names_the_setting_it_refuses() {
        // Given / When
        let error = serde_json::from_str::<SiteLanguage>("\"german\"")
            .unwrap_err()
            .to_string();

        // Then
        assert!(error.contains("invalid language: 'german'"), "{error}");
    }
}
