//! MiniJinja templating for prompt modulation

use anyhow::{Context, Result};
use minijinja::{Environment, Value};

/// Template engine for prompt modulation
pub struct TemplateEngine {
    env: Environment<'static>,
}

impl TemplateEngine {
    pub fn new() -> Self {
        let mut env = Environment::new();

        // Add custom filters for prompt manipulation
        env.add_filter("trim_lines", trim_lines);
        env.add_filter("indent", indent_text);
        env.add_filter("wrap", wrap_text);
        env.add_filter("truncate", truncate_text);

        Self { env }
    }

    /// Render a template with the given input
    pub fn render(&self, template: &str, input: &str) -> Result<String> {
        let ctx = minijinja::context! {
            input => input,
        };

        self.env
            .render_str(template, ctx)
            .context("Failed to render template")
    }

    /// Render a template with custom context
    pub fn render_with_context(
        &self,
        template: &str,
        context: impl IntoIterator<Item = (String, Value)>,
    ) -> Result<String> {
        let ctx: std::collections::BTreeMap<String, Value> = context.into_iter().collect();

        self.env
            .render_str(template, ctx)
            .context("Failed to render template")
    }

    /// Validate a template without rendering
    pub fn validate(&self, template: &str) -> Result<()> {
        self.env
            .compile_expression(template)
            .map(|_| ())
            .or_else(|_| {
                // Try as full template
                self.env
                    .template_from_str(template)
                    .map(|_| ())
                    .context("Invalid template syntax")
            })
    }
}

impl Default for TemplateEngine {
    fn default() -> Self {
        Self::new()
    }
}

// Custom filters

fn trim_lines(value: &str) -> String {
    value
        .lines()
        .map(|line| line.trim())
        .collect::<Vec<_>>()
        .join("\n")
}

fn indent_text(value: &str, spaces: usize) -> String {
    let indent = " ".repeat(spaces);
    value
        .lines()
        .map(|line| format!("{}{}", indent, line))
        .collect::<Vec<_>>()
        .join("\n")
}

fn wrap_text(value: &str, width: usize) -> String {
    let mut result = String::new();
    let mut current_line_len = 0;

    for word in value.split_whitespace() {
        if current_line_len + word.len() + 1 > width && current_line_len > 0 {
            result.push('\n');
            current_line_len = 0;
        } else if current_line_len > 0 {
            result.push(' ');
            current_line_len += 1;
        }

        result.push_str(word);
        current_line_len += word.len();
    }

    result
}

fn truncate_text(value: &str, max_len: usize) -> String {
    if value.len() <= max_len {
        value.to_string()
    } else if max_len <= 3 {
        value[..max_len].to_string()
    } else {
        format!("{}...", &value[..max_len - 3])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ===== Basic Rendering Tests =====

    #[test]
    fn test_basic_render() {
        let engine = TemplateEngine::new();
        let result = engine.render("Hello, {{ input }}!", "World").unwrap();
        assert_eq!(result, "Hello, World!");
    }

    #[test]
    fn test_render_empty_input() {
        let engine = TemplateEngine::new();
        let result = engine.render("Hello{{ input }}", "").unwrap();
        assert_eq!(result, "Hello");
    }

    #[test]
    fn test_render_with_special_chars() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input }}", "<script>alert('xss')</script>").unwrap();
        assert_eq!(result, "<script>alert('xss')</script>");
    }

    #[test]
    fn test_render_multiline_input() {
        let engine = TemplateEngine::new();
        let template = "Start\n{{ input }}\nEnd";
        let input = "Line1\nLine2\nLine3";
        let result = engine.render(template, input).unwrap();
        assert_eq!(result, "Start\nLine1\nLine2\nLine3\nEnd");
    }

    // ===== Custom Context Tests =====

    #[test]
    fn test_render_with_custom_context() {
        let engine = TemplateEngine::new();
        let context = vec![
            ("name".to_string(), Value::from("Alice")),
            ("age".to_string(), Value::from(30)),
        ];
        let result = engine.render_with_context("{{ name }} is {{ age }} years old", context).unwrap();
        assert_eq!(result, "Alice is 30 years old");
    }

    #[test]
    fn test_render_with_empty_context() {
        let engine = TemplateEngine::new();
        let context: Vec<(String, Value)> = vec![];
        let result = engine.render_with_context("static text", context).unwrap();
        assert_eq!(result, "static text");
    }

    // ===== Filter Tests =====

    #[test]
    fn test_trim_lines_filter() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input | trim_lines }}", "  hello  \n  world  ").unwrap();
        assert_eq!(result, "hello\nworld");
    }

    #[test]
    fn test_trim_lines_empty() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input | trim_lines }}", "").unwrap();
        assert_eq!(result, "");
    }

    #[test]
    fn test_indent_filter() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input | indent(4) }}", "line1\nline2").unwrap();
        assert_eq!(result, "    line1\n    line2");
    }

    #[test]
    fn test_indent_zero() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input | indent(0) }}", "line1").unwrap();
        assert_eq!(result, "line1");
    }

    #[test]
    fn test_wrap_filter() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input | wrap(10) }}", "This is a long sentence that needs wrapping").unwrap();
        assert!(result.contains('\n'));
        // Each line should be at most 10 characters (approximately)
        for line in result.lines() {
            assert!(line.len() <= 10 || !line.contains(' '));
        }
    }

    #[test]
    fn test_wrap_short_text() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input | wrap(100) }}", "Short text").unwrap();
        assert_eq!(result, "Short text");
    }

    #[test]
    fn test_truncate_filter() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input | truncate(10) }}", "Hello, World!").unwrap();
        assert_eq!(result, "Hello, ...");
    }

    #[test]
    fn test_truncate_short() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input | truncate(100) }}", "Short").unwrap();
        assert_eq!(result, "Short");
    }

    #[test]
    fn test_truncate_exact() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input | truncate(5) }}", "Hello").unwrap();
        assert_eq!(result, "Hello");
    }

    #[test]
    fn test_truncate_small_limit() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input | truncate(2) }}", "Hello").unwrap();
        assert_eq!(result, "He");
    }

    // ===== Validation Tests =====

    #[test]
    fn test_validate_valid_template() {
        let engine = TemplateEngine::new();
        assert!(engine.validate("{{ input }}").is_ok());
        assert!(engine.validate("Hello, {{ input }}!").is_ok());
    }

    #[test]
    fn test_validate_invalid_template() {
        let engine = TemplateEngine::new();
        assert!(engine.validate("{% if %}").is_err());
    }

    #[test]
    fn test_validate_expression() {
        let engine = TemplateEngine::new();
        assert!(engine.validate("input | upper").is_ok());
    }

    // ===== Filter Function Tests =====

    #[test]
    fn test_trim_lines_function() {
        assert_eq!(trim_lines("  a  \n  b  "), "a\nb");
        assert_eq!(trim_lines("\n\n"), "\n");
        assert_eq!(trim_lines(""), "");
    }

    #[test]
    fn test_indent_function() {
        assert_eq!(indent_text("a\nb", 2), "  a\n  b");
        assert_eq!(indent_text("", 4), "");
        assert_eq!(indent_text("line", 0), "line");
    }

    #[test]
    fn test_wrap_function() {
        assert_eq!(wrap_text("hello world", 20), "hello world");
        let wrapped = wrap_text("hello world test", 10);
        assert!(wrapped.contains('\n'));
    }

    #[test]
    fn test_truncate_function() {
        assert_eq!(truncate_text("hello", 10), "hello");
        assert_eq!(truncate_text("hello world", 8), "hello...");
        assert_eq!(truncate_text("hi", 3), "hi");
        assert_eq!(truncate_text("hello", 3), "hel");
    }

    // ===== Chained Filters Tests =====

    #[test]
    fn test_chained_filters() {
        let engine = TemplateEngine::new();
        let result = engine.render("{{ input | trim_lines | indent(2) }}", "  a  \n  b  ").unwrap();
        assert_eq!(result, "  a\n  b");
    }

    // ===== Error Handling Tests =====

    #[test]
    fn test_render_invalid_template() {
        let engine = TemplateEngine::new();
        let result = engine.render("{% undefined_tag %}", "input");
        assert!(result.is_err());
    }

    #[test]
    fn test_default_trait() {
        let engine: TemplateEngine = Default::default();
        let result = engine.render("{{ input }}", "test").unwrap();
        assert_eq!(result, "test");
    }
}
