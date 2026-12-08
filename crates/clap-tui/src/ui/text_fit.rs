use ratatui::style::Style;
use ratatui::text::Span;

/// Fit `text` into `width` terminal cells, replacing the cut-off tail with `…`
/// so clipped labels read as shortened rather than broken. Text is cut between
/// grapheme clusters, so emoji sequences and combining marks stay whole.
pub(crate) fn ellipsize(text: &str, width: u16) -> String {
    let width = usize::from(width);
    if Span::raw(text).width() <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let mut fitted = String::new();
    let mut used = 0;
    for (symbol, cells) in graphemes(text) {
        if used + cells > width - 1 {
            break;
        }
        fitted.push_str(&symbol);
        used += cells;
    }
    let trimmed = fitted.trim_end().len();
    fitted.truncate(trimmed);
    fitted.push('…');
    fitted
}

/// Fit `text` into `width` cells by keeping its end and marking the dropped
/// start with `…`, for single-line inputs where the newest text matters most.
pub(crate) fn ellipsize_start(text: &str, width: u16) -> String {
    let width = usize::from(width);
    if Span::raw(text).width() <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let mut kept = Vec::new();
    let mut used = 0;
    for (symbol, cells) in graphemes(text).into_iter().rev() {
        if used + cells > width - 1 {
            break;
        }
        kept.push(symbol);
        used += cells;
    }
    kept.reverse();
    format!("…{}", kept.concat())
}

/// Grapheme clusters of `text` with the cells each one occupies.
fn graphemes(text: &str) -> Vec<(String, usize)> {
    Span::raw(text)
        .styled_graphemes(Style::default())
        .map(|grapheme| {
            let cells = Span::raw(grapheme.symbol).width();
            (grapheme.symbol.to_string(), cells)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{ellipsize, ellipsize_start};

    #[test]
    fn short_text_is_unchanged() {
        assert_eq!(ellipsize("deploy", 10), "deploy");
        assert_eq!(ellipsize("deploy", 6), "deploy");
        assert_eq!(ellipsize_start("deploy", 6), "deploy");
    }

    #[test]
    fn long_text_ends_in_an_ellipsis_within_the_width() {
        assert_eq!(
            ellipsize("Build the application bundle", 12),
            "Build the a…"
        );
        assert_eq!(ellipsize("Build the application bundle", 11), "Build the…");
        assert_eq!(ellipsize("abcdef", 4), "abc…");
        assert_eq!(ellipsize("abcdef", 1), "…");
        assert_eq!(ellipsize("abcdef", 0), "");
    }

    #[test]
    fn wide_characters_are_counted_by_cell_width() {
        assert_eq!(ellipsize("界界界界", 5), "界界…");
        assert_eq!(ellipsize_start("界界界界", 5), "…界界");
    }

    #[test]
    fn grapheme_clusters_are_never_split() {
        let family = "👩\u{200d}💻";
        let text = format!("a{family}{family}{family}");
        assert_eq!(ellipsize(&text, 4), format!("a{family}…"));
        let decomposed = "e\u{301}e\u{301}e\u{301}e\u{301}";
        assert_eq!(ellipsize(decomposed, 3), "e\u{301}e\u{301}…");
    }

    #[test]
    fn start_ellipsis_keeps_the_end_of_the_text() {
        assert_eq!(ellipsize_start("deploy-production", 8), "…duction");
        assert_eq!(ellipsize_start("abcdef", 1), "…");
        assert_eq!(ellipsize_start("abcdef", 0), "");
    }
}
