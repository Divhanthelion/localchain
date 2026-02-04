//! JSON Schema validation for structured outputs

use anyhow::{Context, Result};
use serde_json::Value;

/// Validate JSON against a schema (basic validation)
pub fn validate_json(json: &Value, schema: &Value) -> Result<()> {
    validate_value(json, schema, "root")
}

fn validate_value(value: &Value, schema: &Value, path: &str) -> Result<()> {
    let schema_type = schema.get("type").and_then(|t| t.as_str());

    match schema_type {
        Some("object") => validate_object(value, schema, path),
        Some("array") => validate_array(value, schema, path),
        Some("string") => validate_string(value, schema, path),
        Some("number") | Some("integer") => validate_number(value, schema, path),
        Some("boolean") => validate_boolean(value, path),
        Some("null") => validate_null(value, path),
        None => {
            // Check for enum
            if let Some(enum_values) = schema.get("enum") {
                validate_enum(value, enum_values, path)
            } else {
                Ok(()) // No type constraint
            }
        }
        Some(t) => anyhow::bail!("Unknown type '{}' at {}", t, path),
    }
}

fn validate_object(value: &Value, schema: &Value, path: &str) -> Result<()> {
    let obj = value
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("Expected object at {}", path))?;

    // Check required properties
    if let Some(required) = schema.get("required").and_then(|r| r.as_array()) {
        for req in required {
            if let Some(prop_name) = req.as_str() {
                if !obj.contains_key(prop_name) {
                    anyhow::bail!("Missing required property '{}' at {}", prop_name, path);
                }
            }
        }
    }

    // Validate properties
    if let Some(properties) = schema.get("properties").and_then(|p| p.as_object()) {
        for (key, prop_schema) in properties {
            if let Some(prop_value) = obj.get(key) {
                let prop_path = format!("{}.{}", path, key);
                validate_value(prop_value, prop_schema, &prop_path)?;
            }
        }
    }

    Ok(())
}

fn validate_array(value: &Value, schema: &Value, path: &str) -> Result<()> {
    let arr = value
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("Expected array at {}", path))?;

    // Validate items
    if let Some(items_schema) = schema.get("items") {
        for (i, item) in arr.iter().enumerate() {
            let item_path = format!("{}[{}]", path, i);
            validate_value(item, items_schema, &item_path)?;
        }
    }

    // Check minItems/maxItems
    if let Some(min) = schema.get("minItems").and_then(|m| m.as_u64()) {
        if (arr.len() as u64) < min {
            anyhow::bail!("Array at {} has fewer than {} items", path, min);
        }
    }

    if let Some(max) = schema.get("maxItems").and_then(|m| m.as_u64()) {
        if (arr.len() as u64) > max {
            anyhow::bail!("Array at {} has more than {} items", path, max);
        }
    }

    Ok(())
}

fn validate_string(value: &Value, schema: &Value, path: &str) -> Result<()> {
    let s = value
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Expected string at {}", path))?;

    // Check minLength/maxLength
    if let Some(min) = schema.get("minLength").and_then(|m| m.as_u64()) {
        if (s.len() as u64) < min {
            anyhow::bail!("String at {} is shorter than {} characters", path, min);
        }
    }

    if let Some(max) = schema.get("maxLength").and_then(|m| m.as_u64()) {
        if (s.len() as u64) > max {
            anyhow::bail!("String at {} is longer than {} characters", path, max);
        }
    }

    // Check pattern
    if let Some(pattern) = schema.get("pattern").and_then(|p| p.as_str()) {
        let re = regex::Regex::new(pattern)
            .context(format!("Invalid pattern '{}' at {}", pattern, path))?;
        if !re.is_match(s) {
            anyhow::bail!("String at {} does not match pattern '{}'", path, pattern);
        }
    }

    Ok(())
}

fn validate_number(value: &Value, schema: &Value, path: &str) -> Result<()> {
    let num = value
        .as_f64()
        .ok_or_else(|| anyhow::anyhow!("Expected number at {}", path))?;

    // Check integer constraint
    if schema.get("type").and_then(|t| t.as_str()) == Some("integer") {
        if num.fract() != 0.0 {
            anyhow::bail!("Expected integer at {}", path);
        }
    }

    // Check minimum/maximum
    if let Some(min) = schema.get("minimum").and_then(|m| m.as_f64()) {
        if num < min {
            anyhow::bail!("Number at {} is less than minimum {}", path, min);
        }
    }

    if let Some(max) = schema.get("maximum").and_then(|m| m.as_f64()) {
        if num > max {
            anyhow::bail!("Number at {} is greater than maximum {}", path, max);
        }
    }

    Ok(())
}

fn validate_boolean(value: &Value, path: &str) -> Result<()> {
    value
        .as_bool()
        .ok_or_else(|| anyhow::anyhow!("Expected boolean at {}", path))?;
    Ok(())
}

fn validate_null(value: &Value, path: &str) -> Result<()> {
    if !value.is_null() {
        anyhow::bail!("Expected null at {}", path);
    }
    Ok(())
}

fn validate_enum(value: &Value, enum_values: &Value, path: &str) -> Result<()> {
    let allowed = enum_values
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("Invalid enum definition at {}", path))?;

    if !allowed.contains(value) {
        anyhow::bail!(
            "Value at {} is not one of the allowed enum values: {:?}",
            path,
            allowed
        );
    }

    Ok(())
}

/// Convert a schema to LM Studio API format
pub fn schema_to_response_format(schema: Value, name: &str) -> Value {
    serde_json::json!({
        "type": "json_schema",
        "json_schema": {
            "name": name,
            "strict": true,
            "schema": schema
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // ===== Object Validation Tests =====

    #[test]
    fn test_validate_simple_object() {
        let schema = json!({
            "type": "object",
            "properties": {
                "name": { "type": "string" },
                "age": { "type": "integer" }
            },
            "required": ["name"]
        });

        let valid = json!({"name": "Alice", "age": 30});
        assert!(validate_json(&valid, &schema).is_ok());

        let missing_required = json!({"age": 30});
        assert!(validate_json(&missing_required, &schema).is_err());
    }

    #[test]
    fn test_validate_empty_object() {
        let schema = json!({
            "type": "object"
        });

        let valid = json!({});
        assert!(validate_json(&valid, &schema).is_ok());
    }

    #[test]
    fn test_validate_object_not_object() {
        let schema = json!({
            "type": "object"
        });

        let invalid = json!("not an object");
        assert!(validate_json(&invalid, &schema).is_err());
    }

    // ===== String Validation Tests =====

    #[test]
    fn test_validate_string() {
        let schema = json!({
            "type": "string"
        });

        assert!(validate_json(&json!("hello"), &schema).is_ok());
        assert!(validate_json(&json!(123), &schema).is_err());
    }

    #[test]
    fn test_validate_string_length() {
        let schema = json!({
            "type": "string",
            "minLength": 2,
            "maxLength": 10
        });

        assert!(validate_json(&json!("hi"), &schema).is_ok());
        assert!(validate_json(&json!("hello world"), &schema).is_err());
        assert!(validate_json(&json!("h"), &schema).is_err());
    }

    #[test]
    fn test_validate_string_pattern() {
        let schema = json!({
            "type": "string",
            "pattern": "^[a-z]+$"
        });

        assert!(validate_json(&json!("hello"), &schema).is_ok());
        assert!(validate_json(&json!("Hello123"), &schema).is_err());
    }

    #[test]
    fn test_validate_string_invalid_pattern() {
        let schema = json!({
            "type": "string",
            "pattern": "[invalid("
        });

        assert!(validate_json(&json!("test"), &schema).is_err());
    }

    // ===== Number Validation Tests =====

    #[test]
    fn test_validate_number() {
        let schema = json!({
            "type": "number"
        });

        assert!(validate_json(&json!(42), &schema).is_ok());
        assert!(validate_json(&json!(3.14), &schema).is_ok());
        assert!(validate_json(&json!("not a number"), &schema).is_err());
    }

    #[test]
    fn test_validate_integer() {
        let schema = json!({
            "type": "integer"
        });

        assert!(validate_json(&json!(42), &schema).is_ok());
        assert!(validate_json(&json!(3.0), &schema).is_ok()); // 3.0 is valid integer in JSON
        assert!(validate_json(&json!(3.14), &schema).is_err());
    }

    #[test]
    fn test_validate_number_range() {
        let schema = json!({
            "type": "number",
            "minimum": 0,
            "maximum": 100
        });

        assert!(validate_json(&json!(50), &schema).is_ok());
        assert!(validate_json(&json!(0), &schema).is_ok());
        assert!(validate_json(&json!(100), &schema).is_ok());
        assert!(validate_json(&json!(-1), &schema).is_err());
        assert!(validate_json(&json!(101), &schema).is_err());
    }

    // ===== Array Validation Tests =====

    #[test]
    fn test_validate_array() {
        let schema = json!({
            "type": "array",
            "items": { "type": "string" }
        });

        assert!(validate_json(&json!(["a", "b", "c"]), &schema).is_ok());
        assert!(validate_json(&json!([1, 2, 3]), &schema).is_err());
    }

    #[test]
    fn test_validate_array_length() {
        let schema = json!({
            "type": "array",
            "minItems": 1,
            "maxItems": 3
        });

        assert!(validate_json(&json!([1]), &schema).is_ok());
        assert!(validate_json(&json!([1, 2, 3]), &schema).is_ok());
        assert!(validate_json(&json!([]), &schema).is_err());
        assert!(validate_json(&json!([1, 2, 3, 4]), &schema).is_err());
    }

    #[test]
    fn test_validate_array_not_array() {
        let schema = json!({
            "type": "array"
        });

        assert!(validate_json(&json!("not an array"), &schema).is_err());
    }

    #[test]
    fn test_validate_nested_array() {
        let schema = json!({
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" }
                }
            }
        });

        assert!(validate_json(&json!([{"name": "test"}]), &schema).is_ok());
        assert!(validate_json(&json!([{"name": 123}]), &schema).is_err());
    }

    // ===== Boolean and Null Validation Tests =====

    #[test]
    fn test_validate_boolean() {
        let schema = json!({
            "type": "boolean"
        });

        assert!(validate_json(&json!(true), &schema).is_ok());
        assert!(validate_json(&json!(false), &schema).is_ok());
        assert!(validate_json(&json!("true"), &schema).is_err());
    }

    #[test]
    fn test_validate_null() {
        let schema = json!({
            "type": "null"
        });

        assert!(validate_json(&json!(null), &schema).is_ok());
        assert!(validate_json(&json!("null"), &schema).is_err());
        assert!(validate_json(&json!(0), &schema).is_err());
    }

    // ===== Enum Validation Tests =====

    #[test]
    fn test_validate_enum() {
        let schema = json!({
            "type": "object",
            "properties": {
                "status": { "enum": ["active", "inactive"] }
            }
        });

        let valid = json!({"status": "active"});
        assert!(validate_json(&valid, &schema).is_ok());

        let invalid = json!({"status": "unknown"});
        assert!(validate_json(&invalid, &schema).is_err());
    }

    #[test]
    fn test_validate_enum_direct() {
        let schema = json!({
            "enum": [1, 2, 3]
        });

        assert!(validate_json(&json!(1), &schema).is_ok());
        assert!(validate_json(&json!(4), &schema).is_err());
    }

    #[test]
    fn test_validate_enum_invalid_definition() {
        let schema = json!({
            "enum": "not an array"
        });

        assert!(validate_json(&json!("test"), &schema).is_err());
    }

    // ===== Complex Schema Tests =====

    #[test]
    fn test_validate_nested_object() {
        let schema = json!({
            "type": "object",
            "properties": {
                "user": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "email": { "type": "string" }
                    },
                    "required": ["name"]
                }
            }
        });

        let valid = json!({"user": {"name": "Alice", "email": "alice@example.com"}});
        assert!(validate_json(&valid, &schema).is_ok());

        let invalid = json!({"user": {"email": "alice@example.com"}});
        assert!(validate_json(&invalid, &schema).is_err());
    }

    #[test]
    fn test_validate_complex_schema() {
        let schema = json!({
            "type": "object",
            "properties": {
                "id": { "type": "integer" },
                "name": { "type": "string", "minLength": 1 },
                "tags": {
                    "type": "array",
                    "items": { "type": "string" }
                },
                "metadata": {
                    "type": "object"
                }
            },
            "required": ["id", "name"]
        });

        let valid = json!({
            "id": 1,
            "name": "Test",
            "tags": ["a", "b"],
            "metadata": {}
        });
        assert!(validate_json(&valid, &schema).is_ok());

        let missing = json!({"id": 1});
        assert!(validate_json(&missing, &schema).is_err());
    }

    // ===== Response Format Tests =====

    #[test]
    fn test_schema_to_response_format() {
        let schema = json!({
            "type": "object",
            "properties": {
                "name": { "type": "string" }
            }
        });

        let format = schema_to_response_format(schema, "my_schema");

        assert_eq!(format["type"], "json_schema");
        assert_eq!(format["json_schema"]["name"], "my_schema");
        assert_eq!(format["json_schema"]["strict"], true);
        assert!(format["json_schema"]["schema"]["properties"]["name"].is_object());
    }

    // ===== Unknown Type Tests =====

    #[test]
    fn test_validate_unknown_type() {
        let schema = json!({
            "type": "unknown_type"
        });

        assert!(validate_json(&json!("test"), &schema).is_err());
    }

    // ===== Edge Cases =====

    #[test]
    fn test_validate_empty_schema() {
        let schema = json!({});

        assert!(validate_json(&json!("anything"), &schema).is_ok());
        assert!(validate_json(&json!(123), &schema).is_ok());
    }

    #[test]
    fn test_validate_deeply_nested() {
        let schema = json!({
            "type": "object",
            "properties": {
                "a": {
                    "type": "object",
                    "properties": {
                        "b": {
                            "type": "object",
                            "properties": {
                                "c": { "type": "string" }
                            }
                        }
                    }
                }
            }
        });

        let valid = json!({"a": {"b": {"c": "deep"}}});
        assert!(validate_json(&valid, &schema).is_ok());

        let invalid = json!({"a": {"b": {"c": 123}}});
        assert!(validate_json(&invalid, &schema).is_err());
    }
}
