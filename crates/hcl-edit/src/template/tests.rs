use super::*;
use pretty_assertions::assert_eq;

#[test]
fn dedent_template() {
    let tests = [
        ("${foo}\n  bar\n", "${foo}\n  bar\n"),
        ("  ${foo}\n  ${bar}\n    ${baz}", "${foo}\n${bar}\n  ${baz}"),
        ("  ${foo}\n", "${foo}\n"),
        ("  foo\n${bar}\n    baz\n", "  foo\n${bar}\n    baz\n"),
        ("  foo${bar}\n    baz", "foo${bar}\n  baz"),
        ("  foo\n    bar\n      baz", "foo\n  bar\n    baz"),
    ];

    for (input, expected) in tests {
        let mut template: Template = input.parse().unwrap();
        template.dedent();

        assert_eq!(
            template.to_string(),
            expected,
            "unexpected dedent result for input `{input}`",
        );
    }
}

#[test]
fn dedent_template_with_strip_markers() {
    // Like hclsyntax, the indent is determined as if strip markers were applied already.
    let tests = [
        // Whitespace stripped by a strip marker counts as a line without indent.
        (
            "  items:\n  %{~ for v in x ~}\n  - ${v}\n  %{~ endfor ~}\n",
            "  items:\n  %{~ for v in x ~}\n  - ${v}\n  %{~ endfor ~}\n",
            0,
        ),
        (
            "    a\n      ${~ b ~}\n    c\n",
            "    a\n      ${~ b ~}\n    c\n",
            0,
        ),
        // A line following a line break that is stripped does not start a line.
        ("  a ${~ b ~}\n  c\n", "a ${~ b ~}\n  c\n", 2),
        (
            "  %{for v in x~}\n  ${v}\n  %{endfor}\n",
            "%{for v in x~}\n  ${v}\n%{endfor}\n",
            2,
        ),
        (
            "\t\ta\n\t%{if true~}\n\t\tb\n\t%{endif}\n",
            "\ta\n%{if true~}\n\t\tb\n%{endif}\n",
            1,
        ),
        // A marker stripping a preceding line break does not start a line.
        ("  a\n  b\n${~ c}\n", "a\nb\n${~ c}\n", 2),
    ];

    for (input, expected, expected_indent) in tests {
        let mut template: Template = input.parse().unwrap();
        let (indent, _) = template.dedent();

        assert_eq!(
            template.to_string(),
            expected,
            "unexpected dedent result for input `{input}`",
        );
        assert_eq!(
            indent, expected_indent,
            "unexpected indent for input `{input}`"
        );
    }
}
