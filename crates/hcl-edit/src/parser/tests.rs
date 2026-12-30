use super::expr::expr;
use super::parse_complete;
use super::structure::body;
use super::template::template;
use crate::{
    expr::{BinaryOp, BinaryOperator, Expression, Parenthesis},
    Formatted, Number,
};
use indoc::indoc;
use pretty_assertions::assert_eq;
use testdata::nesting::{binary_inputs, nested_inputs, with_small_stack};

macro_rules! assert_roundtrip {
    ($input:expr, $parser:expr) => {
        let mut parsed = parse_complete($input, $parser).unwrap();
        parsed.despan($input);
        assert_eq!(&parsed.to_string(), $input);
    };
}

#[test]
fn number_expr() {
    let parsed = parse_complete("42", expr).unwrap();
    let expected = Expression::Number(Formatted::new(Number::from(42)));
    assert_eq!(parsed, expected);
}

#[test]
fn neg_number_expr() {
    let tests = [
        ("-9223372036854775808", Number::from(i64::MIN)),
        (
            "-9223372036854775809",
            Number::from_f64(-9_223_372_036_854_775_809.0).unwrap(),
        ),
        (
            "-18446744073709551615",
            Number::from_f64(-18_446_744_073_709_551_615.0).unwrap(),
        ),
        (
            "-18446744073709551616",
            Number::from_f64(-18_446_744_073_709_551_616.0).unwrap(),
        ),
        (
            "-100000000000000000000000000000",
            Number::from_f64(-1e29).unwrap(),
        ),
    ];

    for (input, expected) in tests {
        let parsed = parse_complete(input, expr).unwrap();
        let Expression::Number(num) = parsed else {
            panic!("expected number expression for `{input}`, got {parsed:?}");
        };
        assert_eq!(*num.value(), expected, "unexpected value for `{input}`");
        assert!(
            num.value().as_f64().unwrap() < 0.0,
            "`{input}` must be negative"
        );
    }
}

#[test]
fn neg_number_with_newline_within_brackets() {
    for input in ["[-\n7]", "[- # comment\n7]", "f(-\r\n7)"] {
        let parsed = parse_complete(input, expr).unwrap();
        let num = match &parsed {
            Expression::Array(array) => array.iter().next(),
            Expression::FuncCall(call) => call.args.iter().next(),
            _ => None,
        };
        assert_eq!(
            num.and_then(Expression::as_number),
            Some(&Number::from(-7)),
            "expected negative number literal for `{input:?}`, got {parsed:?}"
        );
        assert_roundtrip!(input, expr);
    }
}

#[test]
fn large_number_expr() {
    let parsed = parse_complete("18446744073709551616", expr).unwrap();
    let expected = Expression::Number(Formatted::new(
        Number::from_f64(18_446_744_073_709_551_616.0).unwrap(),
    ));
    assert_eq!(parsed, expected);
    assert!(parsed.as_number().unwrap().is_f64());
}

#[test]
fn large_number_roundtrip() {
    for input in [
        "a = 18446744073709551616\n",
        "a = -18446744073709551616\n",
        "a = 100000000000000000000000000000\n",
    ] {
        assert_roundtrip!(input, body);
    }
}

#[test]
fn binary_ops() {
    use BinaryOperator::*;

    let tests = [
        (
            "1 + 1 == 2",
            BinaryOp::new(BinaryOp::new(1, Plus, 1), Eq, 2),
        ),
        (
            "1 + 1 * 2 / 3",
            BinaryOp::new(1, Plus, BinaryOp::new(BinaryOp::new(1, Mul, 2), Div, 3)),
        ),
        (
            "(1 + 1) * 2 / 3",
            BinaryOp::new(
                BinaryOp::new(Parenthesis::new(BinaryOp::new(1, Plus, 1).into()), Mul, 2),
                Div,
                3,
            ),
        ),
        (
            "(1 + 1) * (2 / 3)",
            BinaryOp::new(
                Parenthesis::new(BinaryOp::new(1, Plus, 1).into()),
                Mul,
                Parenthesis::new(BinaryOp::new(2, Div, 3).into()),
            ),
        ),
        // Comparison operators are left-associative like all other binary operators.
        (
            "1 == 1 == true",
            BinaryOp::new(BinaryOp::new(1, Eq, 1), Eq, true),
        ),
        (
            "1 != 2 == true",
            BinaryOp::new(BinaryOp::new(1, NotEq, 2), Eq, true),
        ),
        (
            "1 < 2 < 3",
            BinaryOp::new(BinaryOp::new(1, Less, 2), Less, 3),
        ),
        (
            "1 <= 2 >= 3 > 4",
            BinaryOp::new(
                BinaryOp::new(BinaryOp::new(1, LessEq, 2), GreaterEq, 3),
                Greater,
                4,
            ),
        ),
        (
            "1 < 2 == 3 > 4",
            BinaryOp::new(BinaryOp::new(1, Less, 2), Eq, BinaryOp::new(3, Greater, 4)),
        ),
    ];

    for (given, expected) in tests {
        let parsed = parse_complete(given, expr).unwrap();
        assert_eq!(Expression::from(expected), parsed);
    }
}

#[test]
fn roundtrip_expr() {
    let inputs = [
        "_an-id3nt1fieR",
        r#""a string""#,
        r#""\\""#,
        "12e+10",
        "- 12e+10",
        "-34.0012e+10",
        "-1.0000",
        "1.0000E10",
        "42",
        "var.enabled ? 1 : 0",
        "1 == 1 == true",
        "1 < 2 < 3 != false",
        r#"["bar", ["baz"]]"#,
        "[1,]",
        r#"[format("prefix-%s", var.foo)]"#,
        r#"{"bar" = "baz","qux" = ident }"#,
        "{\"bar\" : \"baz\", \"qux\"= ident # a comment\n }",
        "{ #comment\n }",
        "{  }",
        "{ /*comment*/ }",
        "{ foo = 1, }",
        "{ foo = 1, bar = 1 }",
        "{ foo = 1 /*comment*/ }",
        "{ foo = 1 #comment\n }",
        "{ foo = 1, #comment\n bar = 1 }",
        "<<HEREDOC\nHEREDOC",
        indoc! {r"
            <<HEREDOC
            ${foo}
            %{if asdf}qux%{endif}
            heredoc
            HEREDOC"},
        r#""foo ${bar} $${baz}, %{if cond ~} qux %{~ endif}""#,
        r#""${var.l ? "us-east-1." : ""}""#,
        "element(concat(aws_kms_key.key-one.*.arn, aws_kms_key.key-two.*.arn), 0)",
        "foo::bar(baz...)",
        "foo :: bar ()",
        "foo(bar...)",
        "foo(bar,)",
        "foo( )",
        "1  +   2",
        "a /* comment */ == b",
        "(1 # comment\n + 2)",
        "[1 +\n 2]",
        "1 + 2  *  3",
        "(-\n7)",
        "[!\r\ntrue]",
        "(- # comment\n7)",
        "(- /* comment */\n7)",
        "foo(-\n bar)",
        "{for k, v in foo : k => -\n v}",
        "[for v in -\n foo : v if !\n v]",
    ];

    for input in inputs {
        assert_roundtrip!(input, expr);
    }
}

#[test]
fn roundtrip_body() {
    let mut inputs = vec![
        indoc! {r#"
            // comment
            block {
              foo = "bar"
            }

            oneline { bar="baz"} # comment

            array = [
              1, 2,
              3
            ]
        "#},
        "block { attr = 1 }\n",
        "foo = \"bar\"\nbar = 2\n",
        "foo = \"bar\"\nbar = 3",
        indoc! {r"
            indented_heredoc = <<-EOT
                ${foo}
              %{if asdf}qux%{endif}bar
                  heredoc
                EOT
        "},
        "ami = \"ami-5f6495430e7781fe5\" // Ubuntu 20.04 LTS\n",
        "ami = \"ami-5f6495430e7781fe5\" /* Ubuntu 20.04 LTS */\n",
        "a = 1 + 2 - 3 * 4 / 5 // comment\n",
        "c = 1 + 2 - 3 * 4 / 5 /* block comment */\n",
        "d = [1  +\n  2 /* comment */ * 3]\n",
        "array =   [1, 2, 3]\n",
        "block {}\n\n// trailing body comment",
    ];

    let tests = testdata::load().unwrap();
    assert!(!tests.is_empty());

    for test in &tests {
        inputs.push(&test.input);
    }

    for input in inputs {
        assert_roundtrip!(input, body);
    }
}

#[test]
fn roundtrip_template() {
    let inputs = [
        "foo $${baz} ${bar}, %{if cond ~} qux %{~ endif}",
        indoc! {r"
            Bill of materials:
            %{ for item in items ~}
            - ${item}
            %{ endfor ~}
        "},
        "literal $${escaped} ${value}",
    ];

    for input in inputs {
        assert_roundtrip!(input, template);
    }
}

#[test]
fn newlines_within_template_directives() {
    let inputs = [
        "x = \"%{if !\ntrue}a%{endif}\"\n",
        "x = \"%{if !\ntrue ~}a%{~ endif}\"\n",
        "x = \"%{if true ==\ntrue}a%{endif}\"\n",
        "x = \"%{if true ?\nfalse :\ntrue}a%{endif}\"\n",
        "x = \"%{if true &&\n false ~}a%{~ endif}\"\n",
        "x = \"%{for v in true ?\n[1] : []}${v}%{endfor}\"\n",
        "x = \"%{for k, v in {a = 1} ==\n{} ? {} : {a = 1}}${k}%{endfor}\"\n",
        "x = <<EOT\n%{if 1 <\n2}a%{endif}\nEOT\n",
        "x = <<EOT\n%{if !\ntrue}a%{endif}\nEOT\n",
        "x = <<EOT\n%{for v in true ?\n[1] : []~}\n${v}\n%{endfor}\nEOT\n",
    ];

    for input in inputs {
        assert_roundtrip!(input, body);
    }
}

#[test]
fn escape_sequences_within_string_template_directives() {
    use crate::template::{Directive, Element, Template};

    fn literals(template: &Template, out: &mut Vec<String>) {
        for element in template {
            match element {
                Element::Literal(lit) => out.push(lit.to_string()),
                Element::Interpolation(_) => {}
                Element::Directive(dir) => match dir.as_ref() {
                    Directive::If(dir) => {
                        literals(&dir.if_expr.template, out);
                        if let Some(else_expr) = &dir.else_expr {
                            literals(&else_expr.template, out);
                        }
                    }
                    Directive::For(dir) => literals(&dir.for_expr.template, out),
                },
            }
        }
    }

    let tests: [(&str, &[&str]); 7] = [
        (r#""a\n%{if true}b\n%{endif}""#, &["a\n", "b\n"]),
        (r#""%{if true}a\"b%{endif}""#, &["a\"b"]),
        (r#""%{if true}a\\b%{endif}""#, &["a\\b"]),
        (r#""%{if true}é%{endif}""#, &["\u{e9}"]),
        (r#""%{if true}a%{else}\t$${b}%{endif}""#, &["a", "\t${b}"]),
        (r#""%{for v in [1]}\n${v}\r%{endfor}""#, &["\n", "\r"]),
        (
            r#""%{if true}%{for v in [1]}\"${v}\"%{endfor}%{endif}""#,
            &["\"", "\""],
        ),
    ];

    for (input, expected) in tests {
        let Expression::StringTemplate(template) = parse_complete(input, expr).unwrap() else {
            panic!("expected string template for `{input}`");
        };
        let mut actual = Vec::new();
        literals(&Template::from(template), &mut actual);
        assert_eq!(actual, expected, "unexpected literals for `{input}`");

        assert_roundtrip!(input, expr);
    }

    // Unescaped quotes still terminate the string template, also within directives.
    assert!(parse_complete(r#""%{if true}a"b%{endif}""#, expr).is_err());
}

#[test]
fn indented_heredoc_roundtrip() {
    let inputs = [
        // Newlines within expressions.
        "x = <<-EOT\n  ${true ?\n  1 : 2}\n  EOT\n",
        "x = <<-EOT\n  ${true ?\n1 : 2}\n  EOT\n",
        "x = <<-EOT\n  ${<<EOT\nfoo\nEOT\n}\n  EOT\n",
        "x = <<-EOT\n  a\n    ${<<-EOT\n    foo\n    EOT\n}\n  EOT\n",
        "x = <<-EOT\n  a %{if true ==\n  true}yes%{endif}\n  b\n  EOT\n",
        // Directive bodies.
        "x = <<-EOT\n  %{for v in [1]}\n  ${v}\n  %{endfor}\n  EOT\n",
        "x = <<-EOT\n  %{for v in [1]~}\n  ${v}\n  %{endfor}\n  EOT\n",
        "x = <<-EOT\n  %{if true}\n  yes\n  %{else}\n  no\n  %{endif}\n  EOT\n",
        "x = <<-EOT\n    %{if true}\n  yes\n  %{endif}\n  EOT\n",
        // Nothing to strip.
        "x = <<-EOT\nfoo\nEOT\n",
        "x = <<-EOT\n${1}\nEOT\n",
        "x = <<-EOT\n  %{if true}\n${1}\n  %{endif}\n  EOT\n",
        // Empty and whitespace-only lines.
        "x = <<-EOT\n  foo\n\n  bar\n  EOT\n",
        "x = <<-EOT\n    foo\n  \n    bar\n  EOT\n",
        // Indented with tabs.
        "x = <<-EOT\n\t\tfoo\n\t\t  bar\n\tEOT\n",
        "x = <<-EOT\n\t${1}\n\t%{if true}\n\t\tyes\n\t%{endif}\n\tEOT\n",
        // Strip markers.
        "x = <<-EOT\n %{for v in [1]~}\n ${v}\n %{endfor}\n EOT\n",
        "x = <<-EOT\n %{if true~}\n yes\n %{~endif}\n EOT\n",
        "x = <<-EOT\n items:\n %{~ for v in [\"a\", \"b\"] ~}\n - ${v}\n %{~ endfor ~}\n EOT\n",
        "x = <<-EOT\n    a\n  %{~ if true ~}\n    b\n  %{~ endif ~}\n    c\n  EOT\n",
        "x = <<-EOT\r\n  a\r\n  %{~ if true ~}\r\n  b\r\n  %{~ endif ~}\r\n  EOT\n",
        "x = <<-EOT\n\t\ta\n\t%{if true~}\n\t\tb\n\t%{endif}\n\tEOT\n",
        "x = <<-EOT\n  a ${~ \"b\" ~}\n  c\n  EOT\n",
        "x = <<-EOT\n  a\n  b\n${~ \"c\"}\n  EOT\n",
        "x = <<-EOT\n  %{if true}\n    %{if true~}\n    x\n    %{~endif}\n  %{endif}\n  EOT\n",
        "x = <<-EOT\n  %{if false}\n  no\n  %{else~}\n    yes\n  %{endif}\n  EOT\n",
        "x = <<-EOT\n    a\n      ${~ \"b\" ~}\n    c\n  EOT\n",
    ];

    for input in inputs {
        assert_roundtrip!(input, body);
    }
}

#[test]
fn indented_heredoc_without_indent() {
    for input in ["<<-EOT\nfoo\nEOT", "<<-EOT\n${foo}\nEOT"] {
        let parsed = parse_complete(input, expr).unwrap();
        let Expression::HeredocTemplate(heredoc) = parsed else {
            panic!("expected heredoc for `{input:?}`, got {parsed:?}");
        };
        assert_eq!(
            heredoc.indent(),
            Some(0),
            "unexpected indent for `{input:?}`"
        );
    }
}

#[test]
fn heredoc_prefix_delimiter() {
    // Empty heredoc (non-indented) followed by heredoc with prefix-sharing delimiter.
    let input = "a = <<EOF\nEOF\nb = <<EOFTF\ncontent\nEOFTF\n";
    assert_roundtrip!(input, body);

    // Non-empty indented heredoc followed by heredoc with prefix-sharing delimiter.
    let input = indoc! {r#"
        a = <<-EOF
          hello
          EOF
        b = <<-EOFTF
          world
          EOFTF
    "#};
    assert_roundtrip!(input, body);

    // Non-empty non-indented heredoc followed by heredoc with prefix-sharing delimiter.
    let input = "a = <<EOF\nhello\nEOF\nb = <<EOFTF\nworld\nEOFTF\n";
    assert_roundtrip!(input, body);

    // Empty indented heredoc followed by prefix-sharing delimiter parses successfully.
    let input = "a = <<-EOF\nEOF\nb = <<-EOFTF\ncontent\nEOFTF\n";
    parse_complete(input, body).expect("should parse empty <<-EOF followed by <<-EOFTF");
}

#[test]
fn heredoc_not_closed_by_delimiter_prefix_lines() {
    // Lines that merely start with the delimiter (followed by non-space
    // content) are heredoc content, not the closing delimiter. Only a line
    // consisting of the delimiter alone (plus surrounding spaces) closes
    // the heredoc (issue #609).
    for false_close in ["A /*", "A # comment", "A }", "A,", "A.b"] {
        let input = format!("x = <<A\nfoo\n{false_close}\nA\nb = 1\n# */\n");
        let parsed = parse_complete(&input, body).unwrap();
        assert!(
            parsed.get_attribute("x").is_some(),
            "attribute `x` missing for `{input:?}`"
        );
        assert!(
            parsed.get_attribute("b").is_some(),
            "attribute `b` must survive the heredoc for `{input:?}`"
        );
        assert_roundtrip!(&input, body);
    }
}

#[test]
fn heredoc_closed_by_delimiter_line_only() {
    let inputs = [
        // Delimiter alone on its own line.
        "x = <<A\nfoo\nA\nb = 1\n",
        // Trailing spaces after the delimiter.
        "x = <<A\nfoo\nA   \nb = 1\n",
        // A tab after the delimiter.
        "x = <<A\nfoo\nA\t\nb = 1\n",
        // Leading and trailing spaces with an indented heredoc.
        "x = <<-A\n  foo\n  A  \nb = 1\n",
        // A tab after the delimiter with an indented heredoc.
        "x = <<-A\n  foo\n  A\t\nb = 1\n",
        // Empty heredoc.
        "x = <<A\nA\nb = 1\n",
        // Several heredocs in a row.
        "a = <<A\nfoo\nA\nb = <<B\nbar\nB\nc = 1\n",
        // Delimiter not at the start of a line is content.
        "x = <<A\nfoo A /*\nA\nb = 1\n",
        // CRLF line endings, with a false-close line as content.
        "x = <<A\r\nfoo\r\nA /*\r\nA\nb = 1\n",
        // CRLF with trailing spaces after the closing delimiter.
        "x = <<A\r\nfoo\r\nA  \nb = 1\n",
    ];

    for input in inputs {
        assert_roundtrip!(input, body);
    }

    // A CRLF closing line ending parses as well. Its rendering is not
    // byte-identical upstream, so there is no roundtrip assertion for it.
    let parsed = parse_complete("x = <<A\r\nfoo\r\nA\r\nb = 1\r\n", body).unwrap();
    assert!(parsed.get_attribute("x").is_some());
    assert!(parsed.get_attribute("b").is_some());
}

#[test]
fn heredoc_delimiter_at_eof() {
    // A closing delimiter at the very end of input (without a trailing
    // newline) remains accepted for backwards compatibility.
    for input in ["x = <<A\nfoo\nA", "x = <<A\nfoo\nA   "] {
        let parsed = parse_complete(input, body).unwrap();
        assert!(
            parsed.get_attribute("x").is_some(),
            "attribute `x` missing for `{input:?}`"
        );
        assert_roundtrip!(input, body);
    }
}

#[test]
fn invalid_exprs() {
    let inputs = [
        "{ , }",
        "[ , ]",
        "{ foo = 1 bar = 1 }",
        "foo(...)",
        "foo(,)",
    ];

    for input in inputs {
        assert!(
            parse_complete(input, expr).is_err(),
            "expected expression to be invalid: `{input}`",
        );
    }
}

#[test]
fn valid_escape_sequences() {
    let tests = [
        (r#""a\nb""#, "a\nb"),
        (r#""a\rb""#, "a\rb"),
        (r#""a\tb""#, "a\tb"),
        (r#""a\\b""#, "a\\b"),
        (r#""a\"b""#, "a\"b"),
        (r#""a\u2665b""#, "a\u{2665}b"),
        (r#""a\U0001f600b""#, "a\u{1f600}b"),
    ];

    for (input, expected) in tests {
        let parsed = parse_complete(input, expr).unwrap();
        assert_eq!(parsed.as_str(), Some(expected), "input: `{input}`");
    }
}

#[test]
fn invalid_escape_sequences() {
    // An invalid escape selector must raise a parse error rather than silently
    // dropping the escaped character. The leading-literal cases regress the
    // variant where the invalid escape reaches the string-building loop.
    let inputs = [
        r#""\q""#,
        r#""pre\qpost""#,
        r#""z\ay""#,
        r#""\x41""#,
        r#""\0""#,
        r#""\v""#,
        r#""\'""#,
        r#""\e""#,
        // JSON-only escapes which are not part of the HCL spec.
        r#""\b""#,
        r#""\f""#,
        r#""\/""#,
        r#""pre\bpost""#,
    ];

    for input in inputs {
        assert!(
            parse_complete(input, expr).is_err(),
            "expected invalid escape sequence to be rejected: `{input}`",
        );
    }
}

fn assert_nesting_error(name: &str, err: &crate::parser::Error) {
    assert_eq!(
        err.message(),
        "invalid nesting depth; expected at most 64 nested levels",
        "unexpected error for {name}"
    );
}

fn assert_operator_depth_error(name: &str, err: &crate::parser::Error) {
    assert_eq!(
        err.message(),
        "invalid binary operation; expected at most 128 chained binary operators",
        "unexpected error for {name}"
    );
}

#[test]
fn max_nesting_depth() {
    with_small_stack(|| {
        for (name, _) in nested_inputs(0) {
            // Find the deepest nesting that is accepted and make sure that handling it does not
            // overflow the stack.
            let mut depth = 0;

            loop {
                let (_, input) = nested_inputs(depth + 1)
                    .into_iter()
                    .find(|(n, _)| *n == name)
                    .unwrap();

                match crate::parser::parse_body(&input) {
                    Ok(body) => {
                        assert_eq!(body.to_string(), input, "roundtrip failed for {name}");
                        drop(body.clone());
                        depth += 1;
                    }
                    Err(err) => {
                        assert_nesting_error(name, &err);
                        break;
                    }
                }
            }

            assert!(
                depth >= 60,
                "expected at least 60 nesting levels for {name}, got {depth}"
            );
        }
    });
}

#[test]
fn max_operator_depth() {
    with_small_stack(|| {
        for (name, _) in binary_inputs(0) {
            // Find the deepest operator chain that is accepted and make sure that handling it
            // does not overflow the stack.
            let mut depth = 0;

            loop {
                let (_, input) = binary_inputs(depth + 1)
                    .into_iter()
                    .find(|(n, _)| *n == name)
                    .unwrap();

                match crate::parser::parse_body(&input) {
                    Ok(body) => {
                        assert_eq!(body.to_string(), input, "roundtrip failed for {name}");
                        drop(body.clone());
                        depth += 1;
                    }
                    Err(err) => {
                        assert_operator_depth_error(name, &err);
                        break;
                    }
                }
            }

            assert_eq!(depth, 128, "unexpected max operator depth for {name}");
        }
    });
}

#[test]
fn deeply_nested_input_is_rejected() {
    with_small_stack(|| {
        for (name, input) in nested_inputs(100_000) {
            let err = crate::parser::parse_body(&input).unwrap_err();
            assert_nesting_error(name, &err);
        }

        for (name, input) in binary_inputs(100_000) {
            let err = crate::parser::parse_body(&input).unwrap_err();
            assert_operator_depth_error(name, &err);
        }
    });
}

#[test]
fn nesting_depth_is_restored_after_nested_parsers() {
    // Many sibling expressions each nested close to the limit must not accumulate depth.
    let item = format!("{}1{}", "[".repeat(50), "]".repeat(50));
    let input = format!(
        "x = [{}]\ny = 1{}\na {{\n  b = {}\n}}\n",
        vec![item.as_str(); 200].join(", "),
        " + 1".repeat(50),
        item
    );
    assert!(crate::parser::parse_body(&input).is_ok());
}

#[test]
fn operator_depth_of_siblings_does_not_add_up() {
    // Sibling expressions with long operator chains each stay within the limit, so they must be
    // accepted. Only operators on the same path through the expression tree add up.
    let chain = format!("1{}", " + 1".repeat(100));
    let input = format!(
        "a = [{chain}, {chain}]\n\
         b = {{ x = {chain}, y = {chain} }}\n\
         c = f({chain}, {chain})\n\
         d = {chain} == 1 ? {chain} : {chain}\n\
         e = \"${{{chain}}}${{{chain}}}\"\n\
         f = a[{chain}][{chain}]\n"
    );
    assert!(crate::parser::parse_body(&input).is_ok());
}

#[test]
fn invalid_nested_operands_are_not_reparsed() {
    // Each pattern nests an operand whose parsing fails. The parser must not parse a failed
    // operand a second time, otherwise the parse time doubles with every nesting level.
    let patterns = [
        "a+b+f[",
        "a+b+(",
        "a+b+{",
        "a==b==c[",
        "a+b.c+d[",
        "a+b+\"${",
        "\"${a+b+c[",
        "-b.c[",
        "!b.c[",
        "a+-b.c[",
        "a?b:-c.d[",
    ];

    let inputs: Vec<_> = patterns
        .iter()
        .flat_map(|pattern| {
            let nested = pattern.repeat(32);
            [format!("x = {nested}\n"), format!("x = {nested}")]
        })
        .collect();

    let (tx, rx) = std::sync::mpsc::channel();

    std::thread::spawn(move || {
        for input in inputs {
            let start = std::time::Instant::now();
            let result = crate::parser::parse_body(&input);
            tx.send((input, result.is_err(), start.elapsed())).unwrap();
        }
    });

    for _ in 0..patterns.len() * 2 {
        let (input, is_err, elapsed) = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("parsing did not finish in time");
        assert!(is_err, "expected `{input}` to be invalid");
        assert!(
            elapsed < std::time::Duration::from_secs(1),
            "parsing `{input}` took {elapsed:?}"
        );
    }
}

#[test]
fn templates_without_nested_elements_at_max_nesting_depth() {
    // Templates which only contain literals do not take a nesting level, so they must be accepted
    // at the maximum nesting depth. Every template ends with an attempt to parse a directive,
    // which must not count as nesting.
    with_small_stack(|| {
        let templates = [
            "\"foo\"",
            "\"foo\\nbar\"",
            "<<EOT\nfoo\nEOT\n",
            "<<-EOT\n  foo\n  EOT\n",
            "<<EOT\nEOT\n",
        ];

        for template in templates {
            let input = format!("x = {}{template}{}", "[".repeat(64), "]".repeat(64));
            let body = crate::parser::parse_body(&input).unwrap_or_else(|err| {
                panic!("expected `{template}` to be accepted at max nesting depth: {err}")
            });
            assert_eq!(body.to_string(), input);
        }
    });
}
