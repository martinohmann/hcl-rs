mod common;

use common::{assert_eval, assert_eval_ctx, assert_eval_error};
use hcl::eval::{Context, ErrorKind, EvalResult, Evaluate, FuncArgs, FuncDef, ParamType};
use hcl::expr::{
    BinaryOp, BinaryOperator, Conditional, Expression, ForExpr, FuncCall, TemplateExpr, Traversal,
    TraversalOperator, Variable,
};
use hcl::structure::Body;
use hcl::template::Template;
use hcl::{Attribute, Block, Identifier, Number, Value};
use indoc::indoc;

#[test]
fn eval_binary_op() {
    use BinaryOperator::*;

    assert_eval(
        BinaryOp::new(
            BinaryOp::new(1, Div, 2),
            Mul,
            BinaryOp::new(3, Plus, BinaryOp::new(4, Div, 5)),
        ),
        Value::from(1.9),
    );
    assert_eval(BinaryOp::new("foo", Eq, "foo"), Value::from(true));
    assert_eval(BinaryOp::new(false, Or, true), Value::from(true));
    assert_eval(BinaryOp::new(true, And, true), Value::from(true));
    assert_eval(BinaryOp::new(true, And, false), Value::from(false));
    assert_eval(BinaryOp::new(1, Less, 2), Value::from(true));
    assert_eval(
        BinaryOp::new(
            BinaryOp::new(1, Greater, 0),
            And,
            BinaryOp::new("foo", NotEq, Expression::Null),
        ),
        Value::from(true),
    );
}

#[test]
fn eval_remainder_of_negative_integers() {
    let parse = |input: &str| input.parse::<Expression>().unwrap();

    assert_eval(parse("-9223372036854775808 % -1"), Value::from(0));
    assert_eval(parse("-5 % (-4 % -2)"), Value::from(-5));
}

#[test]
fn eval_large_integer_and_float_equality() {
    assert_eval(
        "18446744073709551615 == 18446744073709551616"
            .parse::<Expression>()
            .unwrap(),
        Value::from(false),
    );
}

#[test]
fn eval_object_with_large_integer_and_float_keys() {
    let value = "{18446744073709551615 = 1, 18446744073709551616 = 2}"
        .parse::<Expression>()
        .unwrap()
        .evaluate(&Context::new())
        .unwrap();
    assert_eq!(value.as_object().unwrap().len(), 2);
}

#[test]
fn eval_chained_comparisons() {
    use BinaryOperator::*;

    // Comparison operators are left-associative, e.g. `1 == 2 == false` is `(1 == 2) == false`.
    let parse = |input: &str| input.parse::<Expression>().unwrap();

    assert_eval(parse("1 == 1 == true"), Value::from(true));
    assert_eval(parse("1 == 2 == false"), Value::from(true));
    assert_eval(parse("1 != 1 != true"), Value::from(true));
    assert_eval(parse("1 < 2 == 3 > 4"), Value::from(false));

    // `(1 < 2) < 3` compares a boolean with a number.
    let err = parse("1 < 2 < 3").evaluate(&Context::new()).unwrap_err();
    assert_eq!(
        err.kind(),
        &ErrorKind::BinaryOp(Value::from(true), Less, Value::from(3))
    );
}

#[test]
fn eval_string_equality_uses_nfc() {
    use BinaryOperator::*;

    // "año" spelled with a combining tilde and with the precomposed letter. The HCL spec defines
    // string equality on the NFC normalization of both strings.
    let decomposed = "an\u{303}o";
    let precomposed = "a\u{f1}o";

    assert_eval(
        BinaryOp::new(decomposed, Eq, precomposed),
        Value::from(true),
    );
    assert_eval(
        BinaryOp::new(precomposed, Eq, decomposed),
        Value::from(true),
    );
    assert_eval(
        BinaryOp::new(decomposed, NotEq, precomposed),
        Value::from(false),
    );
    assert_eval(BinaryOp::new(decomposed, Eq, "ano"), Value::from(false));
    assert_eval(
        BinaryOp::new(
            Expression::from_iter([decomposed]),
            Eq,
            Expression::from_iter([precomposed]),
        ),
        Value::from(true),
    );

    let parse = |input: String| input.parse::<Expression>().unwrap();

    assert_eval(
        parse(format!("{{\"{decomposed}\" = 1}}[\"{precomposed}\"]")),
        Value::from(1),
    );
    assert_eval(
        parse(format!("{{\"{precomposed}\" = 1}}[\"{decomposed}\"]")),
        Value::from(1),
    );
    assert_eval(
        parse(format!(
            "{{k = \"{decomposed}\"}} == {{k = \"{precomposed}\"}}"
        )),
        Value::from(true),
    );
    assert_eval(
        parse(format!(
            "{{\"{decomposed}\" = 1}} == {{\"{precomposed}\" = 1}}"
        )),
        Value::from(true),
    );
}

#[test]
fn eval_conditional() {
    assert_eval(Conditional::new(true, "yes", "no"), Value::from("yes"));
    assert_eval(Conditional::new(false, "yes", "no"), Value::from("no"));
    assert_eval_error(
        Conditional::new("foo", "yes", "no"),
        ErrorKind::Unexpected(Value::from("foo"), "a boolean"),
    );
}

#[test]
fn eval_for_expr() {
    assert_eval(
        ForExpr::new(
            Identifier::unchecked("item"),
            Expression::from_iter([1, 2, 3, 4, 5, 6, 7]),
            BinaryOp::new(Variable::unchecked("item"), BinaryOperator::Mul, 2),
        )
        .with_cond_expr(BinaryOp::new(
            Variable::unchecked("item"),
            BinaryOperator::Less,
            5,
        )),
        Value::from_iter([2, 4, 6, 8]),
    );

    assert_eval(
        ForExpr::new(
            Identifier::unchecked("value"),
            Expression::from_iter([("a", "1"), ("b", "2"), ("c", "3"), ("d", "4")]),
            Variable::unchecked("key"),
        )
        .with_key_var(Identifier::unchecked("key"))
        .with_key_expr(Variable::unchecked("value"))
        .with_cond_expr(BinaryOp::new(
            Variable::unchecked("key"),
            BinaryOperator::NotEq,
            Expression::from("d"),
        )),
        Value::from_iter([("1", "a"), ("2", "b"), ("3", "c")]),
    );

    assert_eval(
        ForExpr::new(
            Identifier::unchecked("value"),
            Expression::from_iter(["a", "b", "c", "d"]),
            Variable::unchecked("value"),
        )
        .with_key_var(Identifier::unchecked("index"))
        .with_key_expr(TemplateExpr::QuotedString("${index}".into())),
        Value::from_iter([("0", "a"), ("1", "b"), ("2", "c"), ("3", "d")]),
    );

    assert_eval(
        ForExpr::new(
            Identifier::unchecked("value"),
            Expression::from_iter([("a", "1"), ("b", "2"), ("c", "3"), ("d", "4")]),
            Variable::unchecked("key"),
        )
        .with_key_var(Identifier::unchecked("key")),
        Value::from_iter(["a", "b", "c", "d"]),
    );

    assert_eval(
        ForExpr::new(
            Identifier::unchecked("value"),
            Expression::from_iter(["a", "b", "c", "d"]),
            Variable::unchecked("value"),
        )
        .with_key_var(Identifier::unchecked("index"))
        .with_key_expr(TemplateExpr::from("${index}")),
        Value::from_iter([("0", "a"), ("1", "b"), ("2", "c"), ("3", "d")]),
    );

    assert_eval(
        ForExpr::new(
            Identifier::unchecked("value"),
            Expression::from_iter([("a", 1), ("b", 2), ("c", 3), ("d", 4)]),
            Variable::unchecked("value"),
        )
        .with_key_var(Identifier::unchecked("key"))
        .with_key_expr(Expression::from("foo"))
        .with_cond_expr(BinaryOp::new(
            Variable::unchecked("key"),
            BinaryOperator::NotEq,
            Expression::from("d"),
        ))
        .with_grouping(true),
        Value::from_iter([("foo", vec![1, 2, 3])]),
    );

    assert_eval_error(
        ForExpr::new(
            Identifier::unchecked("v"),
            Expression::from_iter(["a"]),
            Expression::Bool(true),
        )
        .with_key_expr(Expression::Null),
        ErrorKind::Unexpected(Value::Null, "a string, boolean or number"),
    );
}

#[test]
fn eval_for_over_object_in_key_order() {
    // As per the HCL spec, object elements are visited in the lexicographic order of their keys,
    // regardless of the order in which they are written.
    let input = indoc! {r#"
        keys    = [for k, v in {b = 1, c = 3, a = 2} : k]
        values  = [for v in {b = 1, c = 3, a = 2} : v]
        grouped = {for k, v in {b = 1, c = 3, a = 2} : "x" => v...}
        tmpl    = "%{for k, v in {b = 1, c = 3, a = 2}}${k}${v}%{endfor}"
    "#};

    let value: Value = hcl::eval::from_str(input, &Context::new()).unwrap();
    let object = value.as_object().unwrap();

    assert_eq!(object["keys"], Value::from_iter(["a", "b", "c"]));
    assert_eq!(object["values"], Value::from_iter([2, 1, 3]));
    assert_eq!(object["grouped"], Value::from_iter([("x", vec![2, 1, 3])]));
    assert_eq!(object["tmpl"], Value::from("a2b1c3"));
}

#[test]
fn eval_traversal() {
    use TraversalOperator::*;

    // legacy index access: expr.2
    assert_eval(
        Traversal::new(vec![1, 2, 3], [LegacyIndex(1)]),
        Value::from(2),
    );

    // legacy index access: expr[2]
    assert_eval(
        Traversal::new(vec![1, 2, 3], [Index(Expression::from(2))]),
        Value::from(3),
    );

    // get-attr: expr.foo
    assert_eval(
        Traversal::new(
            hcl::expression!({"foo" = [1, 2, 3], "bar" = []}),
            [GetAttr(Identifier::unchecked("foo"))],
        ),
        Value::from_iter([1, 2, 3]),
    );

    // chain get-attr -> index: expr.foo[2]
    assert_eval(
        Traversal::new(
            Traversal::new(
                hcl::expression!({"foo" = [1, 2, 3], "bar" = []}),
                [GetAttr(Identifier::unchecked("foo"))],
            ),
            [Index(Expression::from(2))],
        ),
        Value::from(3),
    );

    // full-splat non-array
    assert_eval(
        Traversal::new(
            hcl::expression!({"foo" = [1, 2, 3], "bar" = []}),
            [FullSplat, GetAttr(Identifier::unchecked("foo"))],
        ),
        Value::from_iter([vec![1, 2, 3]]),
    );

    // full-splat array
    assert_eval(
        Traversal::new(
            hcl::expression! {
                [
                    { "foo" = 2 },
                    { "foo" = 1, "bar" = 2 }
                ]
            },
            [FullSplat, GetAttr(Identifier::unchecked("foo"))],
        ),
        Value::from_iter([2, 1]),
    );

    // full-splat null
    assert_eval(
        Traversal::new(
            Expression::Null,
            [FullSplat, GetAttr(Identifier::unchecked("foo"))],
        ),
        Value::Array(vec![]),
    );

    // attr-splat non-array
    assert_eval(
        Traversal::new(
            hcl::expression!({"foo" = [1, 2, 3], "bar" = []}),
            [AttrSplat, GetAttr(Identifier::unchecked("foo"))],
        ),
        Value::from_iter([vec![1, 2, 3]]),
    );

    // attr-splat array
    assert_eval(
        Traversal::new(
            hcl::expression! {
                [
                    { "foo" = 2 },
                    { "foo" = 1, "bar" = 2 }
                ]
            },
            [AttrSplat, GetAttr(Identifier::unchecked("foo"))],
        ),
        Value::from_iter([2, 1]),
    );

    // attr-splat null
    assert_eval(
        Traversal::new(
            Expression::Null,
            [AttrSplat, GetAttr(Identifier::unchecked("foo"))],
        ),
        Value::Array(vec![]),
    );

    // attr-splat followed by non-get-attr
    assert_eval(
        Traversal::new(
            hcl::expression! {
                [
                    { "foo" = { "bar" = [1, 2, 3] } },
                    { "foo" = { "bar" = [10, 20, 30] } }
                ]
            },
            [
                AttrSplat,
                GetAttr(Identifier::unchecked("foo")),
                GetAttr(Identifier::unchecked("bar")),
                Index(hcl::expression!(1)),
            ],
        ),
        Value::from_iter([10, 20, 30]),
    );

    // full-splat followed by non-get-attr
    assert_eval(
        Traversal::new(
            hcl::expression! {
                [
                    { "foo" = { "bar" = [1, 2, 3] } },
                    { "foo" = { "bar" = [10, 20, 30] } }
                ]
            },
            [
                FullSplat,
                GetAttr(Identifier::unchecked("foo")),
                GetAttr(Identifier::unchecked("bar")),
                Index(hcl::expression!(1)),
            ],
        ),
        Value::from_iter([2, 20]),
    );

    // errors
    assert_eval_error(
        Traversal::new(vec![1, 2, 3], [LegacyIndex(5)]),
        ErrorKind::Index(5),
    );
}

#[test]
fn eval_func_call() {
    fn add(args: FuncArgs) -> EvalResult<Value, String> {
        let a = args[0].as_number().unwrap();
        let b = args[1].as_number().unwrap();
        Ok(Value::Number(*a + *b))
    }

    fn strlen(args: FuncArgs) -> EvalResult<Value, String> {
        Ok(Value::from(args[0].as_str().unwrap().len()))
    }

    let mut ctx = Context::new();
    ctx.declare_func(
        "add",
        FuncDef::builder()
            .params([ParamType::Number, ParamType::Number])
            .build(add),
    );
    ctx.declare_func(
        "strlen",
        FuncDef::builder().param(ParamType::String).build(strlen),
    );

    assert_eval_ctx(
        &ctx,
        FuncCall::builder("add")
            .arg(FuncCall::builder("strlen").arg("foo").build())
            .arg(2)
            .build(),
        Value::from(5),
    )
}

#[test]
fn eval_template() {
    use std::str::FromStr;

    let mut ctx = Context::new();
    ctx.declare_var("name", "World");

    assert_eval_ctx(
        &ctx,
        Template::from_str("Hello, ${name ~} !").unwrap(),
        String::from("Hello, World!"),
    );

    let template_str = indoc! {r#"
        Let's ${~ what ~} :
        %{ for item in items ~}
        - ${item}

        %{~ endfor ~}

        Yay!

    "#};

    let expected = indoc! {r#"
        Let's render a list:
        - foo
        - bar
        - baz

        Yay!

    "#};

    let mut ctx = Context::new();
    ctx.declare_var("what", " render a list");
    ctx.declare_var("items", vec!["foo", "bar", "baz"]);

    assert_eval_ctx(
        &ctx,
        Template::from_str(template_str).unwrap(),
        expected.to_owned(),
    );

    assert_eval(TemplateExpr::from("${1 + 1 == 2}"), Value::Bool(true));
    assert_eval(TemplateExpr::from("${1 + 1 * 2 / 4}"), Value::from(1.5));
    assert_eval(TemplateExpr::from("${(1 + 1) * 2 / 4}"), Value::from(1));
    assert_eval(TemplateExpr::from("${(1 + 1 * 2) / 4}"), Value::from(0.75));
}

#[test]
fn eval_string_template_directive_escapes() {
    let tests = [
        (r#"x = "a\n%{if true}b\n%{endif}""#, "a\nb\n"),
        (r#"x = "%{if true}a\"b%{endif}""#, "a\"b"),
        (r#"x = "%{if true}a\\b%{endif}""#, "a\\b"),
        (r#"x = "%{if true}é%{endif}""#, "\u{e9}"),
        (r#"x = "%{if false}a%{else}\t%{endif}""#, "\t"),
        (r#"x = "%{for v in [1, 2]}\"${v}\"%{endfor}""#, "\"1\"\"2\""),
    ];

    for (input, expected) in tests {
        let value: Value = hcl::eval::from_str(input, &Context::new()).unwrap();
        assert_eq!(value, Value::from_iter([("x", expected)]), "{input}");
    }
}

#[test]
fn eval_indented_heredoc() {
    // The expected values were produced by Terraform.
    let tests = [
        ("x = <<-EOT\n  ${true ?\n  1 : 2}\n  EOT\n", "1\n"),
        ("x = <<-EOT\n  ${<<EOT\nfoo\nEOT\n}\n  EOT\n", "foo\n\n"),
        (
            "x = <<-EOT\n  a\n    ${<<-EOT\n    foo\n    EOT\n}\n  EOT\n",
            "a\n  foo\n\n",
        ),
        (
            "x = <<-EOT\n  a %{if true ==\n  true}yes%{endif}\n  b\n  EOT\n",
            "a yes\nb\n",
        ),
        (
            "x = <<-EOT\n  %{if !\ntrue}no%{else}\n  yes\n  %{endif}\n  EOT\n",
            "\nyes\n\n",
        ),
        (
            "x = <<-EOT\n  %{for v in [1]}\n  ${v}\n  %{endfor}\n  EOT\n",
            "\n1\n\n",
        ),
        (
            "x = <<-EOT\n  %{if true}\n  yes\n  %{else}\n  no\n  %{endif}\n  EOT\n",
            "\nyes\n\n",
        ),
        (
            "x = <<-EOT\n    %{if true}\n  yes\n  %{endif}\n  EOT\n",
            "  \nyes\n\n",
        ),
        (
            "x = <<-EOT\n  %{if true}\n${1}\n  %{endif}\n  EOT\n",
            "  \n1\n  \n",
        ),
        ("x = <<-EOT\nfoo\nEOT\n", "foo\n"),
        ("x = <<-EOT\n${1}\nEOT\n", "1\n"),
        ("x = <<-EOT\n  foo\n\n  bar\n  EOT\n", "foo\n\nbar\n"),
        (
            "x = <<-EOT\n    foo\n  \n    bar\n  EOT\n",
            "foo\n  \nbar\n",
        ),
    ];

    let failures: Vec<_> = tests
        .into_iter()
        .filter_map(|(input, expected)| {
            let value: Value = hcl::eval::from_str(input, &Context::new()).unwrap();
            let expected = hcl::value!({ x = (expected) });
            (value != expected).then(|| format!("{input:?}: expected {expected:?}, got {value:?}"))
        })
        .collect();

    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn eval_heredoc_strip_markers() {
    // Within heredocs, strip markers only strip whitespace on the line adjacent to the marker.
    // The expected values were produced by hclsyntax.
    let tests = [
        (
            "x = <<EOT\nitems:\n  %{~ for v in [\"a\", \"b\"] ~}\n    - ${v}\n  %{~ endfor ~}\nEOT\n",
            "items:\n    - a\n    - b\n",
        ),
        ("x = <<EOT\nfoo  \n%{~ if true}bar%{endif}\nEOT\n", "foobar\n"),
        (
            "x = <<EOT\nfoo\n\n  %{~ if true ~}\n\n  bar\n%{endif}\nEOT\n",
            "foo\n\n\n  bar\n\n",
        ),
        (
            "x = <<EOT\na  \r\n%{~ if true ~}\r\n b\r\n%{endif}\r\nEOT\n",
            "a b\r\n\r\n",
        ),
        ("x = <<EOT\na  ${~ \"b\" ~}  \n  c\nEOT\n", "ab  c\n"),
        (
            "x = <<EOT\nx\n  \n  \n%{~ if true ~}\n\n\ny\n%{endif}\nEOT\n",
            "x\n  \n\n\ny\n\n",
        ),
        (
            "x = <<EOT\n%{if true}\n  a  \n  %{~ if true ~}  \n  b\n%{endif}%{endif}\nEOT\n",
            "\n  a  \n  b\n\n",
        ),
        (
            "x = <<EOT\n%{if false}x%{else ~}  \n  y  \n  %{~ endif}\nEOT\n",
            "  y  \n\n",
        ),
    ];

    let failures: Vec<_> = tests
        .into_iter()
        .filter_map(|(input, expected)| {
            let value: Value = hcl::eval::from_str(input, &Context::new()).unwrap();
            let expected = hcl::value!({ x = (expected) });
            (value != expected).then(|| format!("{input:?}: expected {expected:?}, got {value:?}"))
        })
        .collect();

    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn eval_indented_heredoc_strip_markers() {
    // Strip markers are applied before the indent is stripped, and whitespace that was stripped
    // by them affects which lines are considered for the indent. The expected values were
    // produced by hclsyntax.
    let tests = [
        (
            "x = <<-EOT\n %{for v in [1]~}\n ${v}\n %{endfor}\n EOT\n",
            " 1\n\n",
        ),
        (
            "x = <<-EOT\n %{if true~}\n yes\n %{~endif}\n EOT\n",
            "  yes\n\n",
        ),
        (
            "x = <<-EOT\n items:\n %{~ for v in [\"a\", \"b\"] ~}\n - ${v}\n %{~ endfor ~}\n EOT\n",
            " items:\n - a\n - b\n",
        ),
        (
            "x = <<-EOT\n    a\n  %{~ if true ~}\n    b\n  %{~ endif ~}\n    c\n  EOT\n",
            "    a\n    b\n    c\n",
        ),
        (
            "x = <<-EOT\n\titems:\n\t%{~ for v in [\"a\", \"b\"] ~}\n\t- ${v}\n\t%{~ endfor ~}\n\tEOT\n",
            "\titems:\n\t- a\n\t- b\n",
        ),
        (
            "x = <<-EOT\r\n  a\r\n  %{~ if true ~}\r\n  b\r\n  %{~ endif ~}\r\n  EOT\r\n",
            "  a\r\n  b\r\n",
        ),
        (
            "x = <<-EOT\n\t\ta\n\t%{if true~}\n\t\tb\n\t%{endif}\n\tEOT\n",
            "\ta\n\t\tb\n\n",
        ),
        (
            "x = <<-EOT\n  %{for v in [1]~}\n  ${v}\n  %{endfor}\n  EOT\n",
            "  1\n\n",
        ),
        ("x = <<-EOT\n  a ${~ \"b\" ~}\n  c\n  EOT\n", "ab  c\n"),
        ("x = <<-EOT\n  a\n  b\n${~ \"c\"}\n  EOT\n", "a\nbc\n"),
        (
            "x = <<-EOT\n  %{if true}\n    %{if true~}\n    x\n    %{~endif}\n  %{endif}\n  EOT\n",
            "  \n        x\n\n  \n",
        ),
        (
            "x = <<-EOT\n  %{if false}\n  no\n  %{else~}\n    yes\n  %{endif}\n  EOT\n",
            "    yes\n\n",
        ),
        (
            "x = <<-EOT\n    a\n      ${~ \"b\" ~}\n    c\n  EOT\n",
            "    a\nb    c\n",
        ),
    ];

    let failures: Vec<_> = tests
        .into_iter()
        .filter_map(|(input, expected)| {
            let value: Value = hcl::eval::from_str(input, &Context::new()).unwrap();
            let expected = hcl::value!({ x = (expected) });
            (value != expected).then(|| format!("{input:?}: expected {expected:?}, got {value:?}"))
        })
        .collect();

    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn eval_string_template_strip_markers() {
    // Within quoted string templates, strip markers strip all adjacent whitespace, including
    // newlines. The expected values were produced by hclsyntax.
    let tests = [
        (
            r#"x = "items:\n  %{~ for v in ["a", "b"] ~}\n    - ${v}\n  %{~ endfor ~}\n""#,
            "items:- a- b",
        ),
        (r#"x = "a  \n\n  ${~ 1 ~}  \n\n b""#, "a1b"),
        (r#"x = "a \r\n ${~ 1 ~} \r\n b""#, "a1b"),
        (
            r#"x = "%{if true}a\n  %{~ if true ~}\n  b%{endif}%{endif}""#,
            "ab",
        ),
        (r#"x = "%{if false}x%{else ~}  \n\n y \n %{~ endif}""#, "y"),
    ];

    let failures: Vec<_> = tests
        .into_iter()
        .filter_map(|(input, expected)| {
            let value: Value = hcl::eval::from_str(input, &Context::new()).unwrap();
            let expected = hcl::value!({ x = (expected) });
            (value != expected).then(|| format!("{input:?}: expected {expected:?}, got {value:?}"))
        })
        .collect();

    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn expr_error_context() {
    let input = indoc! {r#"
        block {
            attr = cond ? "yes" : "no"
        }
    "#};

    // The `cond` variable is not defined which should forcefully fail the evaluation.
    let ctx = Context::new();

    let err = hcl::eval::from_str::<Body>(input, &ctx).unwrap_err();

    assert_eq!(
        err.to_string(),
        r#"eval error: undefined variable `cond` in expression `cond ? "yes" : "no"`"#,
    )
}

#[test]
fn eval_in_place() {
    let mut ctx = Context::new();

    let mut body = Body::builder()
        .add_block(
            Block::builder("foo")
                .add_attribute(Attribute::new("bar", FuncCall::new("baz")))
                .add_attribute(Attribute::new(
                    "qux",
                    BinaryOp::new(1, BinaryOperator::Plus, 1),
                ))
                .build(),
        )
        .add_block(
            Block::builder("bar")
                .add_attribute(Attribute::new("baz", Variable::unchecked("qux")))
                .build(),
        )
        .build();

    assert_eq!(body.evaluate_in_place(&ctx).unwrap_err().len(), 2);

    let expected = Body::builder()
        .add_block(
            Block::builder("foo")
                .add_attribute(Attribute::new("bar", FuncCall::new("baz")))
                .add_attribute(Attribute::new("qux", 2))
                .build(),
        )
        .add_block(
            Block::builder("bar")
                .add_attribute(Attribute::new("baz", Variable::unchecked("qux")))
                .build(),
        )
        .build();

    assert_eq!(body, expected);

    ctx.declare_var("qux", "quxval");
    ctx.declare_func("baz", FuncDef::builder().build(|_| Ok(Value::from("baz"))));

    assert!(body.evaluate_in_place(&ctx).is_ok());

    let expected = Body::builder()
        .add_block(
            Block::builder("foo")
                .add_attribute(Attribute::new("bar", "baz"))
                .add_attribute(Attribute::new("qux", 2))
                .build(),
        )
        .add_block(
            Block::builder("bar")
                .add_attribute(Attribute::new("baz", "quxval"))
                .build(),
        )
        .build();

    assert_eq!(body, expected);
}

#[test]
fn eval_in_place_error() {
    let mut body = Body::builder()
        .add_attribute((
            "foo",
            BinaryOp::new(1, BinaryOperator::Plus, Variable::unchecked("bar")),
        ))
        .add_attribute((
            "bar",
            Conditional::new(
                BinaryOp::new(1, BinaryOperator::Less, 2),
                FuncCall::builder("true_action").arg(1).build(),
                FuncCall::new("false_action"),
            ),
        ))
        .build();

    let ctx = Context::new();
    let err = body.evaluate_in_place(&ctx).unwrap_err();

    assert_eq!(
        err.to_string(),
        indoc! {r#"
            2 errors occurred:
            - undefined variable `bar` in expression `1 + bar`
            - undefined function `true_action` in expression `1 < 2 ? true_action(1) : false_action()`
            "#
        }
    )
}

#[test]
fn interpolation_unwrapping() {
    // unwrapping
    assert_eval(TemplateExpr::from("${null}"), Value::Null);
    assert_eval(TemplateExpr::from("${\"foo\"}"), Value::from("foo"));
    assert_eval(TemplateExpr::from("${true}"), Value::Bool(true));
    assert_eval(TemplateExpr::from("${\"${true}\"}"), Value::Bool(true));
    assert_eval(
        TemplateExpr::from("${42}"),
        Value::Number(Number::from(42u64)),
    );
    assert_eval(
        TemplateExpr::from("${1.5}"),
        Value::Number(Number::from_f64(1.5).unwrap()),
    );
    assert_eval(
        TemplateExpr::from("${[1, 2, 3]}"),
        Value::from_iter([1, 2, 3]),
    );
    assert_eval(
        TemplateExpr::from("${{ a = 1, b = 2 }}"),
        Value::from_iter([("a", 1), ("b", 2)]),
    );
    assert_eval(
        TemplateExpr::from("${1 + 1 == 2 ? 3 : 4}"),
        Value::Number(Number::from(3u64)),
    );

    let mut ctx = Context::new();
    ctx.declare_var("var", true);
    assert_eval_ctx(&ctx, TemplateExpr::from("${\"${var}\"}"), Value::Bool(true));

    // no unwrapping
    assert_eval(
        TemplateExpr::from("hello ${true}"),
        Value::from("hello true"),
    );
    assert_eval(TemplateExpr::from("${\"\"}${true}"), Value::from("true"));
    assert_eval(
        TemplateExpr::from("%{ for v in [true] }${v}%{ endfor }"),
        Value::from("true"),
    );
}

#[test]
fn eval_index_converts_key_to_collection_type() {
    use TraversalOperator::Index;

    assert_eval(
        Traversal::new(
            hcl::expression!({ "1" = "a" }),
            [Index(Expression::from(1))],
        ),
        Value::from("a"),
    );
    assert_eval(
        Traversal::new(
            hcl::expression!({ "true" = "a" }),
            [Index(Expression::from(true))],
        ),
        Value::from("a"),
    );
    assert_eval(
        Traversal::new(hcl::expression!(["a", "b"]), [Index(Expression::from("1"))]),
        Value::from("b"),
    );
}
