//! Offline schema validation with exact decimal range extensions.
use serde_json::{Value, json};

/// A decimal integer in the union of the signed and unsigned 128-bit ranges.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Wide {
    Negative(i128),
    Nonnegative(u128),
}

fn wide(text: &str) -> Option<Wide> {
    text.parse::<u128>()
        .map(Wide::Nonnegative)
        .or_else(|_| text.parse::<i128>().map(Wide::Negative))
        .ok()
}

struct IntegerBound {
    value: Wide,
    minimum: bool,
}
impl<'i> jsonschema::Keyword<'i> for IntegerBound {
    fn validate(&self, instance: &'i Value) -> Result<(), jsonschema::ValidationError<'i>> {
        if self.is_valid(instance) {
            Ok(())
        } else {
            Err(jsonschema::ValidationError::custom(
                "decimal integer outside declared range",
            ))
        }
    }
    fn is_valid(&self, instance: &'i Value) -> bool {
        instance.as_str().and_then(wide).is_some_and(|v| {
            if self.minimum {
                v >= self.value
            } else {
                v <= self.value
            }
        })
    }
}

pub fn at(document: &Value, pointer: &str) -> jsonschema::Validator {
    let mut schema = document.clone();
    schema["$ref"] = json!(format!("#{pointer}"));
    jsonschema::options()
        .with_keyword("x-integer-minimum", |_, bound: &Value, _| {
            Ok(Box::new(IntegerBound {
                value: wide(bound.as_str().unwrap()).unwrap(),
                minimum: true,
            }))
        })
        .with_keyword("x-integer-maximum", |_, bound: &Value, _| {
            Ok(Box::new(IntegerBound {
                value: wide(bound.as_str().unwrap()).unwrap(),
                minimum: false,
            }))
        })
        .build(&schema)
        .unwrap()
}
