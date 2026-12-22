//! Relative color resolution, ported from
//! `src/renderer/helpers/relativeColorPolyfill.js`.
//!
//! Caller boundary: the caller owns the DOM side of the polyfill
//! (feature detection, observing theme scopes, reading computed
//! styles) and resolving color names or other engine colors through
//! a probe element. This module owns the pure part: evaluating
//! `rgb(from …)` and `oklch(from …)` whose origin color is in a
//! computed-style format (`rgb()`, `oklch()`, `color(srgb …)` or
//! hex), the sRGB/OKLCH conversions, and channel expressions
//! (`calc()`, `min()`, `max()`, `clamp()`, `round()`, `abs()`,
//! `sign()`, percentages, angle units and channel keywords).

/// Whether the engine needs the polyfill, given the caller's
/// `CSS.supports('color', 'rgb(from red r g b)')` result. Without a
/// CSS interface the JavaScript counts support as present.
#[must_use]
pub fn supports_relative_colors(css_present: bool, css_supports: bool) -> bool {
    !css_present || css_supports
}

fn to_linear(value: f64) -> f64 {
    let magnitude = value.abs();
    let linear = if magnitude <= 0.04045 {
        magnitude / 12.92
    } else {
        ((magnitude + 0.055) / 1.055).powf(2.4)
    };
    value.signum() * linear
}

fn from_linear(value: f64) -> f64 {
    let magnitude = value.abs();
    let gamma = if magnitude <= 0.0031308 {
        magnitude * 12.92
    } else {
        1.055 * magnitude.powf(1.0 / 2.4) - 0.055
    };
    value.signum() * gamma
}

/// sRGB channels (0 to 1, possibly outside) to OKLCH lightness,
/// chroma and hue in degrees. An achromatic color has no hue, which
/// relative colors read as 0.
#[must_use]
pub fn srgb_to_oklch(r: f64, g: f64, b: f64) -> [f64; 3] {
    let (lr, lg, lb) = (to_linear(r), to_linear(g), to_linear(b));
    let l = (0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb).cbrt();
    let m = (0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb).cbrt();
    let s = (0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb).cbrt();
    let lightness = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let b_axis = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    let chroma = a.hypot(b_axis);
    let hue = if chroma < 1e-4 {
        0.0
    } else {
        (b_axis.atan2(a) * 180.0 / std::f64::consts::PI + 360.0) % 360.0
    };
    [lightness, chroma, hue]
}

/// OKLCH to sRGB channels (0 to 1, possibly outside).
#[must_use]
pub fn oklch_to_srgb(lightness: f64, chroma: f64, hue: f64) -> [f64; 3] {
    let radians = hue * std::f64::consts::PI / 180.0;
    let a = chroma * radians.cos();
    let b = chroma * radians.sin();
    let l = (lightness + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (lightness - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (lightness - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        from_linear(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
        from_linear(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
        from_linear(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s),
    ]
}

fn to_degrees(value: f64, text: &str) -> f64 {
    let unit: String = text
        .chars()
        .rev()
        .take_while(char::is_ascii_alphabetic)
        .collect::<String>()
        .chars()
        .rev()
        .collect::<String>()
        .to_lowercase();
    match unit.as_str() {
        "rad" => value * 180.0 / std::f64::consts::PI,
        "turn" => value * 360.0,
        "grad" => value * 0.9,
        _ => value,
    }
}

fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let rounded = (value * 1e6).round() / 1e6;
    if rounded == 0.0 {
        "0".to_string()
    } else {
        format!("{rounded}")
    }
}

/// Splits at whitespace and slashes outside parentheses.
fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut current = String::new();
    for character in text.chars() {
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 && (character.is_whitespace() || character == '/') {
            if !current.is_empty() {
                parts.push(std::mem::take(&mut current));
            }
            if character == '/' {
                parts.push("/".to_string());
            }
            continue;
        }
        current.push(character);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn find_closing_parenthesis(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (index, character) in text.char_indices().skip_while(|(index, _)| *index < open) {
        match character {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// The formats `getComputedStyle()` returns, and the ones this
/// writes, as sRGB channels 0 to 1 (possibly outside) and alpha.
/// Named colors and other engine formats are the caller's probe.
#[must_use]
pub fn parse_computed_color(text: &str) -> Option<[f64; 4]> {
    let trimmed = text.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        if !(3..=8).contains(&hex.len())
            || hex.len() == 5
            || hex.len() == 7
            || !hex.chars().all(|c| c.is_ascii_hexdigit())
        {
            return None;
        }
        let digits: Vec<String> = if hex.len() <= 4 {
            hex.chars().map(|digit| format!("{digit}{digit}")).collect()
        } else {
            (0..hex.len())
                .step_by(2)
                .map(|i| hex[i..i + 2].to_string())
                .collect()
        };
        let values: Vec<f64> = digits
            .iter()
            .map(|digit| f64::from(u8::from_str_radix(digit, 16).unwrap_or(0)))
            .collect();
        return Some([
            values[0] / 255.0,
            values[1] / 255.0,
            values[2] / 255.0,
            values.get(3).copied().unwrap_or(255.0) / 255.0,
        ]);
    }
    let open = trimmed.find('(')?;
    if !trimmed.ends_with(')')
        || trimmed[open..].contains(['(', ')']) && trimmed.matches('(').count() != 1
    {
        return None;
    }
    let name = trimmed[..open].trim().to_lowercase();
    if !matches!(name.as_str(), "rgb" | "rgba" | "oklch" | "color") {
        return None;
    }
    let body = &trimmed[open + 1..trimmed.len() - 1];
    if body.contains(['(', ')']) {
        return None;
    }
    let mut parts: Vec<&str> = body
        .split(|c: char| c.is_whitespace() || c == ',' || c == '/')
        .filter(|part| !part.is_empty())
        .collect();
    if name == "color" {
        if parts.first() != Some(&"srgb") {
            return None;
        }
        parts.remove(0);
    }
    let mut numbers = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if *part == "none" {
            numbers.push(0.0);
            continue;
        }
        let numeric: String = part
            .chars()
            .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
            .collect();
        // parseFloat reads a leading number; a part with none is NaN.
        let value: f64 = numeric.parse().ok()?;
        numbers.push(if name == "oklch" && index == 2 {
            to_degrees(value, part)
        } else if !part.ends_with('%') {
            value
        } else if index == 3 {
            value / 100.0
        } else if name == "oklch" {
            value / 100.0 * if index == 0 { 1.0 } else { 0.4 }
        } else {
            value / 100.0 * if name == "color" { 1.0 } else { 255.0 }
        });
    }
    if numbers.len() < 3 || numbers.iter().any(|value| value.is_nan()) {
        return None;
    }
    let alpha = numbers.get(3).copied().unwrap_or(1.0);
    Some(match name.as_str() {
        "oklch" => {
            let [r, g, b] = oklch_to_srgb(numbers[0], numbers[1], numbers[2]);
            [r, g, b, alpha]
        }
        "color" => [numbers[0], numbers[1], numbers[2], alpha],
        _ => [
            numbers[0] / 255.0,
            numbers[1] / 255.0,
            numbers[2] / 255.0,
            alpha,
        ],
    })
}

fn tokenize(text: &str) -> Option<Vec<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens: Vec<String> = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        while index < chars.len() && chars[index].is_whitespace() {
            index += 1;
        }
        if index >= chars.len() {
            break;
        }
        let start = index;
        let ch = chars[index];
        // Function name: letters and hyphens ending in '('.
        if ch.is_ascii_alphabetic() || ch == '-' {
            let mut end = index;
            while end < chars.len() && (chars[end].is_ascii_alphabetic() || chars[end] == '-') {
                end += 1;
            }
            if end < chars.len() && chars[end] == '(' && end > index {
                tokens.push(chars[index..=end].iter().collect());
                index = end + 1;
                continue;
            }
        }
        // Number, possibly signed, with a % or unit suffix. A sign
        // directly before a number belongs to it only where an
        // operand starts; elsewhere it is the operator.
        let signed = ch == '-'
            && chars
                .get(index + 1)
                .is_some_and(|c| c.is_ascii_digit() || *c == '.');
        let unsigned = ch.is_ascii_digit()
            || (ch == '.' && chars.get(index + 1).is_some_and(char::is_ascii_digit));
        let number_start = (signed || unsigned).then_some(index);
        if let Some(mut end) = number_start {
            if chars[end] == '-' {
                end += 1;
            }
            let mut seen_dot = false;
            while end < chars.len()
                && (chars[end].is_ascii_digit() || (chars[end] == '.' && !seen_dot))
            {
                seen_dot |= chars[end] == '.';
                end += 1;
            }
            if end < chars.len() && matches!(chars[end], 'e' | 'E') {
                let mut exp = end + 1;
                if exp < chars.len() && matches!(chars[exp], '+' | '-') {
                    exp += 1;
                }
                if exp < chars.len() && chars[exp].is_ascii_digit() {
                    while exp < chars.len() && chars[exp].is_ascii_digit() {
                        exp += 1;
                    }
                    end = exp;
                }
            }
            if end < chars.len() && chars[end] == '%' {
                end += 1;
            } else {
                while end < chars.len() && chars[end].is_ascii_alphabetic() {
                    end += 1;
                }
            }
            let token: String = chars[start..end].iter().collect();
            let operand_start = tokens.last().is_none_or(|last: &String| {
                matches!(last.as_str(), "(" | "," | "+" | "-" | "*" | "/") || last.ends_with('(')
            });
            if token.starts_with('-') && !operand_start {
                tokens.push("-".to_string());
                tokens.push(token[1..].to_string());
            } else {
                tokens.push(token);
            }
            index = end;
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '-' {
            let mut end = index;
            while end < chars.len() && (chars[end].is_ascii_alphabetic() || chars[end] == '-') {
                end += 1;
            }
            if end > index && !(end - index == 1 && ch == '-') {
                tokens.push(chars[index..end].iter().collect());
                index = end;
                continue;
            }
        }
        if matches!(ch, '(' | ')' | '+' | '*' | '/' | ',' | '-') {
            tokens.push(ch.to_string());
            index += 1;
            continue;
        }
        return None;
    }
    Some(tokens)
}

struct Parser<'a> {
    tokens: &'a [String],
    position: usize,
    keywords: &'a [(&'a str, f64)],
    percent_reference: f64,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.position).map(String::as_str)
    }

    fn next(&mut self) -> Option<&str> {
        let token = self.tokens.get(self.position).map(String::as_str);
        self.position += 1;
        token
    }

    fn expect(&mut self, value: &str) -> Option<()> {
        (self.next() == Some(value)).then_some(())
    }

    fn parse_sum(&mut self) -> Option<f64> {
        let mut value = self.parse_product()?;
        while matches!(self.peek(), Some("+" | "-")) {
            let add = self.next()? == "+";
            let rhs = self.parse_product()?;
            value = if add { value + rhs } else { value - rhs };
        }
        Some(value)
    }

    fn parse_product(&mut self) -> Option<f64> {
        let mut value = self.parse_unary()?;
        while matches!(self.peek(), Some("*" | "/")) {
            let multiply = self.next()? == "*";
            let rhs = self.parse_unary()?;
            value = if multiply { value * rhs } else { value / rhs };
        }
        Some(value)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some("-") => {
                self.next();
                Some(-self.parse_unary()?)
            }
            Some("+") => {
                self.next();
                self.parse_primary()
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_arguments(&mut self) -> Option<Vec<f64>> {
        let mut values = Vec::new();
        if self.peek() == Some(")") {
            self.next();
            return Some(values);
        }
        loop {
            values.push(self.parse_sum()?);
            match self.next() {
                Some(")") => return Some(values),
                Some(",") => {}
                _ => return None,
            }
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        let token = self.next()?.to_string();
        if token == "(" {
            let value = self.parse_sum()?;
            self.expect(")")?;
            return Some(value);
        }
        // Number with an optional % or angle unit.
        let numeric_len = token
            .char_indices()
            .take_while(|(index, c)| {
                c.is_ascii_digit()
                    || *c == '.'
                    || (*index == 0 && *c == '-')
                    || matches!(c, 'e' | 'E')
                    || (matches!(c, '+' | '-')
                        && *index > 0
                        && matches!(token.as_bytes()[index - 1], b'e' | b'E'))
            })
            .map(|(index, c)| index + c.len_utf8())
            .last()
            .unwrap_or(0);
        if numeric_len > 0 {
            if let Ok(value) = token[..numeric_len].parse::<f64>() {
                let unit = &token[numeric_len..];
                if unit.is_empty() || unit == "%" || unit.chars().all(|c| c.is_ascii_alphabetic()) {
                    return Some(if unit == "%" {
                        value / 100.0 * self.percent_reference
                    } else {
                        to_degrees(value, &token)
                    });
                }
            }
        }
        let lower = token.to_lowercase();
        if let Some(name) = lower.strip_suffix('(') {
            if name == "round" {
                let mut strategy = "nearest".to_string();
                if matches!(self.peek(), Some("nearest" | "up" | "down" | "to-zero")) {
                    strategy = self.next()?.to_string();
                    self.expect(",")?;
                }
                let values = self.parse_arguments()?;
                let value = *values.first()?;
                let step = values.get(1).copied().unwrap_or(1.0);
                return Some(round_to(value, step, &strategy));
            }
            let values = self.parse_arguments()?;
            return match name {
                "calc" => values.first().copied(),
                "min" => values.into_iter().reduce(f64::min),
                "max" => values.into_iter().reduce(f64::max),
                "clamp" => Some(values.first()?.max(values.get(1)?.min(*values.get(2)?))),
                "abs" => values.first().map(|value| value.abs()),
                "sign" => values.first().map(|value| {
                    if *value == 0.0 || value.is_nan() {
                        *value
                    } else {
                        value.signum()
                    }
                }),
                _ => None,
            };
        }
        if lower == "none" {
            return Some(0.0);
        }
        self.keywords
            .iter()
            .find(|(keyword, _)| *keyword == lower)
            .map(|(_, value)| *value)
    }
}

fn round_to(value: f64, step: f64, strategy: &str) -> f64 {
    if step == 0.0 {
        return f64::NAN;
    }
    let quotient = value / step;
    match strategy {
        "up" => quotient.ceil() * step,
        "down" => quotient.floor() * step,
        "to-zero" => quotient.trunc() * step,
        _ => quotient.round() * step,
    }
}

/// Evaluates a channel of a relative color: a number, a percentage
/// of the channel's reference range, a channel keyword, or `calc()`,
/// `min()`, `max()`, `clamp()`, `round()`, `abs()` and `sign()` of
/// them. `None` where the JavaScript throws.
#[must_use]
pub fn evaluate_expression(
    text: &str,
    keywords: &[(&str, f64)],
    percent_reference: f64,
) -> Option<f64> {
    let tokens = tokenize(text)?;
    let mut parser = Parser {
        tokens: &tokens,
        position: 0,
        keywords,
        percent_reference,
    };
    let value = parser.parse_sum()?;
    (parser.position == tokens.len()).then_some(value)
}

fn evaluate_relative_color(name: &str, body: &str) -> Option<String> {
    let parts = split_top_level(body.trim());
    if parts
        .first()
        .is_none_or(|part| !part.eq_ignore_ascii_case("from"))
        || parts.len() < 5
    {
        return None;
    }
    let [r, g, b, alpha] = parse_computed_color(&parts[1])?;
    let slash = parts.iter().position(|part| part == "/");
    let channels: &[String] = match slash {
        Some(slash) => &parts[2..slash],
        None => &parts[2..],
    };
    let alpha_expression = slash.map(|slash| parts[slash + 1..].join(" "));
    if channels.len() != 3 || alpha_expression.as_deref() == Some("") {
        return None;
    }
    if name == "oklch" {
        let [l, c, h] = srgb_to_oklch(r, g, b);
        let keywords = [("l", l), ("c", c), ("h", h), ("alpha", alpha)];
        let values = [
            evaluate_expression(&channels[0], &keywords, 1.0)?,
            evaluate_expression(&channels[1], &keywords, 0.4)?,
            evaluate_expression(&channels[2], &keywords, 1.0)?,
        ];
        let a = match &alpha_expression {
            Some(expression) => evaluate_expression(expression, &keywords, 1.0)?,
            None => alpha,
        };
        Some(format!(
            "oklch({} {} {} / {})",
            format_number(values[0]),
            format_number(values[1]),
            format_number(values[2]),
            format_number(a)
        ))
    } else {
        let keywords = [
            ("r", r * 255.0),
            ("g", g * 255.0),
            ("b", b * 255.0),
            ("alpha", alpha),
        ];
        let mut values = Vec::new();
        for channel in channels {
            values.push(evaluate_expression(channel, &keywords, 255.0)?);
        }
        let a = match &alpha_expression {
            Some(expression) => evaluate_expression(expression, &keywords, 1.0)?,
            None => alpha,
        };
        Some(format!(
            "rgb({} {} {} / {})",
            format_number(values[0]),
            format_number(values[1]),
            format_number(values[2]),
            format_number(a)
        ))
    }
}

/// Replaces the relative colors in a value, innermost first, with
/// the colors they describe. `None` when one cannot be evaluated,
/// including an origin color only the caller's probe can resolve.
#[must_use]
pub fn resolve_relative_colors(value: &str) -> Option<String> {
    let mut result = value.to_string();
    loop {
        // Find the last `rgb(from`, `rgba(from` or `oklch(from`.
        let lower = result.to_lowercase();
        let mut last: Option<(usize, &str, usize)> = None;
        for name in ["rgba", "rgb", "oklch"] {
            let mut search = 0;
            while let Some(found) = lower[search..].find(name) {
                let index = search + found;
                let boundary = index == 0
                    || !lower[..index]
                        .chars()
                        .last()
                        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
                let rest = &lower[index + name.len()..];
                if boundary && rest.starts_with('(') {
                    let after = rest[1..].trim_start();
                    if after.starts_with("from")
                        && after[4..].chars().next().is_some_and(char::is_whitespace)
                    {
                        let open = index + name.len();
                        if last.is_none_or(|(last_index, _, _)| index > last_index) {
                            last = Some((index, name, open));
                        }
                    }
                }
                search = index + name.len();
            }
        }
        let Some((index, name, open)) = last else {
            return Some(result);
        };
        let close = find_closing_parenthesis(&result, open)?;
        let resolved = evaluate_relative_color(name, &result[open + 1..close])?;
        result = format!("{}{}{}", &result[..index], resolved, &result[close + 1..]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 1e-6
    }

    #[test]
    fn conversions_round_trip() {
        let [l, c, h] = srgb_to_oklch(1.0, 0.0, 0.0);
        assert!(close(l, 0.627955) && close(c, 0.257683) && (h - 29.2339).abs() < 1e-3);
        let [r, g, b] = oklch_to_srgb(l, c, h);
        assert!(close(r, 1.0) && close(g, 0.0) && close(b, 0.0));
        // Achromatic colors read hue as 0.
        assert!(close(srgb_to_oklch(0.5, 0.5, 0.5)[2], 0.0));
        assert!(close(srgb_to_oklch(1.0, 1.0, 1.0)[0], 1.0));
    }

    #[test]
    fn computed_colors() {
        assert_eq!(parse_computed_color("#f00"), Some([1.0, 0.0, 0.0, 1.0]));
        assert_eq!(
            parse_computed_color("#ff000080").map(|c| c[3]),
            Some(128.0 / 255.0)
        );
        assert_eq!(parse_computed_color("#ff000"), None);
        assert_eq!(
            parse_computed_color("rgb(255 0 0 / 50%)"),
            Some([1.0, 0.0, 0.0, 0.5])
        );
        assert_eq!(
            parse_computed_color("color(srgb 1 0 0)"),
            Some([1.0, 0.0, 0.0, 1.0])
        );
        assert_eq!(parse_computed_color("color(display-p3 1 0 0)"), None);
        assert_eq!(parse_computed_color("red"), None);
        let oklch = parse_computed_color("oklch(100% 0 0)").unwrap();
        assert!(close(oklch[0], 1.0));
    }

    #[test]
    fn expressions() {
        let keywords = [("r", 200.0), ("alpha", 0.5)];
        assert_eq!(evaluate_expression("r", &keywords, 255.0), Some(200.0));
        assert_eq!(
            evaluate_expression("calc(r - 50)", &keywords, 255.0),
            Some(150.0)
        );
        assert_eq!(evaluate_expression("50%", &keywords, 255.0), Some(127.5));
        assert_eq!(
            evaluate_expression("clamp(0, r, 255)", &keywords, 255.0),
            Some(200.0)
        );
        assert_eq!(
            evaluate_expression("min(r, 100) + max(1, 2)", &keywords, 255.0),
            Some(102.0)
        );
        assert_eq!(
            evaluate_expression("round(down, 7.8, 2)", &keywords, 255.0),
            Some(6.0)
        );
        assert_eq!(
            evaluate_expression("abs(-3) * sign(-2)", &keywords, 255.0),
            Some(-3.0)
        );
        assert_eq!(evaluate_expression("none", &keywords, 255.0), Some(0.0));
        assert_eq!(
            evaluate_expression("calc(1turn / 2)", &keywords, 255.0),
            Some(180.0)
        );
        assert_eq!(evaluate_expression("unknown", &keywords, 255.0), None);
        assert_eq!(evaluate_expression("calc(r +)", &keywords, 255.0), None);
        // Like the JavaScript tokenizer, `r-` reads as one unknown
        // token; subtraction needs spaces around the minus.
        assert_eq!(evaluate_expression("r-50", &keywords, 255.0), None);
        assert_eq!(evaluate_expression("200-50", &keywords, 255.0), Some(150.0));
    }

    #[test]
    fn resolve_relative() {
        assert_eq!(
            resolve_relative_colors("rgb(from #ff0000 r g b)").as_deref(),
            Some("rgb(255 0 0 / 1)")
        );
        assert_eq!(
            resolve_relative_colors("rgb(from rgb(10 20 30) calc(r + 5) g b / 50%)").as_deref(),
            Some("rgb(15 20 30 / 0.5)")
        );
        // Innermost first.
        assert_eq!(
            resolve_relative_colors("rgb(from rgb(from #000 255 255 255) r g b)").as_deref(),
            Some("rgb(255 255 255 / 1)")
        );
        let oklch = resolve_relative_colors("oklch(from #ffffff l c h)").unwrap();
        assert!(oklch.starts_with("oklch(1 "), "{oklch}");
        assert_eq!(
            resolve_relative_colors("1px solid red").as_deref(),
            Some("1px solid red")
        );
        assert_eq!(resolve_relative_colors("rgb(from red r g b)"), None);
        assert_eq!(resolve_relative_colors("rgb(from #fff r g)"), None);
    }
}
