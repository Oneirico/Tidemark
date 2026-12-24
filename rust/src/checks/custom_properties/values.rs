//! A value in one spelling, so that two ways to write it are equal, and what
//! a property is for, so that a token is suggested only where it belongs.

/// What a property takes its value for. `8px` of padding and `8px` of corner
/// are equal and are not the same choice.
pub type Group = &'static str;

/// Each property a token is suggested for, by the whole name or, with `*`, by
/// how it begins; the first that fits.
const GROUPS: &[(Group, &[&str])] = &[
    ("type", &["fontSize"]),
    ("leading", &["lineHeight"]),
    ("order", &["zIndex"]),
    ("text", &["color", "textFillColor", "caretColor"]),
    ("paint", &["fill", "stroke", "stopColor"]),
    ("gap", &["gap", "rowGap", "columnGap"]),
    ("padding", &["padding*"]),
    ("margin", &["margin*"]),
    ("place", &["top", "left", "right", "bottom", "inset*"]),
    ("extent", &["width", "height", "minWidth", "maxWidth", "minHeight", "maxHeight"]),
    ("ground", &["background*"]),
    ("line", &["border*", "outline*", "columnRule*"]),
    ("shadow", &["boxShadow", "textShadow", "filter"]),
];

/// The group of `property`, in camelCase; none for one no token is suggested for.
pub fn group(property: &str) -> Option<Group> {
    let name = property.strip_prefix("Webkit").map_or_else(|| property.to_owned(), lower_first);
    if name.ends_with("Radius") {
        return Some("corner");
    }
    let fits = |pattern: &&str| match pattern.strip_suffix('*') {
        Some(beginning) => name.starts_with(beginning),
        None => name == **pattern,
    };
    GROUPS.iter().find(|(_, names)| names.iter().any(fits)).map(|(group, _)| *group)
}

fn lower_first(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map(|c| c.to_ascii_lowercase()).into_iter().chain(chars).collect()
}

/// `part` in one spelling: `#FFF`, `white` and `rgb(255 255 255)` are all
/// `#ffffffff`, `.50rem` is `0.5rem`. None for what is no single colour,
/// length or number. A length keeps its unit: what `1rem` is in `px` is the
/// page's to say.
pub fn normal(part: &str) -> Option<String> {
    let part = part.trim().to_ascii_lowercase();
    if let Some(hex) = part.strip_prefix('#') {
        return hex_colour(hex);
    }
    match part.as_str() {
        "white" => return hex_colour("fff"),
        "black" => return hex_colour("000"),
        _ => {}
    }
    if let Some((name, arguments)) = part.strip_suffix(')').and_then(|p| p.split_once('(')) {
        return call(name, arguments);
    }
    let unit = part.trim_start_matches(|c: char| c.is_ascii_digit() || "+-.".contains(c));
    let number: f64 = part.strip_suffix(unit)?.parse().ok()?;
    matches!(unit, "" | "px" | "rem" | "em" | "pt").then(|| format!("{number}{unit}"))
}

/// `fff`, `ffff`, `ffffff` or `ffffffff`, with its alpha.
fn hex_colour(hex: &str) -> Option<String> {
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let long = if hex.len() < 6 { hex.chars().flat_map(|c| [c, c]).collect() } else { hex.to_owned() };
    match long.len() {
        6 => Some(format!("#{long}ff")),
        8 => Some(format!("#{long}")),
        _ => None,
    }
}

/// `rgb(…)` as a hex colour; `hsl(…)` with its numbers in one spelling, equal
/// only to another `hsl(…)`: what it rounds to in hex is the browser's.
fn call(name: &str, arguments: &str) -> Option<String> {
    let parts: Vec<&str> =
        arguments.split(|c: char| c.is_whitespace() || c == ',' || c == '/').filter(|p| !p.is_empty()).collect();
    let (colour, alpha) = match parts.as_slice() {
        [a, b, c] => ([*a, *b, *c], 1.0),
        [a, b, c, alpha] => ([*a, *b, *c], share(alpha)?),
        _ => return None,
    };
    let alpha = byte(alpha * 255.0)?;
    match name {
        "rgb" | "rgba" => {
            let channel = |p: &str| match p.strip_suffix('%') {
                Some(_) => byte(share(p)? * 255.0),
                None => byte(p.parse().ok()?),
            };
            let [r, g, b] = colour.map(channel);
            Some(format!("#{:02x}{:02x}{:02x}{alpha:02x}", r?, g?, b?))
        }
        "hsl" | "hsla" => {
            let [hue, saturation, light] = colour;
            let hue: f64 = hue.trim_end_matches("deg").parse().ok()?;
            Some(format!("hsl({hue} {} {} {alpha:02x})", share(saturation)?, share(light)?))
        }
        _ => None,
    }
}

/// `50%` and `.5` as 0.5.
fn share(part: &str) -> Option<f64> {
    match part.strip_suffix('%') {
        Some(percent) => percent.parse::<f64>().ok().map(|p| p / 100.0),
        None => part.parse().ok(),
    }
}

fn byte(value: f64) -> Option<u8> {
    let rounded = value.round();
    (0..=u8::MAX).find(|b| f64::from(*b).total_cmp(&rounded).is_eq())
}
