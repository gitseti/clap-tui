use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Scrollbar, ScrollbarOrientation,
    ScrollbarState, StatefulWidget,
};

use crate::config::TuiConfig;
use crate::frame_snapshot::FrameSnapshot;
use crate::input::{DomainState, UiState};
use crate::layout::form::FormFieldLayout;
use crate::query::form::{self, FieldWidget};
use crate::spec::choice_value_matches_default;

use super::screen::ScreenView;
use super::styles;

#[derive(Debug, Clone, PartialEq, Eq)]
struct DropdownItem {
    line: Line<'static>,
}

#[derive(Debug, Clone)]
struct DropdownView {
    rect: Rect,
    title: Line<'static>,
    items: Vec<DropdownItem>,
    selected_index: Option<usize>,
    scroll_position: usize,
    visible_rows: usize,
    total_rows: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DropdownWidgetState {
    selected_index: Option<usize>,
    scroll_position: usize,
    visible_rows: usize,
    total_rows: usize,
}

struct DropdownWidget<'a> {
    config: &'a TuiConfig,
    title: Line<'a>,
    items: &'a [DropdownItem],
}

impl StatefulWidget for DropdownWidget<'_> {
    type State = DropdownWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let mut list_state = ListState::default();
        list_state.select(state.selected_index);

        let list_items = self
            .items
            .iter()
            .map(|item| ListItem::new(item.line.clone()))
            .collect::<Vec<_>>();
        let overlay = styles::overlay_panel(self.config, true);

        let list = List::new(list_items)
            .block(
                Block::default()
                    .title(self.title.clone())
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(styles::panel_border(self.config, true))
                    .style(overlay),
            )
            .highlight_style(styles::selection(self.config))
            .highlight_symbol("› ")
            .style(overlay);

        StatefulWidget::render(list, area, buf, &mut list_state);

        if state.total_rows > state.visible_rows && state.visible_rows > 0 {
            let scroll_steps = state
                .total_rows
                .saturating_sub(state.visible_rows)
                .saturating_add(1);
            let mut scrollbar_state = ScrollbarState::new(scroll_steps)
                .position(state.scroll_position)
                .viewport_content_length(state.visible_rows);
            let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .track_symbol(Some("┃"))
                .thumb_symbol("█")
                .begin_style(super::styles::scrollbar_cap(self.config, true))
                .end_style(super::styles::scrollbar_cap(self.config, true))
                .thumb_style(super::styles::scrollbar_thumb(self.config, true))
                .track_style(super::styles::scrollbar_track(self.config));
            StatefulWidget::render(scrollbar, area, buf, &mut scrollbar_state);
        }
    }
}

pub(crate) fn render_dropdown(
    frame: &mut Frame<'_>,
    ui: &UiState,
    frame_snapshot: &FrameSnapshot,
    domain: &DomainState,
    config: &TuiConfig,
    _area: Rect,
    vm: &ScreenView<'_>,
) {
    let Some(view) = build_dropdown_view(ui, frame_snapshot, domain, config, vm) else {
        return;
    };
    let mut widget_state = DropdownWidgetState {
        selected_index: view.selected_index,
        scroll_position: view.scroll_position,
        visible_rows: view.visible_rows,
        total_rows: view.total_rows,
    };
    let widget = DropdownWidget {
        config,
        title: view.title.clone(),
        items: &view.items,
    };

    if let (Some(form_view), Some(owner)) = (
        frame_snapshot.layout.form_view,
        ui.dropdown_open
            .as_deref()
            .and_then(|id| frame_snapshot.form_field_layout(id)),
    ) {
        dim_backdrop(frame.buffer_mut(), form_view, owner_rows(owner), config);
    }
    frame.render_widget(Clear, view.rect);
    frame.render_stateful_widget(widget, view.rect, &mut widget_state);
}

/// Rows of the field that owns the choice list: its label, input and help or
/// validation line all stay at full strength while the rest of the form dims.
fn owner_rows(owner: &FormFieldLayout) -> std::ops::Range<u16> {
    let mut top = owner.input.top();
    let mut bottom = owner.input.bottom();
    for rect in [owner.label, owner.description].into_iter().flatten() {
        top = top.min(rect.top());
        bottom = bottom.max(rect.bottom());
    }
    top..bottom
}

/// Mute the form behind an open choice list, except the owning field's rows.
/// The list overlaps the fields below its owner; without this, their labels
/// and validation messages stay at full strength around the popup and read as
/// if they belonged to it.
fn dim_backdrop(
    buffer: &mut Buffer,
    form_view: Rect,
    owner_rows: std::ops::Range<u16>,
    config: &TuiConfig,
) {
    let area = form_view.intersection(buffer.area);
    let style = styles::backdrop(config);
    for y in (area.top()..area.bottom()).filter(|y| !owner_rows.contains(y)) {
        buffer.set_style(Rect::new(area.x, y, area.width, 1), style);
    }
}

fn build_dropdown_view(
    ui: &UiState,
    frame_snapshot: &FrameSnapshot,
    domain: &DomainState,
    config: &TuiConfig,
    vm: &ScreenView<'_>,
) -> Option<DropdownView> {
    let arg_id = ui.dropdown_open.as_ref()?;
    let rect = frame_snapshot.layout.dropdown?;
    let arg = domain.arg_for_input(arg_id)?;

    let current_form = domain.current_form();
    let widget = form::widget_for(arg);
    let required = vm.field_required(arg);
    let has_clear_row = form::single_choice_has_clear_row(arg, widget, required);
    let clear_offset = usize::from(has_clear_row);
    let is_touched = current_form
        .as_ref()
        .is_some_and(|form| form.is_touched(&arg.id));
    let selected_values = current_form
        .as_ref()
        .map_or_else(Vec::new, |form| form.selected_values(arg));
    let total_rows = arg.choices.len().saturating_add(clear_offset);
    let visible_rows = rect.height.saturating_sub(2) as usize;
    let scroll_position = ui.dropdown_scroll(total_rows, visible_rows);
    let selected_row = ui.dropdown_cursor(total_rows);
    let selected_index = (selected_row >= scroll_position
        && selected_row < scroll_position.saturating_add(visible_rows))
    .then_some(selected_row - scroll_position);
    let title = dropdown_title(config, arg.display_label(), widget);

    let clear_item = has_clear_row.then(|| {
        let is_selected = selected_row == 0;
        let style = if is_selected {
            Style::default()
                .fg(config.theme.selection_fg)
                .add_modifier(ratatui::style::Modifier::BOLD | ratatui::style::Modifier::ITALIC)
        } else {
            Style::default()
                .fg(config.theme.dim)
                .add_modifier(ratatui::style::Modifier::ITALIC)
        };
        DropdownItem {
            line: Line::from(Span::styled("(none)", style)),
        }
    });

    let choice_items = arg.choices.iter().enumerate().map(|(choice_index, value)| {
        let row = choice_index + clear_offset;
        let is_default = !is_touched && choice_value_matches_default(arg, value);
        let is_selected = row == selected_row;
        let is_checked = selected_values.iter().any(|selected| selected == value);
        let text_style = match (is_selected, is_default) {
            (true, _) => Style::default()
                .fg(config.theme.selection_fg)
                .add_modifier(ratatui::style::Modifier::BOLD),
            (false, true) => Style::default().fg(config.theme.dim),
            (false, false) => Style::default().fg(config.theme.text),
        };
        let description = arg
            .choice_metadata(value)
            .and_then(|choice| choice.help.as_deref())
            .map(|help| format!("  {help}"))
            .unwrap_or_default();
        let mut spans = Vec::new();
        if matches!(widget, FieldWidget::MultiChoice) {
            spans.push(Span::styled(
                if is_checked { " [x] " } else { " [ ] " },
                styles::checkbox_chip(config, is_selected, is_checked),
            ));
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled(value.clone(), text_style));
        if !description.is_empty() {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(description, styles::help(config)));
        }
        DropdownItem {
            line: Line::from(spans),
        }
    });

    let items: Vec<DropdownItem> = clear_item
        .into_iter()
        .chain(choice_items)
        .skip(scroll_position)
        .take(visible_rows)
        .collect();

    Some(DropdownView {
        rect,
        title,
        items,
        selected_index,
        scroll_position,
        visible_rows,
        total_rows,
    })
}

fn dropdown_title(config: &TuiConfig, label: &str, widget: FieldWidget) -> Line<'static> {
    let hint = match widget {
        FieldWidget::MultiChoice => "Space toggles, Enter closes",
        FieldWidget::SingleChoice => "Enter selects",
        FieldWidget::Counter => "Right/+ increments, Left/- decrements",
        FieldWidget::Toggle => "Space toggles",
        FieldWidget::RepeatedText => "Enter adds rows",
        FieldWidget::OptionalValue => "Right enables, Left clears",
        FieldWidget::SingleText => "Type to filter",
    };

    Line::from(vec![
        Span::styled(format!(" {label} "), styles::preview_title(config)),
        Span::raw(" "),
        Span::styled(hint.to_string(), styles::help(config)),
    ])
}

#[cfg(test)]
mod tests {
    use crate::TuiConfig;
    use crate::frame_snapshot::{MAX_DROPDOWN_ROWS, dropdown_geometry};
    use crate::input::AppState;
    use crate::ui::dropdown::build_dropdown_view;
    use crate::ui::screen::ScreenView;
    use clap::{Arg, Command, builder::PossibleValue};
    use ratatui::layout::Rect;

    #[test]
    fn open_choice_list_dims_other_fields_but_not_its_owner() {
        use ratatui::{Terminal, backend::TestBackend, style::Modifier};

        let command = Command::new("tool")
            .arg(
                Arg::new("target")
                    .long("target")
                    .help("Where to deploy")
                    .value_parser(["staging", "production"]),
            )
            .arg(Arg::new("below").long("below").help("Below the list"));
        let config = TuiConfig::default();
        let mut state = AppState::from_command(&command);
        let mut terminal = Terminal::new(TestBackend::new(90, 30)).expect("terminal");
        let mut draw = |state: &mut AppState| {
            let mut snapshot = None;
            terminal
                .draw(|frame| snapshot = Some(crate::ui::render(frame, state, &config)))
                .expect("draw");
            (
                snapshot.expect("snapshot"),
                terminal.backend().buffer().clone(),
            )
        };
        let (_, closed) = draw(&mut state);
        state.ui.dropdown_open = Some("target".into());
        let (snapshot, buffer) = draw(&mut state);

        let owner = snapshot.form_field_layout("target").expect("owner layout");
        let below = snapshot.form_field_layout("below").expect("below layout");
        let popup = snapshot.layout.dropdown.expect("dropdown rect");
        let owner_label = owner.label.expect("owner label");
        let below_help = below.description.expect("below help line");
        assert!(!popup.intersects(Rect::new(below_help.x, below_help.y, below_help.width, 1)));

        for y in super::owner_rows(owner) {
            for x in owner_label.x..owner.input.x {
                assert_eq!(buffer[(x, y)], closed[(x, y)], "owner row {y} is untouched");
            }
        }
        let help_cells = (below_help.x..below_help.right())
            .filter(|&x| !closed[(x, below_help.y)].symbol().trim().is_empty())
            .collect::<Vec<_>>();
        assert!(!help_cells.is_empty(), "below help has text");
        for x in help_cells {
            let before = &closed[(x, below_help.y)];
            let after = &buffer[(x, below_help.y)];
            assert_ne!(before.fg, config.theme.dim, "help starts bright");
            assert_eq!(after.fg, config.theme.dim, "other fields are muted");
            assert!(!after.modifier.contains(Modifier::BOLD));
        }
        let popup_border = &buffer[(popup.x, popup.y)];
        assert_ne!(
            popup_border.fg, config.theme.dim,
            "popup draws over the backdrop"
        );
    }

    #[test]
    fn owner_rows_cover_label_input_and_help_line() {
        let owner = crate::layout::form::FormFieldLayout {
            arg_id: "target".to_string(),
            heading: None,
            label: Some(Rect::new(0, 4, 10, 1)),
            input: Rect::new(12, 4, 40, 3),
            input_clip_top: 0,
            description_clip_top: 0,
            full_input_height: 3,
            description: Some(Rect::new(12, 7, 40, 1)),
        };

        assert_eq!(super::owner_rows(&owner), 4..8);
    }

    #[test]
    fn dropdown_uses_input_width() {
        let form_view = Rect::new(10, 5, 60, 20);
        let input_rect = Rect::new(14, 8, 24, 3);
        let layout = dropdown_geometry(form_view, input_rect, 4).expect("layout");

        assert_eq!(layout.rect.x, input_rect.x);
        assert_eq!(layout.rect.width, input_rect.width);
    }

    #[test]
    fn dropdown_prefers_below_when_space_exists() {
        let form_view = Rect::new(10, 5, 60, 20);
        let input_rect = Rect::new(14, 8, 24, 3);
        let layout = dropdown_geometry(form_view, input_rect, 4).expect("layout");

        assert_eq!(layout.rect.y, input_rect.y + input_rect.height);
        assert_eq!(layout.visible_rows, 4);
    }

    #[test]
    fn dropdown_flips_above_when_below_is_too_tight() {
        let form_view = Rect::new(10, 5, 60, 12);
        let input_rect = Rect::new(14, 12, 24, 3);
        let layout = dropdown_geometry(form_view, input_rect, 4).expect("layout");

        assert_eq!(layout.rect.y + layout.rect.height, input_rect.y);
        assert_eq!(layout.visible_rows, 4);
    }

    #[test]
    fn dropdown_height_respects_space_and_max_rows() {
        let form_view = Rect::new(10, 5, 60, 11);
        let input_rect = Rect::new(14, 8, 24, 3);
        let layout = dropdown_geometry(form_view, input_rect, 20).expect("layout");

        assert_eq!(layout.visible_rows, 3);
        assert_eq!(layout.rect.height, 5);

        let roomy_form = Rect::new(10, 5, 60, 30);
        let roomy_layout = dropdown_geometry(roomy_form, input_rect, 20).expect("layout");
        assert_eq!(roomy_layout.visible_rows, MAX_DROPDOWN_ROWS as usize);
        assert_eq!(roomy_layout.rect.height, MAX_DROPDOWN_ROWS + 2);
    }

    #[test]
    fn dropdown_returns_none_when_neither_side_has_room_for_rows() {
        let form_view = Rect::new(0, 0, 40, 3);
        let input_rect = Rect::new(2, 1, 20, 1);

        assert_eq!(dropdown_geometry(form_view, input_rect, 2), None);
    }

    #[test]
    fn dropdown_geometry_clamps_to_form_width_when_input_would_overflow() {
        let form_view = Rect::new(10, 5, 20, 10);
        let input_rect = Rect::new(24, 8, 12, 3);
        let layout = dropdown_geometry(form_view, input_rect, 4).expect("layout");

        assert_eq!(
            layout.rect.x + layout.rect.width,
            form_view.x + form_view.width
        );
    }

    #[test]
    fn dropdown_hides_hidden_choices_and_shows_choice_help() {
        let mut state = AppState::from_command(&Command::new("tool").arg(
            Arg::new("mode").long("mode").required(true).value_parser([
                PossibleValue::new("fast").help("Fast path"),
                PossibleValue::new("secret").hide(true),
            ]),
        ));
        state.ui.dropdown_open = Some("mode".to_string());
        let mut snapshot = crate::frame_snapshot::FrameSnapshot::default();
        snapshot.layout.dropdown = Some(Rect::new(0, 0, 30, 4));

        let derived = state.derived().clone();
        let vm = ScreenView::from_state(&state, derived);
        let view = build_dropdown_view(
            &state.ui,
            &snapshot,
            &state.domain,
            &TuiConfig::default(),
            &vm,
        )
        .expect("dropdown view");

        assert_eq!(view.total_rows, 1);
        let rendered = view.items[0]
            .line
            .spans
            .iter()
            .map(|span| span.content.to_string())
            .collect::<String>();
        assert!(rendered.contains("fast"));
        assert!(rendered.contains("Fast path"));
    }

    #[test]
    fn dropdown_builds_for_inherited_global_choice_fields() {
        let mut state = AppState::from_command(
            &Command::new("tool")
                .arg(
                    Arg::new("color")
                        .long("color")
                        .global(true)
                        .value_parser(["red", "green"]),
                )
                .subcommand(Command::new("admin")),
        );
        state
            .select_command_path(&["admin".to_string()])
            .expect("valid path");
        state.ui.dropdown_open = Some("color".to_string());
        let mut snapshot = crate::frame_snapshot::FrameSnapshot::default();
        snapshot.layout.dropdown = Some(Rect::new(0, 0, 30, 5));

        let derived = state.derived().clone();
        let vm = ScreenView::from_state(&state, derived);
        let view = build_dropdown_view(
            &state.ui,
            &snapshot,
            &state.domain,
            &TuiConfig::default(),
            &vm,
        )
        .expect("dropdown view");

        // Non-required SingleChoice gets a synthetic "(none)" row at index 0.
        assert_eq!(view.total_rows, 3);
        let labels = view
            .items
            .iter()
            .map(|item| {
                item.line
                    .spans
                    .iter()
                    .map(|span| span.content.to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>();
        assert_eq!(labels, vec!["(none)", "red", "green"]);
    }

    #[test]
    fn selected_default_row_uses_selection_contrast_instead_of_default_dim() {
        let mut state = AppState::from_command(
            &Command::new("tool").arg(
                Arg::new("mode")
                    .long("mode")
                    .default_value("fast")
                    .value_parser(["fast", "safe"]),
            ),
        );
        state.ui.dropdown_open = Some("mode".to_string());
        state.ui.dropdown_cursor = 0;
        let mut snapshot = crate::frame_snapshot::FrameSnapshot::default();
        snapshot.layout.dropdown = Some(Rect::new(0, 0, 30, 4));
        let config = TuiConfig::default();

        let derived = state.derived().clone();
        let vm = ScreenView::from_state(&state, derived);
        let view = build_dropdown_view(&state.ui, &snapshot, &state.domain, &config, &vm)
            .expect("dropdown view");

        assert_eq!(view.total_rows, 2);
        assert_eq!(
            view.items[0].line.spans[0].style.fg,
            Some(config.theme.selection_fg)
        );
    }

    #[test]
    fn multi_choice_dropdown_items_use_checkbox_chips_and_titles_explain_controls() {
        let mut state = AppState::from_command(
            &Command::new("tool").arg(
                Arg::new("color")
                    .long("color")
                    .action(clap::ArgAction::Append)
                    .value_parser(["red", "blue"]),
            ),
        );
        state.ui.dropdown_open = Some("color".to_string());
        state.ui.dropdown_cursor = 1;
        let mut snapshot = crate::frame_snapshot::FrameSnapshot::default();
        snapshot.layout.dropdown = Some(Rect::new(0, 0, 40, 5));

        let derived = state.derived().clone();
        let vm = ScreenView::from_state(&state, derived);
        let view = build_dropdown_view(
            &state.ui,
            &snapshot,
            &state.domain,
            &TuiConfig::default(),
            &vm,
        )
        .expect("dropdown view");

        let rendered = view.items[0]
            .line
            .spans
            .iter()
            .map(|span| span.content.to_string())
            .collect::<String>();
        let title = view
            .title
            .spans
            .iter()
            .map(|span| span.content.to_string())
            .collect::<String>();

        assert!(rendered.contains("[ ]") || rendered.contains("[x]"));
        assert!(title.contains("Space toggles"));
    }
}
