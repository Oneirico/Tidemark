//! The page's charts, inline SVG drawn as strings. Geometry lives in
//! attributes; the only text a chart shows is a round's name, a band and a
//! value as the JSON writes it — never an axis tick or a share worked out
//! here. Each chart's numbers are also in the table beside it.
use super::{band_label, esc};
use crate::engine::overview::Band;

/// Roughly a character of the page's 12px chart text, for sizing a label's slot.
const CHAR: usize = 7;

pub(super) struct Bar<'a> {
    pub name: &'a str,
    /// `None` for a JSON null: no bar, and a dash.
    pub value: Option<f64>,
    pub label: String,
}

/// One bar per round, its value above it: a small multiple, one measure each.
/// `max` fixes the scale (health's 10); otherwise the largest value fills it.
pub(super) fn round_bars(title: &str, bars: &[Bar], max: Option<f64>) -> String {
    let (top, plot, foot) = (18.0, 84.0, 22.0);
    let slots: Vec<usize> = bars.iter().map(|b| (b.name.chars().count() * CHAR + 12).max(52)).collect();
    let width: usize = slots.iter().sum::<usize>() + 8;
    let height = top + plot + foot;
    let scale = max.unwrap_or_else(|| bars.iter().filter_map(|b| b.value).fold(0.0, f64::max));
    let mut s = format!(
        "<figure class=\"chart\"><figcaption>{title}</figcaption>\
         <svg viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" role=\"img\" aria-label=\"{title}\">"
    );
    let mut x = 4.0;
    for (bar, slot) in bars.iter().zip(&slots) {
        let mid = x + *slot as f64 / 2.0;
        let h = match bar.value {
            Some(v) if scale > 0.0 => (v / scale).clamp(0.0, 1.0) * plot,
            _ => 0.0,
        };
        s.push_str(&format!("<g><title>{}: {}</title>", esc(bar.name), bar.label));
        if h > 0.0 {
            s.push_str(&format!(
                "<rect class=\"bar\" x=\"{:.1}\" y=\"{:.1}\" width=\"24\" height=\"{h:.1}\" rx=\"3\"/>",
                mid - 12.0,
                top + plot - h
            ));
        }
        s.push_str(&format!(
            "<text class=\"value\" x=\"{mid:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{}</text>\
             <text class=\"name\" x=\"{mid:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{}</text></g>",
            top + plot - h - 5.0,
            bar.label,
            top + plot + 15.0,
            esc(bar.name)
        ));
        x += *slot as f64;
    }
    s.push_str(&format!(
        "<line class=\"axis\" x1=\"4\" x2=\"{:.1}\" y1=\"{:.1}\" y2=\"{:.1}\"/></svg></figure>",
        width as f64 - 4.0,
        top + plot,
        top + plot
    ));
    s
}

pub(super) struct Stack<'a> {
    pub name: &'a str,
    pub bands: &'a [Band],
}

/// The bands' swatches, in order; the ramp runs light to dark as the bands rise.
pub(super) fn legend(labels: &[String]) -> String {
    let items: String =
        labels.iter().enumerate().map(|(i, l)| format!("<li><span class=\"swatch b{i}\"></span>{l}</li>")).collect();
    format!("<ul class=\"legend\">{items}</ul>")
}

/// One bar per round, split by band: where each round's functions sit.
pub(super) fn stacked(stacks: &[Stack]) -> String {
    let (row, track) = (26.0, 320.0);
    let label = stacks.iter().map(|s| s.name.chars().count() * CHAR + 12).max().unwrap_or(0) as f64;
    let width = label + track + 4.0;
    let height = row * stacks.len() as f64 + 4.0;
    let mut s = format!(
        "<svg class=\"stacked\" viewBox=\"0 0 {width:.0} {height:.0}\" width=\"{width:.0}\" height=\"{height:.0}\" \
         role=\"img\" aria-label=\"Functions per band, one bar per round\">"
    );
    for (i, stack) in stacks.iter().enumerate() {
        let y = 4.0 + row * i as f64;
        s.push_str(&format!(
            "<text class=\"name\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\">{}</text>",
            label - 8.0,
            y + 13.0,
            esc(stack.name)
        ));
        let total: usize = stack.bands.iter().map(|b| b.functions).sum();
        if total == 0 {
            s.push_str(&format!(
                "<rect class=\"track\" x=\"{label:.1}\" y=\"{y:.1}\" width=\"{track:.1}\" height=\"18\" rx=\"3\"/>"
            ));
            continue;
        }
        let mut x = label;
        for (b, band) in stack.bands.iter().enumerate().filter(|(_, band)| band.functions > 0) {
            let w = band.functions as f64 / total as f64 * track;
            s.push_str(&format!(
                "<rect class=\"b{b}\" x=\"{x:.1}\" y=\"{y:.1}\" width=\"{:.1}\" height=\"18\" rx=\"2\">\
                 <title>{}, {}: {}</title></rect>",
                (w - 2.0).max(1.0),
                esc(stack.name),
                band_label(band),
                band.functions
            ));
            x += w;
        }
    }
    s + "</svg>"
}

/// A move from the centre line, to scale with the list's largest. Health
/// has a direction (up is better); code lines only a size.
pub(super) fn diverging(value: f64, reach: f64, health: bool) -> String {
    let (centre, arm) = (60.0, 56.0);
    let len = if reach > 0.0 { (value.abs() / reach).min(1.0) * arm } else { 0.0 };
    let x = if value < 0.0 { centre - len } else { centre };
    let class = match (health, value < 0.0) {
        (false, _) => "lines",
        (true, false) => "up",
        (true, true) => "down",
    };
    format!(
        "<svg class=\"move\" viewBox=\"0 0 120 14\" width=\"120\" height=\"14\" aria-hidden=\"true\">\
         <rect class=\"{class}\" x=\"{x:.1}\" y=\"2\" width=\"{len:.1}\" height=\"10\" rx=\"2\"/>\
         <line class=\"axis\" x1=\"60\" x2=\"60\" y1=\"0\" y2=\"14\"/></svg>"
    )
}
