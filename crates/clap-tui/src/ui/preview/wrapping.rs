use super::command_preview_line;
use crate::argv_serializer::RenderedCommand;
use crate::config::TuiConfig;
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};

// Control pictures keep embedded newlines/tabs visible without changing the
// serialized command used for copying or execution. Wrap complete styled runs,
// allocating per run/line rather than per grapheme. Each argv token is its own
// span, so a token that fits on a fresh line moves there whole instead of being
// split mid-flag; only tokens wider than the line are broken. A separator that
// sits where a line breaks is dropped, so no line ends in a blank and
// continuation lines start on a token.
pub(super) fn wrapped_preview(
    config: &TuiConfig,
    command: Option<&RenderedCommand>,
    hovered: bool,
    width: u16,
) -> Text<'static> {
    if width == 0 {
        return Text::default();
    }
    let source = command_preview_line(config, command, hovered);
    let visible_spans = source
        .spans
        .iter()
        .map(|span| Span::styled(control_pictures(&span.content), span.style))
        .collect::<Vec<_>>();
    let width = usize::from(width);
    let mut lines = Vec::new();
    let mut spans = Vec::new();
    let mut used = 0;
    for (index, visible) in visible_spans.iter().enumerate() {
        let span_width = visible.width();
        if visible.content == " " {
            // A separator becomes the line break when the token after it has
            // to move to a fresh line anyway, so no line ends in a blank.
            let next_width = visible_spans.get(index + 1).map_or(0, Span::width);
            let separator_overflows = used + span_width > width;
            let next_moves_down = used + span_width + next_width > width && next_width <= width;
            if used > 0 && (separator_overflows || next_moves_down) {
                break_line(&mut lines, &mut spans, &mut used);
                continue;
            }
        } else if used > 0 && used + span_width > width && span_width <= width {
            break_line(&mut lines, &mut spans, &mut used);
        }
        let mut run = String::new();
        for grapheme in visible.styled_graphemes(Style::default()) {
            let cells = Span::raw(grapheme.symbol).width();
            if used > 0 && used + cells > width {
                if !run.is_empty() {
                    spans.push(Span::styled(std::mem::take(&mut run), visible.style));
                }
                break_line(&mut lines, &mut spans, &mut used);
            }
            run.push_str(grapheme.symbol);
            used += cells;
        }
        if !run.is_empty() {
            spans.push(Span::styled(run, visible.style));
        }
    }
    lines.push(Line::from(spans));
    Text::from(lines)
}

/// Show control characters as visible pictures so the preview stays one
/// logical line per token.
fn control_pictures(text: &str) -> String {
    let mut visible = String::new();
    for ch in text.chars() {
        match ch {
            '\0'..='\u{1f}' => {
                visible
                    .push(char::from_u32(0x2400 + u32::from(ch)).expect("ASCII control picture"));
            }
            '\u{7f}' => visible.push('␡'),
            ch if ch.is_control() => visible.extend(ch.escape_default()),
            ch => visible.push(ch),
        }
    }
    visible
}

/// Close the line being built and start an empty one.
fn break_line(lines: &mut Vec<Line<'static>>, spans: &mut Vec<Span<'static>>, used: &mut usize) {
    lines.push(Line::from(std::mem::take(spans)));
    *used = 0;
}
