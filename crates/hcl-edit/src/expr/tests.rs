use super::*;
use crate::template::{Element, Template};
use crate::Spanned;
use std::hash::{BuildHasher, Hash, RandomState};

/// Groups of expressions which are equal, but differ in their representation.
const EQUAL_EXPRS: &[&[&str]] = &[
    &["(null)", "( null /* c */ )"],
    &["(true)", "( true // c\n)"],
    &["1", "1.0", "1e0", "10e-1"],
    &["(\"a\")", "( \"a\" # c\n)"],
    &["[1, 2]", "[ 1 , 2 ]", "[1, /* c */ 2]"],
    &["[1, 2,]", "[ 1,2,]", "[1, 2, ]", "[1, 2, /* c */]"],
    &["{a = 1}", "{ a  =  1 }", "{a = 1 }"],
    &["{a = 1, b = 2}", "{ a = 1 , b = 2 }"],
    &["{a = 1, b = 2,}", "{b = 2, a = 1,}"],
    &["{a = {b = 1, c = 2,}}", "{a = {c = 2, b = 1,}}"],
    &["{\"a\" = {b = [1]}}", "{ \"a\" = { b = [ 1 ] } }"],
    &["\"${a}b\"", "\"${ a }b\""],
    &[
        "\"%{if a}b%{else}c%{endif}\"",
        "\"%{ if a }b%{ else }c%{ endif }\"",
    ],
    &[
        "\"%{for k, v in a}${v}%{endfor}\"",
        "\"%{ for k, v in a }${v}%{ endfor }\"",
    ],
    &["<<EOT\na\nEOT", "<<EOT\na\n  EOT"],
    &["<<-EOT\n  a\n  EOT", "<<-EOT\n  a\n  EOT"],
    &["(a)", "( a )", "(/* c */ a)", "( a /* c */ )"],
    &["a ? b : c", "a?b:c"],
    &["f(1, 2)", "f( 1 ,2 )"],
    &["f(a...)", "f( a...)", "f( a ... )"],
    &["ns::f(1)", "ns :: f(1)"],
    &["a.b[0].*[*].1", "a .b [ 0 ] .* [ * ] .1"],
    &["-a", "- a"],
    &["!a", "! a"],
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

fn object_keys() -> Vec<ObjectKey> {
    let mut keys: Vec<ObjectKey> = EQUAL_EXPRS
        .iter()
        .flat_map(|group| group.iter())
        .chain(OTHER_EXPRS)
        .flat_map(|input| {
            let expr = parser::parse_expr(input)
                .unwrap_or_else(|err| panic!("failed to parse `{input}`: {err}"));
            let mut despanned = expr.clone();
            despanned.despan(input);
            [
                ObjectKey::Expression(expr),
                ObjectKey::Expression(despanned),
            ]
        })
        .collect();

    // Keys which only differ in their decor.
    let mut decorated = Decorated::new(Ident::new("a"));
    decorated.decor_mut().set_prefix(" ");
    keys.push(ObjectKey::Ident(Decorated::new(Ident::new("a"))));
    keys.push(ObjectKey::Ident(decorated));

    // Templates which can not be produced by the parser.
    let literal = |s: &str| Element::Literal(Spanned::new(s.to_owned()));
    for elements in [vec![literal("ab")], vec![literal("a"), literal("b")]] {
        let template = StringTemplate::from(Template::from(elements));
        keys.push(ObjectKey::Expression(template.into()));
    }

    keys
}

#[test]
fn equal_object_keys_have_equal_hashes() {
    let keys = object_keys();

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
fn object_keys_can_be_looked_up_after_despanning() {
    // Parsing despans the object keys after they were inserted, which must not change their hash.
    let inputs = [
        "{a = 1, [1, ] = 1}",
        "{a = 1, f(1, ) = 1}",
        "{a = 1, ({b = 1 }) = 1}",
        "{a = 1, \"%{ if a }b%{ endif }\" = 1}",
        "{a = 1, \"%{ for v in a }b%{ endfor }\" = 1}",
    ];

    for input in inputs {
        let expr = parser::parse_expr(input).unwrap();
        let object = expr.as_object().unwrap();
        assert!(
            object.len() > 1,
            "single item objects are not looked up by hash"
        );

        for (key, _) in object {
            assert!(
                object.contains_key(key),
                "key {key:?} not found in `{input}`"
            );
        }
    }
}

#[test]
fn equal_exprs_are_equal() {
    // Make sure that `equal_object_keys_have_equal_hashes` actually covers keys with different
    // representations.
    for group in EQUAL_EXPRS {
        let first = parser::parse_expr(group[0]).unwrap();

        for input in &group[1..] {
            assert_eq!(
                parser::parse_expr(input).unwrap(),
                first,
                "{input} != {}",
                group[0]
            );
        }
    }
}
