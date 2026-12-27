use super::*;

/// The kind of template being evaluated, which controls how strip markers strip whitespace from
/// adjacent string literals.
#[derive(Debug, Clone, Copy)]
pub(super) enum TemplateKind {
    /// A quoted string template. Strip markers strip all adjacent whitespace.
    Quoted,
    /// A heredoc template. Strip markers only strip whitespace on the adjacent line, including its
    /// line break.
    Heredoc,
}

pub(super) fn evaluate_template(
    result: &mut String,
    template: &Template,
    ctx: &Context,
    kind: TemplateKind,
    prev_strip: Strip,
    next_strip: Strip,
) -> EvalResult<()> {
    let elems = template.elements();
    let len = elems.len();

    for (index, elem) in elems.iter().enumerate() {
        let (prev, next) = if index == 0 && len == 1 {
            (prev_strip, next_strip)
        } else if index == 0 {
            (prev_strip, elems[index + 1].strip())
        } else if index == len - 1 {
            (elems[index - 1].strip(), next_strip)
        } else {
            (elems[index - 1].strip(), elems[index + 1].strip())
        };

        evaluate_element(result, elem, ctx, kind, prev, next)?;
    }

    Ok(())
}

fn evaluate_element(
    result: &mut String,
    element: &Element,
    ctx: &Context,
    kind: TemplateKind,
    prev_strip: Strip,
    next_strip: Strip,
) -> EvalResult<()> {
    match element {
        Element::Literal(literal) => {
            result.push_str(strip_literal(literal, kind, prev_strip, next_strip));
            Ok(())
        }
        Element::Interpolation(interp) => evaluate_interpolation(result, interp, ctx),
        Element::Directive(dir) => evaluate_directive(result, dir, ctx, kind),
    }
}

// Strips whitespace off of a literal which is adjacent to strip markers, like hclsyntax does.
//
// hclsyntax scans heredocs line by line, so that strip markers only affect the whitespace on the
// adjacent line, including its line break. Quoted string templates are scanned as a whole, so
// strip markers strip all adjacent whitespace.
fn strip_literal(
    mut literal: &str,
    kind: TemplateKind,
    prev_strip: Strip,
    next_strip: Strip,
) -> &str {
    if prev_strip.strip_end() {
        let start = literal.len() - literal.trim_start().len();

        let start = match kind {
            TemplateKind::Quoted => start,
            TemplateKind::Heredoc => {
                let first_line_end = literal.find('\n').map_or(literal.len(), |pos| pos + 1);
                start.min(first_line_end)
            }
        };

        literal = &literal[start..];
    }

    if next_strip.strip_start() {
        let end = literal.trim_end().len();

        let end = match kind {
            TemplateKind::Quoted => end,
            TemplateKind::Heredoc => {
                let without_line_ending = literal.strip_suffix('\n').unwrap_or(literal);
                let last_line_start = without_line_ending.rfind('\n').map_or(0, |pos| pos + 1);
                end.max(last_line_start)
            }
        };

        literal = &literal[..end];
    }

    literal
}

fn evaluate_interpolation(
    result: &mut String,
    interp: &Interpolation,
    ctx: &Context,
) -> EvalResult<()> {
    let string = match interp.expr.evaluate(ctx)? {
        Value::String(string) => string,
        other => other.to_string(),
    };

    result.push_str(&string);
    Ok(())
}

fn evaluate_directive(
    result: &mut String,
    dir: &Directive,
    ctx: &Context,
    kind: TemplateKind,
) -> EvalResult<()> {
    match dir {
        Directive::If(dir) => evaluate_if_directive(result, dir, ctx, kind),
        Directive::For(dir) => evaluate_for_directive(result, dir, ctx, kind),
    }
}

fn evaluate_if_directive(
    result: &mut String,
    dir: &IfDirective,
    ctx: &Context,
    kind: TemplateKind,
) -> EvalResult<()> {
    if expr::evaluate_bool(&dir.cond_expr, ctx)? {
        let next_strip = if dir.false_template.is_some() {
            dir.else_strip
        } else {
            dir.endif_strip
        };
        evaluate_template(
            result,
            &dir.true_template,
            ctx,
            kind,
            dir.if_strip,
            next_strip,
        )?;
    } else if let Some(false_template) = &dir.false_template {
        evaluate_template(
            result,
            false_template,
            ctx,
            kind,
            dir.else_strip,
            dir.endif_strip,
        )?;
    }

    Ok(())
}

fn evaluate_for_directive(
    result: &mut String,
    dir: &ForDirective,
    ctx: &Context,
    kind: TemplateKind,
) -> EvalResult<()> {
    let collection = expr::Collection::from_for_directive(dir, ctx)?;

    for ctx in collection {
        evaluate_template(
            result,
            &dir.template,
            &ctx?,
            kind,
            dir.for_strip,
            dir.endfor_strip,
        )?;
    }

    Ok(())
}
