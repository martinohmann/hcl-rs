//! Large input must be parsed and converted in linear time.
//!
//! The parser itself is tested in `hcl-edit`. These tests make sure that the conversion of the
//! parsed input into `hcl-rs` types grows linearly with the input size as well.

use hcl::eval::{Context, Evaluate};
use hcl::{Body, Expression, Value};
use std::time::Duration;
use testdata::large::{object_inputs, with_timeout};

#[test]
fn large_objects() {
    with_timeout(Duration::from_secs(30), || {
        for (name, input) in object_inputs(20_000) {
            // Parses the input, converts it into `hcl-rs` types and deserializes them.
            let body: Body = hcl::from_str(&input)
                .unwrap_or_else(|err| panic!("failed to parse object with {name}: {err}"));

            let Some(Expression::Object(object)) = body.attributes().next().map(|attr| &attr.expr)
            else {
                panic!("expected object with {name}");
            };

            assert_eq!(
                object.len(),
                20_000,
                "unexpected length of object with {name}"
            );
        }
    });
}

#[test]
fn large_objects_from_values() {
    with_timeout(Duration::from_secs(30), || {
        // Only objects whose keys can be evaluated without variables.
        for (name, input) in object_inputs(20_000).into_iter().take(3) {
            let value: Value = hcl::eval::from_str(&input, &Context::new())
                .unwrap_or_else(|err| panic!("failed to evaluate object with {name}: {err}"));

            let expr = hcl::to_expression(&value).unwrap();
            // Comparing objects with `==` takes quadratic time, compare their formatted output instead.
            assert_eq!(Expression::from(value).to_string(), expr.to_string());

            let Expression::Object(object) = expr else {
                panic!("expected object with {name}");
            };

            let Some(Expression::Object(object)) = object.values().next() else {
                panic!("expected nested object with {name}");
            };

            assert_eq!(
                object.len(),
                20_000,
                "unexpected length of object with {name}"
            );
        }
    });
}

#[test]
fn large_objects_evaluated_in_place() {
    with_timeout(Duration::from_secs(30), || {
        // Only objects whose keys can be evaluated without variables.
        for (name, input) in object_inputs(20_000).into_iter().take(3) {
            let mut body = hcl::parse(&input).unwrap();
            body.evaluate_in_place(&Context::new())
                .unwrap_or_else(|err| panic!("failed to evaluate object with {name}: {err}"));

            let Some(Expression::Object(object)) = body.attributes().next().map(|attr| &attr.expr)
            else {
                panic!("expected object with {name}");
            };

            assert_eq!(
                object.len(),
                20_000,
                "unexpected length of object with {name}"
            );
        }
    });
}
