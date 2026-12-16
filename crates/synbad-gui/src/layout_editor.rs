//! Layout and Overview share a logical canvas. The viewport transform never
//! changes screen positions or links. Geometry is derived only after edits.
use crate::app::theme::{LILAC, MINT, RAIL};
use egui::{vec2, Align2, Color32 as C, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use synbad_config::{Config, Link, Screen, Side};

const MONITOR_SCALE: f32 = 12.;
const SNAP_PX: f32 = 14.;

pub struct LayoutEditor {
    pan: Vec2,
    zoom: f32,
    selected: usize,
    anchor: usize,
    dragging: Option<(usize, Vec2, View)>,
}

impl Default for LayoutEditor {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: 1.,
            selected: 0,
            anchor: 1,
            dragging: None,
        }
    }
}

#[derive(Clone, Copy)]
struct View {
    origin: Pos2,
    scale: f32,
}
impl View {
    fn fit(canvas: Rect, rects: &[Rect], zoom: f32, pan: Vec2) -> Self {
        let bounds = rects.iter().copied().reduce(Rect::union).unwrap_or(canvas);
        let scale = ((canvas.width() - 56.) / bounds.width().max(1.))
            .min((canvas.height() - 58.) / bounds.height().max(1.))
            .clamp(0.001, 1.4)
            * zoom;
        Self {
            origin: canvas.center() + pan - bounds.center().to_vec2() * scale,
            scale,
        }
    }
    fn map(self, r: Rect) -> Rect {
        Rect::from_min_size(
            self.origin + r.min.to_vec2() * self.scale,
            r.size() * self.scale,
        )
    }
}
fn geometry(cfg: &Config) -> Vec<Rect> {
    cfg.screens
        .iter()
        .map(|s| {
            Rect::from_min_size(
                egui::pos2(s.position.x as f32, s.position.y as f32),
                display_size(s),
            )
        })
        .collect()
}
fn relink(cfg: &mut Config) {
    cfg.links = derive_links(&cfg.screens, &geometry(cfg));
}

impl LayoutEditor {
    pub fn is_dragging(&self) -> bool {
        self.dragging.is_some()
    }
    pub fn reset_view(&mut self) {
        self.pan = Vec2::ZERO;
        self.zoom = 1.;
        self.dragging = None;
    }
    pub fn zoom(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.4, 3.);
    }
    pub fn select(&mut self, index: usize) {
        self.selected = index;
    }
    pub fn selection(&mut self, n: usize) -> usize {
        self.selected = self.selected.min(n.saturating_sub(1));
        self.selected
    }
    pub fn anchor(&mut self, n: usize) -> usize {
        if self.anchor >= n || self.anchor == self.selected {
            self.anchor = usize::from(self.selected == 0);
        }
        self.anchor
    }
    pub fn set_anchor(&mut self, index: usize) {
        self.anchor = index;
    }
    pub fn place(&mut self, cfg: &mut Config, side: Side) {
        let r = geometry(cfg);
        if r.len() < 2 {
            return;
        }
        let index = self.selection(r.len());
        let other = r[self.anchor(r.len())];
        let pos = match side {
            Side::Left => other.min - vec2(r[index].width(), 0.),
            Side::Right => other.right_top(),
            Side::Up => other.min - vec2(0., r[index].height()),
            Side::Down => other.left_bottom(),
        };
        let s = &mut cfg.screens[index];
        s.position.x = pos.x.round() as i32;
        s.position.y = pos.y.round() as i32;
        relink(cfg);
        self.reset_view();
    }

    pub fn remove(&mut self, cfg: &mut Config, index: usize) {
        let Some(screen) = cfg.screens.get(index) else {
            return;
        };
        if screen.name == cfg.server_name {
            return;
        }
        let name = cfg.screens.remove(index).name;
        cfg.links.retain(|l| l.from != name && l.to != name);
        self.selected = 0;
        self.reset_view();
    }

    pub fn show(&mut self, ui: &mut Ui, cfg: &mut Config) {
        let height = (ui.ctx().screen_rect().height() * 0.43).clamp(186., 410.);
        let (res, p) =
            ui.allocate_painter(vec2(ui.available_width(), height), Sense::click_and_drag());
        let rects = geometry(cfg);
        let fitted = View::fit(res.rect, &rects, self.zoom, self.pan);
        let view = self.dragging.map_or(fitted, |d| d.2);
        let hit = |pt: Pos2| rects.iter().rposition(|r| view.map(*r).contains(pt));
        let pointer = res.interact_pointer_pos();
        if res.clicked() || res.secondary_clicked() {
            if let Some(i) = pointer.and_then(hit) {
                self.selected = i;
            }
        }
        if res.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pt) = ui.input(|i| i.pointer.press_origin()) {
                if let Some(i) = hit(pt) {
                    self.selected = i;
                    self.dragging = Some((i, pt - view.map(rects[i]).min, view));
                }
            }
        }
        if res.dragged_by(egui::PointerButton::Middle) || (res.dragged() && self.dragging.is_none())
        {
            self.pan += res.drag_delta();
        }
        if let Some((i, offset, held)) = self.dragging {
            if let (Some(pt), Some(screen)) = (pointer, cfg.screens.get_mut(i)) {
                let pos = (pt - offset - held.origin) / held.scale;
                let x = (pos.x / 10.).round() as i32 * 10;
                let y = (pos.y / 10.).round() as i32 * 10;
                if (screen.position.x, screen.position.y) != (x, y) {
                    screen.position.x = x;
                    screen.position.y = y;
                    relink(cfg);
                }
            }
            if res.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                self.dragging = None;
            }
        }
        // Do not retain a rectangle or a drag index across deletion.
        let mut delete = false;
        let i = self.selection(cfg.screens.len());
        if let Some(s) = cfg.screens.get(i) {
            res.context_menu(|ui| {
                ui.label(&s.name);
                if ui
                    .add_enabled(
                        s.name != cfg.server_name,
                        egui::Button::new("Remove screen"),
                    )
                    .clicked()
                {
                    delete = true;
                    ui.close_menu();
                }
            });
        }
        if delete {
            self.remove(cfg, i);
        }
        paint(&p, res.rect, cfg, view, Some(self.selected), None);
    }
}

pub fn preview(ui: &mut Ui, cfg: &Config, active: Option<&str>) {
    let h = (ui.available_width() * 0.26).clamp(136., 192.);
    let (res, p) = ui.allocate_painter(vec2(ui.available_width(), h), Sense::hover());
    let view = View::fit(res.rect, &geometry(cfg), 1., Vec2::ZERO);
    paint(&p, res.rect, cfg, view, None, active);
}

fn paint(
    p: &egui::Painter,
    canvas: Rect,
    cfg: &Config,
    view: View,
    selected: Option<usize>,
    active: Option<&str>,
) {
    p.rect_filled(canvas, 12., RAIL);
    let mut x = canvas.left() + 12.;
    while x < canvas.right() - 4. {
        let mut y = canvas.top() + 12.;
        while y < canvas.bottom() - 4. {
            p.circle_filled(egui::pos2(x, y), 1., C::from_rgb(53, 61, 94));
            y += 20.;
        }
        x += 20.;
    }
    let rects: Vec<_> = geometry(cfg).iter().map(|r| view.map(*r)).collect();
    for (i, (s, r)) in cfg.screens.iter().zip(&rects).enumerate() {
        let local = s.name == cfg.server_name;
        let color = if local {
            LILAC
        } else {
            C::from_rgb(139, 192, 255)
        };
        let stroke = if selected == Some(i) { C::WHITE } else { color };
        p.rect(
            *r,
            7.,
            if local {
                C::from_rgb(65, 57, 131)
            } else {
                C::from_rgb(40, 65, 108)
            },
            Stroke::new(2.0_f32, stroke),
        );
        if r.width() < 18. || r.height() < 14. {
            continue;
        }
        let tile = p.with_clip_rect(r.shrink(3.));
        if s.monitors.len() > 1 {
            let x = s.monitors.iter().map(|m| m.x).min().unwrap_or(0);
            let y = s.monitors.iter().map(|m| m.y).min().unwrap_or(0);
            for m in &s.monitors {
                let scale = view.scale / MONITOR_SCALE;
                let screen = Rect::from_min_size(
                    r.min + vec2((m.x - x) as f32, (m.y - y) as f32) * scale,
                    vec2(m.w as f32, m.h as f32) * scale,
                );
                tile.rect_stroke(screen.shrink(2.), 3., Stroke::new(1.0_f32, color));
                if m.primary {
                    tile.circle_filled(screen.right_top() + vec2(-9., 9.), 3., MINT);
                }
            }
        }
        if r.height() > 55. {
            tile.text(
                r.center() - vec2(0., 11.),
                Align2::CENTER_CENTER,
                if active == Some(s.name.as_str()) {
                    "Pointer here"
                } else if local {
                    "This computer"
                } else {
                    "Computer"
                },
                FontId::proportional(12.),
                if active == Some(s.name.as_str()) {
                    MINT
                } else {
                    color
                },
            );
        }
        let font = FontId::proportional(
            (r.width() / (s.name.chars().count().max(1) as f32 * 0.62)).clamp(11., 17.),
        );
        tile.text(
            r.center() + vec2(0., if r.height() > 55. { 10. } else { 0. }),
            Align2::CENTER_CENTER,
            &s.name,
            font,
            C::WHITE,
        );
    }
    for Link { from, to, side } in &cfg.links {
        let find = |name: &str| {
            cfg.screens
                .iter()
                .position(|s| s.name == name)
                .map(|i| rects[i])
        };
        if let (Some(a), Some(b)) = (find(from), find(to)) {
            let (start, end) = match side {
                Side::Right | Side::Left => {
                    let x = if *side == Side::Right {
                        a.right()
                    } else {
                        a.left()
                    };
                    (
                        egui::pos2(x, a.top().max(b.top())),
                        egui::pos2(x, a.bottom().min(b.bottom())),
                    )
                }
                Side::Up | Side::Down => {
                    let y = if *side == Side::Down {
                        a.bottom()
                    } else {
                        a.top()
                    };
                    (
                        egui::pos2(a.left().max(b.left()), y),
                        egui::pos2(a.right().min(b.right()), y),
                    )
                }
            };
            p.line_segment([start, end], Stroke::new(4.0_f32, MINT));
        }
    }
}
fn display_size(s: &Screen) -> Vec2 {
    if let Some((w, h)) = s.monitor_bbox() {
        Vec2::new(w as f32 / MONITOR_SCALE, h as f32 / MONITOR_SCALE)
    } else {
        Vec2::new(s.position.w as f32, s.position.h as f32)
    }
}

/// Walk all pairs and emit a directional link per adjacent edge.
/// `Config::generate_synergy_conf` adds the reverse, so we only emit the
/// "outgoing" side per pair.
fn derive_links(screens: &[synbad_config::Screen], rects: &[Rect]) -> Vec<synbad_config::Link> {
    let mut links = Vec::new();
    for i in 0..screens.len() {
        for j in 0..screens.len() {
            if i == j {
                continue;
            }
            let a = &rects[i];
            let b = &rects[j];
            // a.right shares b.left
            if (a.right() - b.left()).abs() < SNAP_PX
                && range_overlap(a.top(), a.bottom(), b.top(), b.bottom()) > 0.0
            {
                links.push(Link {
                    from: screens[i].name.clone(),
                    side: Side::Right,
                    to: screens[j].name.clone(),
                });
            } else if (a.bottom() - b.top()).abs() < SNAP_PX
                && range_overlap(a.left(), a.right(), b.left(), b.right()) > 0.0
            {
                links.push(Link {
                    from: screens[i].name.clone(),
                    side: Side::Down,
                    to: screens[j].name.clone(),
                });
            }
            // We deliberately skip Left/Up here — those are the reverse of
            // a Right/Down emitted by the partner. `generate_synergy_conf`
            // adds the reverse direction in the rendered .conf.
        }
    }
    links
}

fn range_overlap(a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    (a1.min(b1) - a0.max(b0)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk() -> Config {
        let mut cfg = Config::default();
        for (i, name) in ["Studio", "Travel"].into_iter().enumerate() {
            let mut screen = cfg.screens[0].clone();
            screen.name = name.to_owned();
            screen.position.x = (i as i32 + 1) * 160;
            cfg.screens.push(screen);
        }
        relink(&mut cfg);
        cfg
    }

    #[test]
    fn deleting_a_screen_keeps_geometry_selection_and_links_valid() {
        let mut cfg = desk();
        let mut editor = LayoutEditor::default();
        editor.select(2);
        editor.remove(&mut cfg, 1);
        assert_eq!(cfg.screens.len(), 2);
        assert!(cfg.links.is_empty());
        assert_eq!(editor.selection(2), 0);
        editor.remove(&mut cfg, 1);
        editor.remove(&mut cfg, 0);
        assert_eq!(cfg.screens.len(), 1);
        cfg.validate().unwrap();
        egui::__run_test_ui(|ui| editor.show(ui, &mut cfg));
    }

    #[test]
    fn placement_and_fit_work_with_negative_coordinates() {
        let mut cfg = desk();
        let mut editor = LayoutEditor::default();
        editor.select(2);
        editor.set_anchor(0);
        editor.place(&mut cfg, Side::Left);
        assert_eq!(cfg.screens[2].position.x, -160);
        assert_eq!(cfg.links.len(), 2);
        let canvas = Rect::from_min_size(Pos2::ZERO, vec2(480., 200.));
        let rects = geometry(&cfg);
        let view = View::fit(canvas, &rects, 1., Vec2::ZERO);
        for rect in rects {
            assert!(canvas.contains_rect(view.map(rect)));
        }
    }
}
