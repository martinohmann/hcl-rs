use super::*;
use crate::edit::template::{Element, Template};
use crate::edit::{self, Spanned};
use std::hash::{BuildHasher, Hash, RandomState};

/// Groups of expressions which are equal after converting them into `hcl-rs` types, but differ in
/// their representation.
const EQUAL_EXPRS: &[&[&str]] = &[
    &["(null)", "( null )"],
    &["1", "1.0", "1e0"],
    &["\"a\"", "\"a\""],
    &["[1, 2]", "[ 1 , 2, ]"],
    &[
        "{a = 1, \"b\" = {c = [1]}}",
        "{ a: 1 , \"b\" = { c = [ 1 ] }, }",
        "{\"b\" = {c = [1]}, a = 1}",
    ],
    &["{a = {b = 1, c = 2}}", "{a = {c = 2, b = 1}}"],
    &["\"${a}b\"", "\"${a}b\""],
    &["\"%{if a}b%{else}c%{endif}\""],
    &["\"%{for k, v in a}${v}%{endfor}\""],
    &["<<-EOT\n  a\n  EOT", "<<-EOT\n    a\n    EOT"],
    &["(a)", "( a )"],
    &["a ? b : c", "a?b:c"],
    &["f(1, 2)", "f( 1 ,2, )"],
    &["ns::f(a...)", "ns :: f( a... )"],
    &["a.b[0].*[*].1", "a .b [ 0 ] .* [ * ] .1"],
    &["-a", "- a"],
    &["a + b * c", "a+b*c"],
    &["[for x in y: x if x]", "[ for x in y : x if x ]"],
    &[
        "{for k, v in y: k => v... if v}",
        "{ for k, v in y : k => v ... if v }",
    ],
];

/// Expressions which are not necessarily equal to each other. Their keys must have equal hashes
/// if they compare equal.
const OTHER_EXPRS: &[&str] = &[
    "18446744073709551614",
    "18446744073709551615",
    "18446744073709551616",
];

fn hash<T: Hash>(value: &T) -> u64 {
    // The hashes are only compared within a single test run, so the random seed does not matter.
    thread_local!(static STATE: RandomState = RandomState::new());
    STATE.with(|state| state.hash_one(value))
}

fn convert(input: &str) -> Expression {
    edit::parser::parse_expr(input)
        .unwrap_or_else(|err| panic!("failed to parse `{input}`: {err}"))
        .into()
}

#[test]
fn equal_object_keys_have_equal_hashes() {
    let mut keys: Vec<ObjectKey> = EQUAL_EXPRS
        .iter()
        .flat_map(|group| group.iter())
        .chain(OTHER_EXPRS)
        .map(|input| ObjectKey::Expression(convert(input)))
        .collect();

    keys.push(ObjectKey::Identifier(Identifier::new("a").unwrap()));
    keys.push(ObjectKey::Identifier(Identifier::new("b").unwrap()));

    for a in &keys {
        for b in &keys {
            if a == b {
                assert_eq!(
                    hash(a),
                    hash(b),
                    "hashes of equal keys differ: {a:?} and {b:?}"
                );
            }
        }
    }
}

#[test]
fn equal_exprs_are_equal() {
    // Make sure that `equal_object_keys_have_equal_hashes` actually covers keys with different
    // representations.
    for group in EQUAL_EXPRS {
        let first = convert(group[0]);

        for input in &group[1..] {
            assert_eq!(convert(input), first, "{input} != {}", group[0]);
        }
    }
}

#[test]
fn convert_object_with_keys_that_become_equal() {
    // Different `hcl-edit` object keys can be converted into the same `hcl-rs` object key. The
    // first key keeps its position and the last value wins.
    let literal = |s: &str| Element::Literal(Spanned::new(s.to_owned()));
    let key = |elements| {
        edit::expr::ObjectKey::Expression(
            edit::template::StringTemplate::from(Template::from(elements)).into(),
        )
    };

    let object: edit::expr::Object = [
        (key(vec![literal("ab")]), edit::expr::Expression::from(1)),
        (
            edit::expr::ObjectKey::from(edit::Ident::new("c")),
            edit::expr::Expression::from(2),
        ),
        (
            key(vec![literal("a"), literal("b")]),
            edit::expr::Expression::from(3),
        ),
    ]
    .into_iter()
    .collect();

    assert_eq!(object.len(), 3);

    let Expression::Object(converted) = Expression::from(edit::expr::Expression::Object(object))
    else {
        panic!("expected object");
    };

    // Compare the items as vector, because comparing objects does not consider the item order.
    let expected = vec![
        (
            ObjectKey::Expression(TemplateExpr::QuotedString("ab".into()).into()),
            Expression::from(3),
        ),
        (
            ObjectKey::Identifier(Identifier::new("c").unwrap()),
            Expression::from(2),
        ),
    ];

    assert_eq!(converted.into_vec(), expected);
}
