//! The `search_page` subcommand: renders `search.html`, which `search.js`
//! fills with results (`docs/decisions/053-search.md`).

use anyhow::{Context, Result};
use rinx_renderer::{self as renderer, config};
use std::fs;

use super::artifact_json::read_artifact;
use super::cli_args::flag_value;

pub(super) fn process_search_page(
    index_json: &str,
    config: &config::SiteConfig,
    template_str: &str,
) -> Result<String> {
    let index: rinx_index::ProjectIndex = read_artifact(index_json, "Project Index")?;
    renderer::render_search_page(&index, config, template_str)
}

pub(crate) fn cmd_search_page(args: &[String]) -> Result<()> {
    let index_path = flag_value(args, "--index")?;
    let output = flag_value(args, "--output")?;
    let config_path = flag_value(args, "--config")?;
    let template_path = flag_value(args, "--template")?;

    let index_json =
        fs::read_to_string(&index_path).with_context(|| format!("Error reading '{index_path}'"))?;
    let config_str = fs::read_to_string(&config_path)
        .with_context(|| format!("Error reading config '{config_path}'"))?;
    let site_config: config::SiteConfig = toml::from_str(&config_str)
        .with_context(|| format!("Error parsing config '{config_path}'"))?;
    let template_str = fs::read_to_string(&template_path)
        .with_context(|| format!("Error reading template '{template_path}'"))?;

    let html = process_search_page(&index_json, &site_config, &template_str)?;
    fs::write(&output, html).with_context(|| format!("Error writing '{output}'"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_search_page_renders_the_page_in_the_template() {
        // Given
        let index = r#"{"targets":{},"document_titles":{},"search":true}"#;
        let template = "{{ search.script }}:{{ body }}";

        // When
        let html = process_search_page(index, &config::SiteConfig::default(), template).unwrap();

        // Then
        assert!(html.starts_with("search.js:<h1>Search</h1>"), "{html}");
        assert!(html.contains("data-search-page"), "{html}");
    }

    #[test]
    fn test_process_search_page_returns_error_for_invalid_index_json() {
        // Given / When
        let result = process_search_page("not json", &config::SiteConfig::default(), "{{ body }}");

        // Then
        assert!(result.is_err());
    }
}
