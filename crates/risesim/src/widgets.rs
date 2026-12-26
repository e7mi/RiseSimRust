use eframe::egui::*;

pub const HIGHLIGHT_LIGHT: Color32 = Color32::from_rgb(190, 85, 0);
pub const HIGHLIGHT_DARK: Color32 = Color32::from_rgb(255, 160, 50);

// Returns true when another item was picked.
pub fn combo(
    ui: &mut Ui,
    width: f32,
    id: impl AsIdSalt,
    choice: &mut usize,
    items: &[String],
) -> bool {
    let before = *choice;
    ComboBox::from_id_salt(id)
        .width(width)
        .truncate()
        .selected_text(items.get(before).map_or("", |item| item.as_str()))
        .show_ui(ui, |ui| {
            for (index, item) in items.iter().enumerate() {
                ui.selectable_value(choice, index, item);
            }
        });
    *choice != before
}

pub fn line_edit(ui: &mut Ui, width: f32, text: &mut String) -> Response {
    let size = vec2(width, ui.spacing().interact_size.y);
    ui.add_sized(size, TextEdit::singleline(text).align(Align2::LEFT_CENTER))
}

// Fire, water, thunder, ice and dragon, side by side.
pub fn resist_edits(ui: &mut Ui, width: f32, values: &mut [String; 5]) {
    ui.horizontal(|ui| {
        for (name, value) in ["火", "水", "雷", "氷", "龍"].iter().zip(values) {
            ui.label(*name);
            line_edit(ui, width, value);
        }
    });
}

pub fn wide_button(ui: &mut Ui, enabled: bool, text: &str) -> bool {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y + 2.0);
    ui.add_enabled_ui(enabled, |ui| ui.add_sized(size, Button::new(text)))
        .inner
        .clicked()
}

// Read-only text that fills the rest of the area.
pub fn text_area(ui: &mut Ui, id: &str, text: &str) {
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            ui.add(Label::new(text).wrap().selectable(true));
        });
}

// A text field that offers the items containing its text. Returns true when the text
// changed.
pub fn search_edit(
    ui: &mut Ui,
    width: f32,
    id: Id,
    hint: &str,
    text: &mut String,
    items: &[String],
) -> bool {
    let mut state: Suggest = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let needle = text.trim().to_lowercase();
    // A finished choice offers everything again.
    let all = items.iter().any(|item| item == text.trim());
    let matches: Vec<&String> = items
        .iter()
        .filter(|item| all || item.to_lowercase().contains(&needle))
        .collect();

    let mut picked = None;
    let mut moved = false;
    if state.open && ui.memory(|memory| memory.has_focus(id)) {
        let [down, up, enter, escape] = [Key::ArrowDown, Key::ArrowUp, Key::Enter, Key::Escape]
            .map(|key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)));
        moved = down || up;
        state.index = match state.index {
            None => moved.then_some(0),
            Some(index) if down => Some(index + 1),
            Some(index) if up => Some(index.saturating_sub(1)),
            index => index,
        };
        let last = matches.len().saturating_sub(1);
        state.index = state.index.map(|index| index.min(last));
        if enter {
            // Without a choice, Enter takes the only item left.
            let only = (matches.len() == 1).then_some(0);
            let index = state.index.or(only);
            picked = index.and_then(|index| matches.get(index).copied());
        }
        if escape || enter {
            state.open = false;
        }
    }

    let size = vec2(width, ui.spacing().interact_size.y);
    let edit = TextEdit::singleline(text)
        .id(id)
        .align(Align2::LEFT_CENTER)
        .hint_text(hint.to_string());
    let response = ui.add_sized(size, edit);
    let typed = response.changed();
    if typed || response.gained_focus() || response.clicked() {
        state.open = true;
        state.index = None;
    }
    // A press on the list takes the focus first, and the click comes later.
    let pointer = ui.input(|input| input.pointer.latest_pos());
    let on_list = pointer.is_some_and(|pos| state.rect.contains(pos));
    if !response.has_focus() && !on_list {
        state.open = false;
    }

    state.rect = Rect::NOTHING;
    if state.open && !matches.is_empty() && ui.is_enabled() {
        let popup = Popup::from_response(&response)
            .id(id.with("list"))
            .open(true)
            .close_behavior(PopupCloseBehavior::IgnoreClicks)
            .align(RectAlign::BOTTOM_START)
            .gap(2.0)
            .show(|ui| {
                ui.set_width(width.max(180.0));
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut area = ScrollArea::vertical().max_height(240.0);
                if let (true, Some(index)) = (moved, state.index) {
                    area = area.vertical_scroll_offset(index as f32 * 24.0 - 108.0);
                }
                area.show_rows(ui, 24.0, matches.len(), |ui, range| {
                    for index in range {
                        let chosen = state.index == Some(index);
                        let size = vec2(ui.available_width(), 24.0);
                        let item = Button::selectable(chosen, matches[index]).min_size(size);
                        if ui.add(item).clicked() {
                            picked = Some(matches[index]);
                        }
                    }
                });
            });
        state.rect = popup.map_or(Rect::NOTHING, |popup| popup.response.rect);
    }
    if let Some(item) = picked {
        text.clone_from(item);
        state.open = false;
    }
    let changed = typed || picked.is_some();
    ui.data_mut(|data| data.insert_temp(id, state));
    changed
}

#[derive(Clone)]
struct Suggest {
    open: bool,
    index: Option<usize>,
    rect: Rect,
}

impl Default for Suggest {
    fn default() -> Suggest {
        Suggest {
            open: false,
            index: None,
            rect: Rect::NOTHING,
        }
    }
}

// One line of text, cut off with an ellipsis at the edge of the area. Returns true when
// it was cut off.
pub fn cell_text(ui: &Ui, rect: Rect, text: &str, right: bool) -> bool {
    let font = TextStyle::Body.resolve(ui.style());
    let color = ui.visuals().text_color();
    let mut job = text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = text::TextWrapping::truncate_at_width(rect.width());
    let galley = ui.painter().layout_job(job);
    let x = if right {
        rect.right() - galley.size().x
    } else {
        rect.left()
    };
    let y = rect.center().y - galley.size().y / 2.0;
    let cut = galley.elided;
    ui.painter().galley(pos2(x, y), galley, color);
    cut
}

// Moves a selection with the arrow keys while `id` has the focus.
pub fn arrow_keys(ui: &Ui, id: Id, len: usize, choice: Option<usize>) -> Option<usize> {
    // Tells egui that the id is still in use, or it would drop the focus.
    ui.interact(Rect::NOTHING, id, Sense::focusable_noninteractive());
    if len == 0 || !ui.is_enabled() || !ui.memory(|memory| memory.has_focus(id)) {
        return None;
    }
    let filter = EventFilter {
        vertical_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
    let (up, down) = ui.input(|input| {
        (
            input.key_pressed(Key::ArrowUp),
            input.key_pressed(Key::ArrowDown),
        )
    });
    match choice {
        _ if up == down => None,
        None => Some(0),
        Some(index) if up => Some(index.saturating_sub(1)),
        Some(index) => Some((index + 1).min(len - 1)),
    }
}

pub fn install_style(ctx: &Context) {
    ctx.all_styles_mut(|style| {
        for (kind, size) in [
            (TextStyle::Body, 14.0),
            (TextStyle::Button, 14.0),
            (TextStyle::Small, 12.0),
            (TextStyle::Heading, 16.0),
        ] {
            style.text_styles.insert(kind, FontId::proportional(size));
        }
        // Labels would take the clicks meant for the rows and boxes under them.
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(8.0, 3.0);
        style.spacing.interact_size.y = 26.0;
        style.spacing.combo_height = 320.0;
        style.spacing.scroll = style::ScrollStyle::solid();
        // The default text is too faint to read for long.
        let (text, line) = if style.visuals.dark_mode {
            (215, 75)
        } else {
            (35, 185)
        };
        let widgets = &mut style.visuals.widgets;
        widgets.noninteractive.fg_stroke.color = Color32::from_gray(text);
        widgets.inactive.fg_stroke.color = Color32::from_gray(text);
        // Fields and boxes are the color of the page without it.
        widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_gray(line));
    });
}

// Without one of these fonts egui has no Japanese letters.
pub fn install_fonts(ctx: &Context) {
    let windows = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let folder = std::path::PathBuf::from(windows).join("Fonts");
    let candidates = [
        ("meiryo.ttc", 0),
        ("YuGothM.ttc", 0),
        ("msgothic.ttc", 0),
        ("BIZ-UDGothicR.ttc", 0),
        ("NotoSansJP-VF.ttf", 0),
    ];
    for (name, index) in candidates {
        let Ok(bytes) = std::fs::read(folder.join(name)) else {
            continue;
        };
        let mut font = FontData::from_owned(bytes);
        font.index = index;
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert("jp".to_string(), font.into());
        for family in fonts.families.values_mut() {
            family.insert(0, "jp".to_string());
        }
        ctx.set_fonts(fonts);
        return;
    }
}
