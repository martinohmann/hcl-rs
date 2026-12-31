mod expr;
mod structure;
mod template;

use crate::util::LineStartTracker;
use crate::{Decorate, Decorated, Formatted, Ident, Number};
use hcl_primitives::template::{escape_markers, Strip};
use std::fmt::{self, Write};

pub(crate) const NO_DECOR: (&str, &str) = ("", "");
const LEADING_SPACE_DECOR: (&str, &str) = (" ", "");
const TRAILING_SPACE_DECOR: (&str, &str) = ("", " ");
const BOTH_SPACE_DECOR: (&str, &str) = (" ", " ");

pub(crate) trait EncodeDecorated {
    fn encode_decorated(&self, buf: &mut EncodeState, default_decor: (&str, &str)) -> fmt::Result;
}

pub(crate) trait Encode {
    fn encode(&self, buf: &mut EncodeState) -> fmt::Result;
}

pub(crate) struct EncodeState<'a> {
    buf: &'a mut dyn fmt::Write,
    escape: bool,
    indent: Option<(usize, char)>,
    line_starts: LineStartTracker,
}

impl<'a> EncodeState<'a> {
    pub fn new(buf: &'a mut dyn fmt::Write) -> EncodeState<'a> {
        EncodeState {
            buf,
            escape: false,
            indent: None,
            line_starts: LineStartTracker::new(),
        }
    }

    /// Calls `f` with the template indent set to `indent`.
    ///
    /// The indent is applied by [`EncodeState::write_template_literal`] and
    /// [`EncodeState::start_template_marker`].
    pub fn indented<F>(&mut self, indent: usize, indent_char: char, f: F) -> fmt::Result
    where
        F: FnOnce(&mut EncodeState) -> fmt::Result,
    {
        self.with_indent(Some((indent, indent_char)), f)
    }

    /// Calls `f` with the template indent unset. Used for the content of template markers, which
    /// is never indented.
    pub fn unindented<F>(&mut self, f: F) -> fmt::Result
    where
        F: FnOnce(&mut EncodeState) -> fmt::Result,
    {
        self.with_indent(None, f)
    }

    fn with_indent<F>(&mut self, indent: Option<(usize, char)>, f: F) -> fmt::Result
    where
        F: FnOnce(&mut EncodeState) -> fmt::Result,
    {
        let indent = std::mem::replace(&mut self.indent, indent);
        let line_starts = std::mem::replace(&mut self.line_starts, LineStartTracker::new());
        let result = f(self);
        self.indent = indent;
        self.line_starts = line_starts;
        result
    }

    fn write_indent(&mut self, indent: usize, indent_char: char) -> fmt::Result {
        (0..indent).try_for_each(|_| self.buf.write_char(indent_char))
    }

    /// Writes a template string literal, indenting every line which is not blank.
    pub fn write_template_literal(&mut self, s: &str) -> fmt::Result {
        let Some((indent, indent_char)) = self.indent else {
            return self.buf.write_str(s);
        };

        for line in s.split_inclusive('\n') {
            if self.line_starts.literal_line(line) {
                self.write_indent(indent, indent_char)?;
            }

            self.buf.write_str(line)?;
        }

        Ok(())
    }

    /// Indents an interpolation or directive marker if it starts a line.
    pub fn start_template_marker(&mut self, strip: Strip) -> fmt::Result {
        let line_start = self.line_starts.marker_start(strip);

        if let Some((indent, indent_char)) = self.indent {
            if line_start {
                self.write_indent(indent, indent_char)?;
            }
        }

        Ok(())
    }

    /// Tracks the end of an interpolation or directive marker.
    pub fn end_template_marker(&mut self, strip: Strip) {
        self.line_starts.marker_end(strip);
    }

    pub fn escaped<F>(&mut self, f: F) -> fmt::Result
    where
        F: FnOnce(&mut EncodeState) -> fmt::Result,
    {
        // Restore the previous value as quoted templates can be nested.
        let escape = std::mem::replace(&mut self.escape, true);
        let result = f(self);
        self.escape = escape;
        result
    }

    pub fn escape(&self) -> bool {
        self.escape
    }
}

impl fmt::Write for EncodeState<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.buf.write_str(s)
    }
}

impl<T> EncodeDecorated for T
where
    T: Decorate + Encode,
{
    fn encode_decorated(&self, buf: &mut EncodeState, default_decor: (&str, &str)) -> fmt::Result {
        encode_decorated(self, buf, default_decor, |buf| self.encode(buf))
    }
}

impl<T> Encode for Decorated<T>
where
    T: Encode,
{
    fn encode(&self, buf: &mut EncodeState) -> fmt::Result {
        (**self).encode(buf)
    }
}

impl<T> Encode for Formatted<T>
where
    T: Encode + ToString,
{
    fn encode(&self, buf: &mut EncodeState) -> fmt::Result {
        if let Some(repr) = self.as_repr() {
            repr.encode_with_default(buf, "")
        } else {
            (**self).encode(buf)
        }
    }
}

impl Encode for bool {
    fn encode(&self, buf: &mut EncodeState) -> fmt::Result {
        write!(buf, "{self}")
    }
}

impl Encode for u64 {
    fn encode(&self, buf: &mut EncodeState) -> fmt::Result {
        write!(buf, "{self}")
    }
}

impl Encode for Number {
    fn encode(&self, buf: &mut EncodeState) -> fmt::Result {
        write!(buf, "{self}")
    }
}

impl Encode for Ident {
    fn encode(&self, buf: &mut EncodeState) -> fmt::Result {
        buf.write_str(self.as_str())
    }
}

fn encode_decorated<T, F>(
    item: &T,
    buf: &mut EncodeState,
    default_decor: (&str, &str),
    f: F,
) -> fmt::Result
where
    T: ?Sized + Decorate,
    F: FnOnce(&mut EncodeState) -> fmt::Result,
{
    let decor = item.decor();
    decor.encode_prefix(buf, default_decor.0)?;
    f(buf)?;
    decor.encode_suffix(buf, default_decor.1)
}

fn encode_quoted_string(buf: &mut dyn fmt::Write, value: &str) -> fmt::Result {
    buf.write_char('"')?;
    let value = escape_markers(value);
    encode_escaped(buf, &value)?;
    buf.write_char('"')
}

fn encode_escaped(buf: &mut dyn fmt::Write, value: &str) -> fmt::Result {
    for ch in value.chars() {
        match ch {
            '\u{9}' => buf.write_str("\\t")?,
            '\u{a}' => buf.write_str("\\n")?,
            '\u{d}' => buf.write_str("\\r")?,
            '\u{22}' => buf.write_str("\\\"")?,
            '\u{5c}' => buf.write_str("\\\\")?,
            c if c <= '\u{1f}' || c == '\u{7f}' => {
                write!(buf, "\\u{:04x}", ch as u32)?;
            }
            ch => buf.write_char(ch)?,
        }
    }

    Ok(())
}
