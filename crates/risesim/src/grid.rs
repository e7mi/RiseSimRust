// A table with a fixed header: sorting, column widths and order, row selection, and rows
// that can be dragged to another place. Rows are named by their index in `set_rows`.
use crate::widgets::{arrow_keys, cell_text};
use eframe::egui::*;

const HEADER_HEIGHT: f32 = 28.0;
const ROW_HEIGHT: f32 = 26.0;
// A name with its two boxes below.
const CLUDE_HEIGHT: f32 = 46.0;

pub enum Cell {
    Text(String),
    Check(bool),
    Button(&'static str),
    Clude {
        equip: String,
        name: String,
        exclude: bool,
        include: bool,
        can_include: bool,
    },
}

#[derive(Debug, PartialEq)]
pub enum GridEvent {
    Select(usize),
    Check(usize, usize, bool),
    Button(usize),
    Move(usize, usize),
    Delete(usize),
    Exclude(String, bool),
    Include(String, bool),
}

struct Column {
    title: &'static str,
    width: f32,
    right: bool,
}

pub struct Grid {
    id: Id,
    columns: Vec<Column>,
    order: Vec<usize>,
    rows: Vec<Vec<Cell>>,
    // Row indexes in the shown order.
    view: Vec<usize>,
    row_height: f32,
    // Column, and whether it goes down.
    sort: Option<(usize, bool)>,
    pub selected: Option<usize>,
    movable: bool,
    dragged_row: Option<usize>,
    dragged_column: Option<usize>,
}

impl Grid {
    // Columns are title, width and whether their text goes to the right edge.
    pub fn new(id: &str, columns: &[(&'static str, f32, bool)], movable: bool) -> Grid {
        Grid {
            id: Id::unique(id),
            columns: columns
                .iter()
                .map(|(title, width, right)| Column {
                    title,
                    width: *width,
                    right: *right,
                })
                .collect(),
            order: (0..columns.len()).collect(),
            rows: Vec::new(),
            view: Vec::new(),
            row_height: ROW_HEIGHT,
            sort: None,
            selected: None,
            movable,
            dragged_row: None,
            dragged_column: None,
        }
    }

    pub fn set_rows(&mut self, rows: Vec<Vec<Cell>>) {
        self.rows = rows;
        self.selected = self.selected.filter(|row| *row < self.rows.len());
        self.dragged_row = None;
        let clude = |cell: &Cell| matches!(cell, Cell::Clude { .. });
        let tall = self.rows.iter().flatten().any(clude);
        self.row_height = if tall { CLUDE_HEIGHT } else { ROW_HEIGHT };
        self.arrange();
    }

    // The row shown at the top.
    pub fn first(&self) -> Option<usize> {
        self.view.first().copied()
    }

    pub fn is_sorted(&self) -> bool {
        self.sort.is_some()
    }

    pub fn order(&self) -> &[usize] {
        &self.order
    }

    // Ignores an order that does not name every column once.
    pub fn set_order(&mut self, order: &[usize]) {
        let mut sorted = order.to_vec();
        sorted.sort_unstable();
        if sorted.iter().copied().eq(0..self.columns.len()) {
            self.order = order.to_vec();
        }
    }

    // The shown table as tab separated text.
    pub fn to_tsv(&self) -> String {
        let title = |column: &usize| self.columns[*column].title.to_string();
        let mut lines = vec![self.order.iter().map(title).collect::<Vec<_>>()];
        for row in &self.view {
            let text = |column: &usize| match &self.rows[*row][*column] {
                Cell::Text(text) => text.replace(['\t', '\r', '\n'], " "),
                _ => String::new(),
            };
            lines.push(self.order.iter().map(text).collect());
        }
        let lines: Vec<String> = lines.iter().map(|line| line.join("\t")).collect();
        lines.join("\r\n")
    }

    fn arrange(&mut self) {
        self.view = (0..self.rows.len()).collect();
        if let Some((column, down)) = self.sort {
            // Numbers come before words, so mixed columns still have one order.
            let key = |row: &usize| match &self.rows[*row][column] {
                Cell::Text(text) => match text.parse::<i64>() {
                    Ok(number) => (0, number, ""),
                    Err(_) => (1, 0, text.as_str()),
                },
                Cell::Check(value) => (0, *value as i64, ""),
                Cell::Button(_) => (0, 0, ""),
                Cell::Clude { name, .. } => (1, 0, name.as_str()),
            };
            self.view.sort_by(|a, b| {
                let order = key(a).cmp(&key(b));
                if down {
                    order.reverse()
                } else {
                    order
                }
            });
        }
    }

    pub fn show(&mut self, ui: &mut Ui, rect: Rect) -> Option<GridEvent> {
        ui.painter()
            .rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
        let (head, body) = rect.split_top_bottom_at_y(rect.top() + HEADER_HEIGHT);
        let mut event = None;

        let place = self
            .selected
            .and_then(|row| self.view.iter().position(|r| *r == row));
        let mut area = ScrollArea::both().id_salt(self.id).auto_shrink([false; 2]);
        if let Some(place) = arrow_keys(ui, self.id, self.view.len(), place) {
            self.selected = Some(self.view[place]);
            event = self.selected.map(GridEvent::Select);
            let middle = (place as f32 + 0.5) * self.row_height - body.height() / 2.0;
            area = area.vertical_scroll_offset(middle.max(0.0));
        }
        if self.movable && ui.is_enabled() && ui.memory(|memory| memory.has_focus(self.id)) {
            if let Some(row) = self.selected {
                if ui.input(|input| input.key_pressed(Key::Delete)) {
                    event = Some(GridEvent::Delete(row));
                }
            }
        }

        let mut child = ui.new_child(UiBuilder::new().max_rect(body));
        child.set_clip_rect(body.intersect(ui.clip_rect()));
        let output = area.show_viewport(&mut child, |ui, view| self.body(ui, view));
        event = output.inner.or(event);

        let mut child = ui.new_child(UiBuilder::new().max_rect(head));
        let width = output.inner_rect.width();
        let head = Rect::from_min_size(head.min, vec2(width, HEADER_HEIGHT));
        child.set_clip_rect(head.intersect(ui.clip_rect()));
        self.header(
            &mut child,
            head.min - vec2(output.state.clamped_offset().x, 0.0),
        );
        event
    }

    fn header(&mut self, ui: &mut Ui, origin: Pos2) {
        let mut left = origin.x;
        let mut places = Vec::new();
        let mut dropped = false;
        for column in self.order.clone() {
            let width = self.columns[column].width;
            let rect = Rect::from_min_size(pos2(left, origin.y), vec2(width, HEADER_HEIGHT));
            left += width;
            places.push((column, rect));
            let title = self.columns[column].title;
            let id = self.id.with(("header", column));
            let response = ui.interact(rect, id, Sense::click_and_drag());
            response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), title));
            if response.hovered() {
                ui.painter()
                    .rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
            }
            let mark = match self.sort {
                Some((sorted, down)) if sorted == column => [" ▲", " ▼"][down as usize],
                _ => "",
            };
            let text = format!("{title}{mark}");
            cell_text(
                ui,
                rect.shrink2(vec2(8.0, 0.0)),
                &text,
                self.columns[column].right,
            );
            let line = ui.visuals().widgets.noninteractive.bg_stroke;
            ui.painter()
                .vline(rect.right() - 0.5, rect.y_range().shrink(5.0), line);
            if response.clicked() {
                self.sort = match self.sort {
                    Some((sorted, false)) if sorted == column => Some((column, true)),
                    Some((sorted, true)) if sorted == column => None,
                    _ => Some((column, false)),
                };
                self.arrange();
            }
            if response.drag_started() {
                self.dragged_column = Some(column);
            }
            dropped |= response.drag_stopped();
        }
        let line = ui.visuals().widgets.noninteractive.bg_stroke;
        let bottom = origin.y + HEADER_HEIGHT - 0.5;
        ui.painter().hline(ui.clip_rect().x_range(), bottom, line);
        // After the titles, so the edges are on top of them.
        for (column, rect) in &places {
            let edge = Rect::from_center_size(rect.right_center(), vec2(8.0, HEADER_HEIGHT));
            let id = self.id.with(("edge", *column));
            let response = ui
                .interact(edge, id, Sense::drag())
                .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
            let width = &mut self.columns[*column].width;
            *width = (*width + response.drag_delta().x).clamp(24.0, 1000.0);
        }
        let Some(dragged) = self.dragged_column else {
            return;
        };
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let target = pointer.and_then(|pos| {
            let under = |(_, rect): &&(usize, Rect)| rect.x_range().contains(pos.x);
            places.iter().find(under)
        });
        if let Some((_, rect)) = target {
            ui.painter().rect_filled(
                *rect,
                0.0,
                ui.visuals().selection.bg_fill.gamma_multiply(0.4),
            );
        }
        if dropped {
            if let Some((target, _)) = target {
                move_column(&mut self.order, dragged, *target);
            }
        }
        if dropped || !ui.input(|input| input.pointer.any_down()) {
            self.dragged_column = None;
        }
    }

    fn body(&mut self, ui: &mut Ui, view: Rect) -> Option<GridEvent> {
        let origin = ui.max_rect().min;
        let width: f32 = self.columns.iter().map(|column| column.width).sum();
        let height = self.row_height;
        ui.set_min_size(vec2(width, height * self.view.len() as f32));
        let mut event = None;
        let first = (view.top() / height).floor().max(0.0) as usize;
        let last = (view.bottom() / height).ceil().max(0.0) as usize;
        for place in first..last.min(self.view.len()) {
            let min = origin + vec2(0.0, place as f32 * height);
            let size = vec2(width.max(view.width()), height);
            let rect = Rect::from_min_size(min, size);
            if place % 2 == 1 {
                ui.painter()
                    .rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
            }
            event = self.row(ui, self.view[place], rect).or(event);
        }

        let row = self.dragged_row?;
        if ui.input(|input| input.pointer.any_down()) {
            ui.set_cursor_icon(CursorIcon::Grabbing);
            if let Some(place) = self.row_at_pointer(ui, origin) {
                let place = place + (self.view[place] > row) as usize;
                let y = origin.y + place as f32 * height;
                let line = Stroke::new(2.0, ui.visuals().hyperlink_color);
                ui.painter().hline(origin.x..=origin.x + width, y, line);
            }
            return event;
        }
        self.dragged_row = None;
        let target = self
            .row_at_pointer(ui, origin)
            .map(|place| self.view[place]);
        match target {
            Some(target) if target != row => Some(GridEvent::Move(row, target)),
            _ => event,
        }
    }

    fn row_at_pointer(&self, ui: &Ui, origin: Pos2) -> Option<usize> {
        let y = ui.input(|input| input.pointer.latest_pos())?.y - origin.y;
        let place = (y / self.row_height).floor();
        (place >= 0.0 && place < self.view.len() as f32).then_some(place as usize)
    }

    fn row(&mut self, ui: &mut Ui, row: usize, rect: Rect) -> Option<GridEvent> {
        let mut event = None;
        // A sorted table has no place of its own to drop a row at.
        let sense = if self.movable && self.sort.is_none() {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        let selected = self.selected == Some(row);
        let response = ui.interact(rect, self.id.with(("row", row)), sense);
        response.widget_info(|| {
            let mut texts = self.rows[row].iter().filter_map(|cell| match cell {
                Cell::Text(text) if !text.is_empty() => Some(text.as_str()),
                _ => None,
            });
            WidgetInfo::selected(
                Role::Row,
                ui.is_enabled(),
                selected,
                texts.next().unwrap_or(""),
            )
        });
        if response.clicked() || response.drag_started() {
            self.selected = Some(row);
            ui.memory_mut(|memory| memory.request_focus(self.id));
            event = Some(GridEvent::Select(row));
        }
        if response.drag_started() {
            self.dragged_row = Some(row);
        }
        if selected {
            ui.painter()
                .rect_filled(rect, 0.0, ui.visuals().selection.bg_fill);
        }
        let mut left = rect.left();
        for column in &self.order {
            let Column { width, right, .. } = self.columns[*column];
            let cell = Rect::from_min_size(pos2(left, rect.top()), vec2(width, rect.height()));
            left += width;
            if !ui.is_rect_visible(cell) {
                continue;
            }
            let id = (row, *column);
            event = match &self.rows[row][*column] {
                Cell::Text(text) => {
                    let rect = cell.shrink2(vec2(8.0, 0.0));
                    if cell_text(ui, rect, text, right) {
                        // Cut off: the pointer shows all of it.
                        if ui.rect_contains_pointer(cell) {
                            response.clone().on_hover_text_at_pointer(text);
                        }
                    }
                    None
                }
                Cell::Check(value) => {
                    let mut value = *value;
                    let rect = Rect::from_center_size(cell.center(), vec2(18.0, 20.0));
                    let mut ui = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(id));
                    ui.spacing_mut().interact_size = Vec2::ZERO;
                    let changed = ui.checkbox(&mut value, "").changed();
                    changed.then_some(GridEvent::Check(row, *column, value))
                }
                Cell::Button(text) => {
                    let mut ui = ui.new_child(UiBuilder::new().max_rect(cell).id_salt(id));
                    ui.spacing_mut().interact_size.y = 0.0;
                    ui.spacing_mut().button_padding.y = 0.0;
                    let place = cell.shrink2(vec2(6.0, 2.0));
                    let clicked = ui.place(place, Button::new(*text)).clicked();
                    clicked.then_some(GridEvent::Button(row))
                }
                clude => {
                    let mut ui = ui.new_child(UiBuilder::new().max_rect(cell).id_salt(id));
                    clude_cell(&mut ui, cell, clude, &response)
                }
            }
            .or(event);
        }
        event
    }
}

fn clude_cell(ui: &mut Ui, rect: Rect, cell: &Cell, response: &Response) -> Option<GridEvent> {
    let Cell::Clude {
        equip,
        name,
        exclude,
        include,
        can_include,
    } = cell
    else {
        return None;
    };
    let dark = ui.visuals().dark_mode;
    let fill = match (exclude, include) {
        (true, _) if dark => Some(Color32::from_rgb(92, 40, 40)),
        (true, _) => Some(Color32::from_rgb(250, 214, 214)),
        (_, true) if dark => Some(Color32::from_rgb(84, 68, 10)),
        (_, true) => Some(Color32::from_rgb(255, 232, 140)),
        _ => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect.shrink(1.0), 3.0, fill);
    }
    let top = Rect::from_min_size(rect.min, vec2(rect.width(), 24.0));
    let cut = cell_text(ui, top.shrink2(vec2(8.0, 0.0)), name, false);
    if cut && ui.rect_contains_pointer(top) {
        response.clone().on_hover_text_at_pointer(name);
    }

    let below = Rect::from_min_max(pos2(rect.left() + 8.0, top.bottom() - 2.0), rect.max);
    let mut ui = ui.new_child(
        UiBuilder::new()
            .max_rect(below)
            .layout(Layout::left_to_right(Align::Min)),
    );
    ui.spacing_mut().interact_size.y = 18.0;
    let (mut exclude, mut include) = (*exclude, *include);
    if ui.checkbox(&mut exclude, "除外").changed() {
        return Some(GridEvent::Exclude(equip.clone(), exclude));
    }
    let check = Checkbox::new(&mut include, "固定");
    if ui.add_enabled(*can_include, check).changed() {
        return Some(GridEvent::Include(equip.clone(), include));
    }
    None
}

// Puts a column where another one is, pushing that one aside.
fn move_column(order: &mut Vec<usize>, column: usize, target: usize) {
    let from = order.iter().position(|c| *c == column);
    let to = order.iter().position(|c| *c == target);
    if let (Some(from), Some(to)) = (from, to) {
        let column = order.remove(from);
        order.insert(to, column);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(texts: &[&str]) -> Grid {
        let mut grid = Grid::new("test", &[("a", 50.0, false), ("b", 50.0, false)], false);
        let row = |text: &&str| vec![Cell::Text(text.to_string()), Cell::Text("x\ty".into())];
        grid.set_rows(texts.iter().map(row).collect());
        grid
    }

    #[test]
    fn numbers_and_words_sort_together() {
        let mut grid = grid(&["b", "10", "9", "", "-1", "a"]);
        grid.sort = Some((0, false));
        grid.arrange();
        assert_eq!(grid.view, [4, 2, 1, 3, 5, 0]);
        grid.sort = Some((0, true));
        grid.arrange();
        assert_eq!(grid.view, [0, 5, 3, 1, 2, 4]);
    }

    #[test]
    fn tsv_follows_the_shown_order() {
        let mut grid = grid(&["2", "1\n3"]);
        grid.set_order(&[1, 0]);
        grid.sort = Some((0, true));
        grid.arrange();
        assert_eq!(grid.to_tsv(), "b\ta\r\nx y\t1 3\r\nx y\t2");
    }

    #[test]
    fn broken_column_orders_are_ignored() {
        let mut grid = grid(&[]);
        for order in [&[0, 0][..], &[1], &[0, 2], &[0, 1, 2]] {
            grid.set_order(order);
            assert_eq!(grid.order(), [0, 1]);
        }
    }

    #[test]
    fn columns_move_both_ways() {
        let mut order = vec![0, 1, 2, 3];
        move_column(&mut order, 0, 2);
        assert_eq!(order, [1, 2, 0, 3]);
        move_column(&mut order, 3, 1);
        assert_eq!(order, [3, 1, 2, 0]);
        move_column(&mut order, 1, 1);
        assert_eq!(order, [3, 1, 2, 0]);
    }

    #[test]
    fn selection_survives_only_while_its_row_exists() {
        let mut grid = grid(&["a", "b"]);
        grid.selected = Some(1);
        grid.set_rows(vec![vec![Cell::Text("a".into()), Cell::Button("b")]]);
        assert_eq!(grid.selected, None);
    }
}
