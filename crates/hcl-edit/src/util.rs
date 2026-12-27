use hcl_primitives::template::Strip;

/// Returns `true` if `line` only consists of whitespace and ends with a newline.
///
/// Such lines are ignored when the indent of a heredoc template is stripped or restored.
pub(crate) fn is_blank_line(line: &str) -> bool {
    line.ends_with('\n') && line.chars().all(char::is_whitespace)
}

/// Returns the number of leading whitespace characters in `line`.
pub(crate) fn leading_whitespace(line: &str) -> usize {
    line.chars().take_while(|ch| ch.is_whitespace()).count()
}

/// Tracks which lines of a heredoc template start with a string literal, so that their indent can
/// be stripped or restored.
///
/// Like hclsyntax, this takes strip markers into account: a line following a line break that is
/// stripped by a preceding strip marker does not start a line, and neither does a marker which
/// strips the line break of an immediately preceding string literal.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LineStartTracker {
    line_start: bool,
    after_literal: bool,
    strip_next: bool,
}

impl LineStartTracker {
    pub(crate) fn new() -> LineStartTracker {
        LineStartTracker {
            line_start: true,
            after_literal: false,
            strip_next: false,
        }
    }

    /// Tracks the next line of a string literal, as produced by `str::split_inclusive('\n')`.
    ///
    /// Returns `true` if the line starts a line and is not blank, i.e. if its indent is stripped
    /// or restored.
    pub(crate) fn literal_line(&mut self, line: &str) -> bool {
        let indented = self.line_start && !is_blank_line(line);

        let line = if std::mem::take(&mut self.strip_next) {
            line.trim_start()
        } else {
            line
        };

        self.line_start = line.ends_with('\n');
        self.after_literal = true;
        indented
    }

    /// Tracks the start of an interpolation or directive marker.
    ///
    /// Returns `true` if the marker starts a line.
    pub(crate) fn marker_start(&mut self, strip: Strip) -> bool {
        let line_start = self.line_start && !(strip.strip_start() && self.after_literal);
        self.line_start = false;
        self.after_literal = false;
        self.strip_next = false;
        line_start
    }

    /// Tracks the end of an interpolation or directive marker.
    pub(crate) fn marker_end(&mut self, strip: Strip) {
        self.strip_next = strip.strip_end();
    }
}
