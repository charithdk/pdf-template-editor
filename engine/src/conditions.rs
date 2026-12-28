//! When a part of a document is shown.

use crate::data::Typed;
use crate::dates::Date;
use crate::template::InputType;
use serde::Deserialize;
use serde_json::Value;
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Condition {
    /// Every one of these has to be true.
    All(Vec<Test>),
    /// One of these is enough.
    Any(Vec<Test>),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Test {
    /// The name of an input. Fields of a list are written `items.price`, and only work in what repeats for this list.
    pub input: String,
    pub is: Comparison,
    /// The text, number or date that it's compared with.
    #[serde(default)]
    pub value: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Comparison {
    /// There is something in it. For a list, that's at least one entry.
    Given,
    Missing,
    Yes,
    /// Also if it's missing.
    No,
    EqualTo,
    /// Also if it's missing.
    NotEqualTo,
    MoreThan,
    LessThan,
    AtLeast,
    AtMost,
}

impl Condition {
    pub fn tests(&self) -> &[Test] {
        match self {
            Condition::All(tests) | Condition::Any(tests) => tests,
        }
    }

    /// `value` finds the value of an input by its name, together with the input's type.
    pub fn is_met(&self, value: impl Fn(&str) -> (Option<Typed>, InputType)) -> bool {
        let is_true = |test: &Test| {
            let (value, kind) = value(&test.input);
            test.is_true(value, kind)
        };
        match self {
            Condition::All(tests) => tests.iter().all(is_true),
            Condition::Any(tests) => tests.iter().any(is_true),
        }
    }

    /// Whether it can be met if there is nothing in any of these inputs. The others can have any value.
    pub fn can_be_met_without(&self, inputs: &[&str]) -> bool {
        let can_be_true = |test: &Test| !inputs.contains(&&*test.input) || test.is_true(None, InputType::Text);
        match self {
            Condition::All(tests) => tests.iter().all(can_be_true),
            Condition::Any(tests) => tests.iter().any(can_be_true),
        }
    }
}

impl Test {
    fn is_true(&self, value: Option<Typed>, kind: InputType) -> bool {
        let is_yes = value == Some(Typed::Boolean(true));
        let is_given = value.is_some();
        let order = || compare(&value?, &Typed::read(&self.value, kind)?);
        match self.is {
            Comparison::Given => is_given,
            Comparison::Missing => !is_given,
            Comparison::Yes => is_yes,
            Comparison::No => !is_yes,
            Comparison::EqualTo => order() == Some(Ordering::Equal),
            Comparison::NotEqualTo => order() != Some(Ordering::Equal),
            Comparison::MoreThan => order().is_some_and(Ordering::is_gt),
            Comparison::LessThan => order().is_some_and(Ordering::is_lt),
            Comparison::AtLeast => order().is_some_and(Ordering::is_ge),
            Comparison::AtMost => order().is_some_and(Ordering::is_le),
        }
    }

    /// What's wrong with it if the input has this type, as a sentence without the full stop.
    pub fn problem(&self, kind: InputType) -> Option<String> {
        let (name, needs_value) = (&self.input, self.is.needs_value());
        if !self.is.fits(kind) {
            let (is, kind) = (self.is.name(), kind.name());
            return Some(format!("A condition can't check whether {name} is {is}, because it's {kind}"));
        }
        if needs_value && Typed::read(&self.value, kind).is_none() {
            let (value, kind) = (&self.value, kind.name());
            return Some(match value {
                Value::Null => format!("A condition has nothing to compare {name} with"),
                _ => format!("A condition compares {name} with {value}, which isn't {kind}"),
            });
        }
        None
    }
}

/// How two values of the same type compare. Capital letters and spaces around a text make no difference, and neither does
/// the time of a date if the other one has none.
fn compare(value: &Typed, other: &Typed) -> Option<Ordering> {
    let folded = |text: &str| text.trim().to_lowercase();
    match (value, other) {
        (Typed::Text(value), Typed::Text(other)) => Some(folded(value).cmp(&folded(other))),
        (Typed::Number(value), Typed::Number(other)) => Some(value.compare(other)),
        (Typed::Date(value), Typed::Date(other)) => {
            let time = other.time.map(|_| value.time.unwrap_or_default());
            Some(Date { time, ..*value }.cmp(other))
        }
        _ => None,
    }
}

impl Comparison {
    fn needs_value(self) -> bool {
        !matches!(self, Comparison::Given | Comparison::Missing | Comparison::Yes | Comparison::No)
    }

    fn fits(self, kind: InputType) -> bool {
        match self {
            Comparison::Given | Comparison::Missing => true,
            Comparison::Yes | Comparison::No => kind == InputType::Boolean,
            Comparison::EqualTo | Comparison::NotEqualTo => {
                matches!(kind, InputType::Text | InputType::Number | InputType::Date)
            }
            _ => matches!(kind, InputType::Number | InputType::Date),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Comparison::Given => "there",
            Comparison::Missing => "missing",
            Comparison::Yes => "yes",
            Comparison::No => "no",
            Comparison::EqualTo => "equal to something",
            Comparison::NotEqualTo => "different from something",
            Comparison::MoreThan => "more than something",
            Comparison::LessThan => "less than something",
            Comparison::AtLeast => "at least something",
            Comparison::AtMost => "at most something",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json};

    fn is_met(kind: InputType, value: Value, is: &str, other: Value) -> bool {
        let condition: Condition = from_value(json!({ "all": [{ "input": "a", "is": is, "value": other }] })).unwrap();
        assert_eq!(condition.tests()[0].problem(kind), None);
        condition.is_met(|_| (Typed::read(&value, kind), kind))
    }

    #[test]
    fn compares_values() {
        // Each value with the comparisons that hold.
        let all = ["given", "missing", "equal-to", "not-equal-to", "more-than", "less-than", "at-least", "at-most"];
        let (more, less) =
            (["given", "not-equal-to", "more-than", "at-least"], ["given", "not-equal-to", "less-than", "at-most"]);
        let same = ["given", "equal-to", "at-least", "at-most"];
        let none = ["missing", "not-equal-to"];
        for (kind, value, other, holds) in [
            (InputType::Number, json!(10), json!(9), &more[..]),
            (InputType::Number, json!("9.50"), json!(9.5), &same),
            (InputType::Number, json!(-1), json!("0"), &less),
            (InputType::Number, json!(null), json!(0), &none),
            (InputType::Date, json!("2026-12-24"), json!("2026-12-23"), &more),
            (InputType::Date, json!("2026-12-24T10:00"), json!("2026-12-24"), &same),
            (InputType::Date, json!("2026-12-24T10:00"), json!("2026-12-24T09:59"), &more),
            (InputType::Date, json!("2026-12-24"), json!("2026-12-24T00:01"), &less),
            (InputType::Date, json!(""), json!("2026-12-24"), &none),
        ] {
            let found: Vec<&str> =
                all.into_iter().filter(|is| is_met(kind, value.clone(), is, other.clone())).collect();
            assert_eq!(found, holds, "{value} and {other}");
        }
        for (value, other, is_same) in [
            (json!(" Zoë GmbH"), json!("zoË gmbh "), true),
            (json!("a"), json!("b"), false),
            (json!(7), json!("7"), true),
        ] {
            assert_eq!(is_met(InputType::Text, value.clone(), "equal-to", other.clone()), is_same);
            assert_eq!(is_met(InputType::Text, value, "not-equal-to", other), !is_same);
        }
        for (value, is_yes) in [(json!(true), true), (json!("false"), false), (json!(null), false)] {
            assert_eq!(is_met(InputType::Boolean, value.clone(), "yes", Value::Null), is_yes);
            assert_eq!(is_met(InputType::Boolean, value, "no", Value::Null), !is_yes);
        }
        assert!(is_met(InputType::List, json!([{}]), "given", Value::Null));
        assert!(is_met(InputType::List, json!([]), "missing", Value::Null));
    }

    #[test]
    fn joins_several_tests() {
        let with = |tests: Value| -> bool {
            let value = |name: &str| (Typed::read(&json!(name == "a"), InputType::Boolean), InputType::Boolean);
            from_value::<Condition>(tests).unwrap().is_met(value)
        };
        let (a, b) = (json!({ "input": "a", "is": "yes" }), json!({ "input": "b", "is": "yes" }));
        assert!(!with(json!({ "all": [a, b] })) && with(json!({ "any": [a, b] })) && with(json!({ "all": [a] })));
    }

    #[test]
    fn explains_mistakes() {
        for (kind, is, value, problem) in [
            (
                InputType::Text,
                "more-than",
                json!("a"),
                "A condition can't check whether x is more than something, because it's text",
            ),
            (InputType::Image, "yes", json!(null), "A condition can't check whether x is yes, because it's an image"),
            (InputType::Number, "at-most", json!("ten"), "A condition compares x with \"ten\", which isn't a number"),
            (InputType::Date, "equal-to", json!(null), "A condition has nothing to compare x with"),
        ] {
            let test: Test = from_value(json!({ "input": "x", "is": is, "value": value })).unwrap();
            assert_eq!(test.problem(kind).as_deref(), Some(problem));
        }
    }
}
