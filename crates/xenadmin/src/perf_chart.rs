//! The performance graphs' own pieces (this console's own; the original drew
//! every series as a line with a key on the right):
//!
//! - [`legend`]: the key under a graph, in columns as wide as the graph,
//!   with each series' newest value; the pointer on an entry brings its line
//!   forward and a click hides or shows it.
//! - [`CpuView`]: a CPU graph of many CPUs as their average with the band
//!   between the least and the most used ([`aggregate`]), as one small graph
//!   per CPU ([`per_cpu_grid`]) or as a heat map ([`heat_map`]).

use std::collections::{BTreeMap, HashSet};

use egui::{
    Color32, CornerRadius, Id, Rect, Role, Sense, Stroke, StrokeKind, TextStyle, TextWrapMode, Ui,
    WidgetInfo, WidgetText, pos2, vec2,
};

/// How a CPU graph of several CPUs shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CpuView {
    /// The CPUs' average, the band from the least to the most used CPU at
    /// each moment, and the busiest CPU of the period.
    #[default]
    Average,
    /// A small graph per CPU.
    PerCpu,
    /// A row per CPU, coloured by its use.
    HeatMap,
}

/// One line of a graph: its name, colour and the segments between gaps.
pub type Series = (String, Color32, Vec<Vec<[f64; 2]>>);

/// The newest value of a series, if it has one.
pub fn newest(series: &Series) -> Option<f64> {
    series.2.iter().rev().find_map(|s| s.last()).map(|p| p[1])
}

// ---- the average and its band ------------------------------------------------

/// The CPUs' average and range over time, in segments between gaps.
#[derive(Debug, Default, PartialEq)]
pub struct Aggregate {
    /// Per segment: the times, the least, the average and the most used.
    pub segments: Vec<AggregateSegment>,
    /// The series with the highest average over the period.
    pub busiest: Option<usize>,
}

#[derive(Debug, Default, PartialEq)]
pub struct AggregateSegment {
    pub times: Vec<f64>,
    pub min: Vec<f64>,
    pub mean: Vec<f64>,
    pub max: Vec<f64>,
}

impl Aggregate {
    /// The newest (least, average, most used) values.
    pub fn newest(&self) -> Option<(f64, f64, f64)> {
        let s = self.segments.last()?;
        let i = s.times.len().checked_sub(1)?;
        Some((s.min[i], s.mean[i], s.max[i]))
    }
}

/// The average, least and most of `lines` at each time any of them has a
/// point; a new segment starts where the times jump by more than twice and
/// a half their usual step (a gap in the data).
pub fn aggregate(lines: &[Series]) -> Aggregate {
    // time -> (sum, count, min, max)
    let mut at: BTreeMap<i64, (f64, usize, f64, f64)> = BTreeMap::new();
    let mut means: Vec<(f64, usize)> = vec![(0.0, 0); lines.len()];
    for (i, (_, _, segments)) in lines.iter().enumerate() {
        for p in segments.iter().flatten() {
            let e = at
                .entry(p[0] as i64)
                .or_insert((0.0, 0, f64::INFINITY, 0.0));
            e.0 += p[1];
            e.1 += 1;
            e.2 = e.2.min(p[1]);
            e.3 = e.3.max(p[1]);
            means[i].0 += p[1];
            means[i].1 += 1;
        }
    }
    let busiest = means
        .iter()
        .enumerate()
        .filter(|(_, (_, n))| *n > 0)
        .map(|(i, (sum, n))| (i, sum / *n as f64))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i);
    let times: Vec<i64> = at.keys().copied().collect();
    let step = usual_step(&times);
    let mut segments: Vec<AggregateSegment> = Vec::new();
    let mut previous: Option<i64> = None;
    for (t, (sum, n, min, max)) in at {
        let gap = previous.is_some_and(|p| step.is_some_and(|s| (t - p) as f64 > 2.5 * s as f64));
        if gap || segments.is_empty() {
            segments.push(AggregateSegment::default());
        }
        let s = segments.last_mut().expect("a segment");
        s.times.push(t as f64);
        s.min.push(min);
        s.mean.push(sum / n as f64);
        s.max.push(max);
        previous = Some(t);
    }
    Aggregate { segments, busiest }
}

/// The most common step between sorted `times` (the archive's interval).
fn usual_step(times: &[i64]) -> Option<i64> {
    let mut steps: Vec<i64> = times
        .windows(2)
        .map(|w| w[1] - w[0])
        .filter(|d| *d > 0)
        .collect();
    steps.sort_unstable();
    steps.get(steps.len() / 2).copied()
}

// ---- the key under a graph ---------------------------------------------------

/// How a key entry's swatch is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swatch {
    /// A line's colour.
    Line,
    /// A band's: the colour, lighter, with an outline.
    Band,
}

/// One entry of a graph's key.
pub struct LegendItem {
    /// What the graph's state calls it (hidden, under the pointer).
    pub key: String,
    pub name: String,
    pub color: Color32,
    pub swatch: Swatch,
    /// The newest value, already formatted (empty for none).
    pub value: String,
}

/// What a graph's key remembers between frames.
#[derive(Debug, Clone, Default)]
pub struct LegendState {
    pub hidden: HashSet<String>,
    /// The entry under the pointer.
    pub hovered: Option<String>,
}

impl LegendState {
    pub fn load(ui: &Ui, id: Id) -> Self {
        ui.data(|d| d.get_temp::<Self>(id)).unwrap_or_default()
    }

    pub fn shown(&self, key: &str) -> bool {
        !self.hidden.contains(key)
    }

    /// The colour and width to draw the series `key` with: the others are
    /// faded while an entry is under the pointer.
    pub fn style(&self, key: &str, color: Color32, width: f32) -> (Color32, f32) {
        match &self.hovered {
            Some(h) if h == key => (color, width + 1.0),
            Some(_) => (color.gamma_multiply(0.25), width),
            None => (color, width),
        }
    }
}

/// The key of a graph under it, `items` in columns of one width as wide as
/// the graph. The pointer on an entry brings its series forward (next
/// frame) and a click hides or shows it; the state is kept under `id`.
pub fn legend(ui: &mut Ui, id: Id, items: &[LegendItem]) {
    if items.is_empty() {
        return;
    }
    let mut state = LegendState::load(ui, id);
    let swatch = 10.0;
    let gap = 6.0;
    let row_height = ui.spacing().interact_size.y;
    let texts: Vec<String> = items
        .iter()
        .map(|i| {
            if i.value.is_empty() {
                i.name.clone()
            } else {
                format!("{}  {}", i.name, i.value)
            }
        })
        .collect();
    let widest = texts
        .iter()
        .map(|t| {
            WidgetText::from(t.as_str())
                .into_galley(
                    ui,
                    Some(TextWrapMode::Extend),
                    f32::INFINITY,
                    TextStyle::Small,
                )
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    let available = ui.available_width();
    let column = (widest + swatch + gap + 18.0)
        .clamp(110.0, 320.0)
        .min(available);
    let columns = ((available / column).floor() as usize).max(1);
    let column = available / columns as f32;
    let mut hovered = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        for (item, text) in items.iter().zip(&texts) {
            let (rect, response) = ui.allocate_exact_size(vec2(column, row_height), Sense::click());
            let shown = state.shown(&item.key);
            response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, shown, &item.name));
            if response.clicked() && !state.hidden.remove(&item.key) {
                state.hidden.insert(item.key.clone());
            }
            if response.hovered() {
                hovered = Some(item.key.clone());
            }
            let response = response.on_hover_text(text.as_str());
            let visuals = ui.visuals();
            let painter = ui.painter();
            let sw = Rect::from_center_size(
                pos2(rect.left() + swatch / 2.0 + 1.0, rect.center().y),
                vec2(swatch, swatch),
            );
            let radius = CornerRadius::same(2);
            match (shown, item.swatch) {
                (true, Swatch::Line) => painter.rect_filled(sw, radius, item.color),
                (true, Swatch::Band) => painter.rect(
                    sw,
                    radius,
                    item.color.gamma_multiply(0.35),
                    Stroke::new(1.0, item.color),
                    StrokeKind::Inside,
                ),
                (false, _) => painter.rect_stroke(
                    sw,
                    radius,
                    Stroke::new(1.0, item.color),
                    StrokeKind::Inside,
                ),
            };
            let color = if !shown {
                visuals.weak_text_color()
            } else if response.hovered() {
                visuals.strong_text_color()
            } else {
                visuals.text_color()
            };
            let galley = WidgetText::from(text.as_str()).into_galley(
                ui,
                Some(TextWrapMode::Truncate),
                (column - swatch - gap - 8.0).max(1.0),
                TextStyle::Small,
            );
            let pos = pos2(sw.right() + gap, rect.center().y - galley.size().y / 2.0);
            ui.painter().galley(pos, galley, color);
        }
    });
    if hovered != state.hovered {
        state.hovered = hovered;
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(id, state));
}

// ---- one graph per CPU -------------------------------------------------------

/// A small graph per series, in a grid as wide as the space: each with its
/// name, its newest value (`value`) and its line from `from` to `to` on a
/// scale up to `top`.
pub fn per_cpu_grid(
    ui: &mut Ui,
    lines: &[Series],
    from: f64,
    to: f64,
    top: f64,
    value: impl Fn(f64) -> String,
) {
    let available = ui.available_width();
    let gap = 6.0;
    let columns = ((available + gap) / (150.0 + gap)).floor().max(1.0) as usize;
    let width = (available - gap * (columns - 1) as f32) / columns as f32;
    let height = 54.0;
    let color = crate::theme::series(ui.visuals(), 0);
    for row in lines.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for series in row {
                let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                let now = newest(series).map(&value).unwrap_or_default();
                response.widget_info(|| WidgetInfo::labeled(Role::Group, true, &series.0));
                let response = response.on_hover_text(format!("{}  {now}", series.0));
                let visuals = ui.visuals();
                let painter = ui.painter();
                painter.rect_stroke(
                    rect,
                    4.0,
                    visuals.widgets.noninteractive.bg_stroke,
                    StrokeKind::Inside,
                );
                let small = |text: &str| {
                    WidgetText::from(text).into_galley(
                        ui,
                        Some(TextWrapMode::Truncate),
                        width / 2.0,
                        TextStyle::Small,
                    )
                };
                let name = small(&series.0);
                let figure = small(&now);
                painter.galley(
                    rect.min + vec2(6.0, 3.0),
                    name.clone(),
                    visuals.weak_text_color(),
                );
                painter.galley(
                    pos2(rect.right() - 6.0 - figure.size().x, rect.top() + 3.0),
                    figure,
                    if response.hovered() {
                        visuals.strong_text_color()
                    } else {
                        visuals.text_color()
                    },
                );
                let area = Rect::from_min_max(
                    pos2(rect.left() + 4.0, rect.top() + 6.0 + name.size().y),
                    pos2(rect.right() - 4.0, rect.bottom() - 4.0),
                );
                let span = (to - from).max(1.0);
                let point = |p: &[f64; 2]| {
                    pos2(
                        area.left() + ((p[0] - from) / span) as f32 * area.width(),
                        area.bottom()
                            - (p[1] / top.max(1e-9)).clamp(0.0, 1.0) as f32 * area.height(),
                    )
                };
                for segment in &series.2 {
                    let points: Vec<_> = segment.iter().map(point).collect();
                    painter.add(egui::Shape::line(points, Stroke::new(1.2, color)));
                }
            }
        });
        ui.add_space(gap);
    }
}

// ---- the heat map ------------------------------------------------------------

/// `lines` on a regular grid of `step`-second columns from `from` to `to`:
/// one row per series, the first series first, `NaN` where a series has no
/// point.
pub fn heat_rows(lines: &[Series], from: f64, to: f64, step: f64) -> (Vec<Vec<f64>>, usize) {
    let step = step.max(1.0);
    let columns = (((to - from) / step).ceil() as usize).max(1);
    let rows = lines
        .iter()
        .map(|(_, _, segments)| {
            let mut row = vec![f64::NAN; columns];
            for p in segments.iter().flatten() {
                let c = ((p[0] - from) / step).floor();
                if c >= 0.0 && (c as usize) < columns {
                    row[c as usize] = p[1];
                }
            }
            row
        })
        .collect();
    (rows, columns)
}

/// The step of `lines`' points (the archive's interval), in seconds.
pub fn lines_step(lines: &[Series]) -> f64 {
    let times: Vec<i64> = lines
        .iter()
        .flat_map(|l| l.2.iter().flatten())
        .map(|p| p[0] as i64)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    usual_step(&times).unwrap_or(5) as f64
}

/// The heat map's colour for `v` of `top`: `base` from nearly clear to
/// solid; nothing for no value.
pub fn heat_color(base: Color32, v: f64, top: f64) -> Color32 {
    if !v.is_finite() {
        return Color32::TRANSPARENT;
    }
    let strength = 0.06 + 0.94 * (v / top.max(1e-9)).clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        base.r(),
        base.g(),
        base.b(),
        (strength * 255.0).round() as u8,
    )
}

/// The heat map's key: from empty to full, with what they mean.
pub fn heat_key(ui: &mut Ui, base: Color32, low: &str, high: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(low).small().weak());
        let (rect, _) = ui.allocate_exact_size(vec2(120.0, 8.0), Sense::hover());
        let steps = 24;
        let w = rect.width() / steps as f32;
        for i in 0..steps {
            let r = Rect::from_min_size(
                pos2(rect.left() + i as f32 * w, rect.top()),
                vec2(w + 0.5, rect.height()),
            );
            ui.painter()
                .rect_filled(r, 0.0, heat_color(base, i as f64, (steps - 1) as f64));
        }
        ui.label(egui::RichText::new(high).small().weak());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(name: &str, points: &[(f64, f64)]) -> Series {
        (
            name.to_owned(),
            Color32::RED,
            vec![points.iter().map(|&(t, v)| [t, v]).collect()],
        )
    }

    #[test]
    fn the_average_its_band_and_the_busiest_cpu() {
        let lines = [
            series("CPU 0", &[(0.0, 10.0), (5.0, 20.0), (10.0, 30.0)]),
            series("CPU 1", &[(0.0, 50.0), (5.0, 60.0), (10.0, 90.0)]),
        ];
        let a = aggregate(&lines);
        assert_eq!(a.segments.len(), 1);
        let s = &a.segments[0];
        assert_eq!(s.times, [0.0, 5.0, 10.0]);
        assert_eq!(s.min, [10.0, 20.0, 30.0]);
        assert_eq!(s.mean, [30.0, 40.0, 60.0]);
        assert_eq!(s.max, [50.0, 60.0, 90.0]);
        assert_eq!(a.busiest, Some(1));
        assert_eq!(a.newest(), Some((30.0, 60.0, 90.0)));
    }

    #[test]
    fn a_gap_in_the_data_starts_a_new_segment() {
        let lines = [series(
            "CPU 0",
            &[
                (0.0, 1.0),
                (5.0, 1.0),
                (10.0, 1.0),
                (60.0, 1.0),
                (65.0, 1.0),
            ],
        )];
        let a = aggregate(&lines);
        assert_eq!(a.segments.len(), 2);
        assert_eq!(a.segments[1].times, [60.0, 65.0]);
    }

    #[test]
    fn heat_rows_put_points_on_a_regular_grid() {
        let lines = [
            series("CPU 0", &[(0.0, 10.0), (5.0, 20.0)]),
            series("CPU 1", &[(10.0, 30.0)]),
        ];
        assert_eq!(lines_step(&lines), 5.0);
        let (rows, columns) = heat_rows(&lines, 0.0, 15.0, 5.0);
        assert_eq!(columns, 3);
        assert_eq!(rows[0][..2], [10.0, 20.0]);
        assert!(rows[0][2].is_nan());
        assert!(rows[1][0].is_nan() && rows[1][1].is_nan());
        assert_eq!(rows[1][2], 30.0);
        assert_eq!(
            heat_color(Color32::BLUE, f64::NAN, 100.0),
            Color32::TRANSPARENT
        );
        assert!(
            heat_color(Color32::BLUE, 100.0, 100.0).a()
                > heat_color(Color32::BLUE, 10.0, 100.0).a()
        );
    }
}
