//! The page's one stylesheet, inline. The system's own fonts, no import: the
//! page opens from disk and from a CI artifact alike. Light and dark each
//! have their own steps; the band ramp is one hue, from the surface outward as bands rise.
pub(super) const CSS: &str = "
:root { color-scheme: light dark;
  --surface: #ffffff; --raised: #f6f6f6; --rule: #e2e2e2; --text: #191919; --muted: #666666;
  --bar: #257de0; --track: #efefef; --up: #257de0; --down: #ec4647; --lines: #8a8a8a;
  --b0: #84b9f3; --b1: #519ced; --b2: #257de0; --b3: #1b64be; --b4: #0e3d7e; }
@media (prefers-color-scheme: dark) { :root {
  --surface: #191919; --raised: #222222; --rule: #383838; --text: #efefef; --muted: #9c9c9c;
  --bar: #338ced; --track: #2c2c2c; --up: #338ced; --down: #eb6263; --lines: #8a8a8a;
  --b0: #1757ac; --b1: #2370cd; --b2: #338ced; --b3: #6aabf1; --b4: #b6d5f8; } }
* { box-sizing: border-box; }
body { margin: 0; background: var(--surface); color: var(--text);
  font: 14px/1.45 system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif; }
main { max-width: 1120px; margin: 0 auto; padding: 24px 20px 48px; }
h1 { font-size: 24px; margin: 0 0 4px; }
h2 { font-size: 18px; margin: 36px 0 8px; padding-top: 12px; border-top: 1px solid var(--rule); }
h3 { font-size: 15px; margin: 8px 0; }
p { margin: 4px 0 12px; } .lede, .none, footer { color: var(--muted); }
code { font: 12.5px/1.3 ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; overflow-wrap: anywhere; }
code.id { font-size: 11.5px; }
table { border-collapse: collapse; margin: 8px 0 20px; font-variant-numeric: tabular-nums; }
caption { text-align: left; font-weight: 600; padding: 4px 0; }
th, td { padding: 4px 10px 4px 0; border-bottom: 1px solid var(--rule); text-align: left; vertical-align: top; }
thead th { color: var(--muted); font-weight: 600; font-size: 12.5px; }
.n { text-align: right; padding-left: 12px; }
.absent { color: var(--muted); font-style: italic; }
.multiples { display: flex; flex-wrap: wrap; gap: 8px 28px; }
.chart { margin: 0; } .chart figcaption { font-weight: 600; font-size: 13px; }
.pair { display: flex; flex-wrap: wrap; align-items: flex-start; gap: 0 40px; } .pair > * { min-width: 0; }
svg text { font: 12px system-ui, -apple-system, 'Segoe UI', sans-serif; fill: var(--text); }
svg text.name { fill: var(--muted); }
.bar { fill: var(--bar); } .track { fill: var(--track); } .axis { stroke: var(--rule); stroke-width: 1; }
.up { fill: var(--up); } .down { fill: var(--down); } .lines { fill: var(--lines); }
.b0 { fill: var(--b0); background: var(--b0); } .b1 { fill: var(--b1); background: var(--b1); }
.b2 { fill: var(--b2); background: var(--b2); } .b3 { fill: var(--b3); background: var(--b3); }
.b4 { fill: var(--b4); background: var(--b4); }
.legend { list-style: none; padding: 0; margin: 4px 0 8px; display: flex; flex-wrap: wrap; gap: 4px 14px; }
.legend li { display: flex; align-items: center; gap: 6px; font-size: 12.5px; }
.swatch { display: inline-block; width: 12px; height: 12px; border-radius: 3px; }
.stacked { display: block; margin: 4px 0 4px; max-width: 100%; height: auto; }
details { margin: 8px 0; padding: 4px 12px; background: var(--raised); border-radius: 6px; }
summary { cursor: pointer; font-weight: 600; padding: 4px 0; }
footer { margin-top: 40px; padding-top: 12px; border-top: 1px solid var(--rule); font-size: 12.5px; }
@media print { details { background: none; } }
";
