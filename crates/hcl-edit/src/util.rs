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
