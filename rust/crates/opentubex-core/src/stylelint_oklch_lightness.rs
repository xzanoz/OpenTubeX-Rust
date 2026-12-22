//! Port of `_scripts/lint/stylelintOklchLightness.mjs`, the
//! `opentubex/oklch-lightness-scale` rule.
//!
//! Older Chromium, such as Android WebView 119 on devices without Play
//! Store updates, resolves the `l` keyword of a relative `oklch()` or
//! `oklab()` color on a 0 to 100 scale and divides the lightness it
//! computes from it by 100. Other numbers in that expression keep the 0 to
//! 1 scale, so `min(l, 0.5)` comes out as 0.5% lightness, nearly black.
//! `--oklch-l` is 100 there and 1 elsewhere, so a number multiplied by it
//! means the same lightness in every engine. A lightness without `l`, and
//! a number that multiplies or divides it, need no scaling.
//!
//! The caller owns PostCSS and stylelint: it walks declarations and calls
//! [`check_value`] with the value and the offset where the value starts in
//! the declaration text (`prop.length + between.length`). Indexes are
//! byte offsets, matching the JavaScript UTF-16 offsets for ASCII values.

/// The stylelint rule name.
pub const RULE_NAME: &str = "opentubex/oklch-lightness-scale";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenKind {
    Number,
    Dimension,
    Name,
    Call,
    Symbol(u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Token {
    kind: TokenKind,
    text: String,
    index: usize,
}

/// Splits a lightness expression into tokens with their offsets, or `None`
/// when part of it does not tokenize. Mirrors the sticky token pattern:
/// a number with an optional unit, a name (a call when `(` follows), or
/// one of `-+*/(),`.
fn tokenize(text: &str) -> Option<Vec<Token>> {
    let text = text.trim_end();
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        while pos < bytes.len() && (bytes[pos] as char).is_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let index = pos;
        let byte = bytes[pos];
        if byte.is_ascii_digit()
            || (byte == b'.' && bytes.get(pos + 1).is_some_and(u8::is_ascii_digit))
        {
            // (?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?
            while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                pos += 1;
            }
            if pos < bytes.len() && bytes[pos] == b'.' {
                pos += 1;
                while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                    pos += 1;
                }
            }
            if pos < bytes.len() && (bytes[pos] == b'e' || bytes[pos] == b'E') {
                let mut look = pos + 1;
                if look < bytes.len() && matches!(bytes[look], b'+' | b'-') {
                    look += 1;
                }
                if look < bytes.len() && bytes[look].is_ascii_digit() {
                    pos = look;
                    while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                        pos += 1;
                    }
                }
            }
            let number = &text[index..pos];
            // An optional unit: `%` or letters. The pattern is
            // case-insensitive, and a unit makes it a dimension.
            let unit_start = pos;
            if pos < bytes.len() && bytes[pos] == b'%' {
                pos += 1;
            } else {
                while pos < bytes.len() && bytes[pos].is_ascii_alphabetic() {
                    pos += 1;
                }
            }
            tokens.push(Token {
                kind: if pos > unit_start {
                    TokenKind::Dimension
                } else {
                    TokenKind::Number
                },
                text: number.to_string(),
                index,
            });
        } else if byte.is_ascii_alphabetic() || byte == b'_' || byte == b'-' {
            // -{0,2}[a-z_][\w-]*, case-insensitive; a lone `-` is a symbol.
            let mut look = pos;
            let mut dashes = 0;
            while look < bytes.len() && bytes[look] == b'-' && dashes < 2 {
                look += 1;
                dashes += 1;
            }
            if look < bytes.len() && (bytes[look].is_ascii_alphabetic() || bytes[look] == b'_') {
                pos = look;
                while pos < bytes.len()
                    && (bytes[pos].is_ascii_alphanumeric() || matches!(bytes[pos], b'_' | b'-'))
                {
                    pos += 1;
                }
                let name = text[index..pos].to_lowercase();
                let call = pos < bytes.len() && bytes[pos] == b'(';
                if call {
                    pos += 1;
                }
                tokens.push(Token {
                    kind: if call {
                        TokenKind::Call
                    } else {
                        TokenKind::Name
                    },
                    text: name,
                    index,
                });
            } else if byte == b'-' {
                pos += 1;
                tokens.push(Token {
                    kind: TokenKind::Symbol(b'-'),
                    text: "-".to_string(),
                    index,
                });
            } else {
                return None;
            }
        } else if matches!(byte, b'+' | b'*' | b'/' | b'(' | b')' | b',') {
            pos += 1;
            tokens.push(Token {
                kind: TokenKind::Symbol(byte),
                text: (byte as char).to_string(),
                index,
            });
        } else {
            return None;
        }
    }
    Some(tokens)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Lightness,
    Number,
    Unknown,
}

#[derive(Clone, Debug)]
struct Operand {
    kind: Kind,
    numbers: Vec<Token>,
}

fn unknown() -> Operand {
    Operand {
        kind: Kind::Unknown,
        numbers: Vec::new(),
    }
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
    reported: Vec<Token>,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    fn take(&mut self, kind: TokenKind) -> bool {
        if self.peek().is_some_and(|token| token.kind == kind) {
            self.position += 1;
            true
        } else {
            false
        }
    }

    /// Combines the operands of a sum or comparison.
    fn combine(&mut self, operands: Vec<Operand>) -> Operand {
        if operands
            .iter()
            .any(|operand| operand.kind == Kind::Lightness)
        {
            // Scaling one number of a product scales all of it. An unknown
            // operand passes on the numbers it was compared or summed with.
            for operand in &operands {
                if operand.kind == Kind::Number && !operand.numbers.is_empty() {
                    self.reported.push(operand.numbers[0].clone());
                } else if operand.kind == Kind::Unknown {
                    self.reported.extend(operand.numbers.iter().cloned());
                }
            }
            return Operand {
                kind: Kind::Lightness,
                numbers: Vec::new(),
            };
        }
        if operands.iter().any(|operand| operand.kind == Kind::Unknown) {
            let numbers = operands
                .iter()
                .flat_map(|operand| {
                    if operand.kind == Kind::Number {
                        operand.numbers.iter().take(1).cloned().collect::<Vec<_>>()
                    } else {
                        operand.numbers.clone()
                    }
                })
                .collect();
            return Operand {
                kind: Kind::Unknown,
                numbers,
            };
        }
        Operand {
            kind: Kind::Number,
            numbers: operands
                .into_iter()
                .flat_map(|operand| operand.numbers)
                .collect(),
        }
    }

    /// Skips a function call's arguments.
    fn skip_call(&mut self) {
        let mut depth = 1;
        while self.position < self.tokens.len() {
            match self.tokens[self.position].kind {
                TokenKind::Symbol(b'(') | TokenKind::Call => depth += 1,
                TokenKind::Symbol(b')') => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            self.position += 1;
        }
        self.position += 1;
    }

    fn factor(&mut self) -> Operand {
        if self.take(TokenKind::Symbol(b'-')) || self.take(TokenKind::Symbol(b'+')) {
            return self.factor();
        }
        let Some(token) = self.tokens.get(self.position).cloned() else {
            return unknown();
        };
        self.position += 1;
        match token.kind {
            TokenKind::Number => Operand {
                kind: Kind::Number,
                numbers: if token.text.parse::<f64>() == Ok(0.0) {
                    Vec::new()
                } else {
                    vec![token]
                },
            },
            TokenKind::Name => {
                if token.text == "l" {
                    Operand {
                        kind: Kind::Lightness,
                        numbers: Vec::new(),
                    }
                } else {
                    unknown()
                }
            }
            TokenKind::Symbol(b'(') => {
                let inner = self.sum();
                self.take(TokenKind::Symbol(b')'));
                inner
            }
            TokenKind::Call => {
                if token.text == "var" {
                    let name = if self.peek().is_some_and(|t| t.kind == TokenKind::Name) {
                        let name = self.tokens[self.position].text.clone();
                        self.position += 1;
                        Some(name)
                    } else {
                        None
                    };
                    // A fallback is a lightness of its own when the
                    // property is unset.
                    if self.take(TokenKind::Symbol(b',')) {
                        self.sum();
                    }
                    if !self.take(TokenKind::Symbol(b')')) {
                        self.skip_call();
                    }
                    return if name.as_deref() == Some("--oklch-l") {
                        Operand {
                            kind: Kind::Lightness,
                            numbers: Vec::new(),
                        }
                    } else {
                        unknown()
                    };
                }
                if !matches!(token.text.as_str(), "calc" | "min" | "max" | "clamp") {
                    self.skip_call();
                    return unknown();
                }
                let mut operands = vec![self.sum()];
                while self.take(TokenKind::Symbol(b',')) {
                    operands.push(self.sum());
                }
                self.take(TokenKind::Symbol(b')'));
                self.combine(operands)
            }
            _ => unknown(),
        }
    }

    fn product(&mut self) -> Operand {
        let mut left = self.factor();
        while matches!(
            self.peek().map(|token| token.kind),
            Some(TokenKind::Symbol(b'*') | TokenKind::Symbol(b'/'))
        ) {
            let divide = self.tokens[self.position].kind == TokenKind::Symbol(b'/');
            self.position += 1;
            let right = self.factor();
            if left.kind == Kind::Unknown || right.kind == Kind::Unknown {
                // An unknown group keeps the numbers it compares through a
                // factor, but a number beside an unknown value may itself
                // be a factor, and a lightness factor such as
                // var(--oklch-l) scales the whole group. Dividing by one
                // does not.
                let scaled =
                    left.kind == Kind::Lightness || (!divide && right.kind == Kind::Lightness);
                let numbers = if scaled {
                    Vec::new()
                } else {
                    [left, right]
                        .into_iter()
                        .filter(|side| side.kind == Kind::Unknown)
                        .flat_map(|side| side.numbers)
                        .collect()
                };
                left = Operand {
                    kind: Kind::Unknown,
                    numbers,
                };
            } else if left.kind == Kind::Number && right.kind == Kind::Number {
                left.numbers.extend(right.numbers);
            } else if right.kind == Kind::Number || (!divide && left.kind == Kind::Number) {
                // A lightness times or divided by a number stays a lightness.
                left = Operand {
                    kind: Kind::Lightness,
                    numbers: Vec::new(),
                };
            } else {
                left = unknown();
            }
        }
        left
    }

    fn sum(&mut self) -> Operand {
        let mut operands = vec![self.product()];
        while self.take(TokenKind::Symbol(b'+')) || self.take(TokenKind::Symbol(b'-')) {
            operands.push(self.product());
        }
        if operands.len() == 1 {
            operands.pop().unwrap_or_else(unknown)
        } else {
            self.combine(operands)
        }
    }
}

/// One unscaled number beside `l`, with its offset in the lightness
/// expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnscaledNumber {
    pub text: String,
    pub index: usize,
}

/// Finds numbers that are added to, subtracted from, or compared with `l`
/// in a lightness expression. Each part of the expression is on the
/// lightness scale (`l`, or a number times `var(--oklch-l)`), a plain
/// number, or unknown. A plain number in a sum or comparison with a
/// lightness needs scaling; a factor or divisor of one does not, as it
/// scales both lightness scales alike.
pub fn unscaled_numbers(text: &str) -> Vec<UnscaledNumber> {
    let Some(tokens) = tokenize(text) else {
        return Vec::new();
    };
    let mut parser = Parser {
        tokens,
        position: 0,
        reported: Vec::new(),
    };
    parser.sum();
    parser
        .reported
        .into_iter()
        .map(|token| UnscaledNumber {
            text: token.text,
            index: token.index,
        })
        .collect()
}

/// The top-level arguments of the function call that opens at `start`
/// (the index just after the opening parenthesis), split at top-level
/// whitespace, with offsets.
pub fn arguments_at(value: &str, start: usize) -> Vec<(String, usize)> {
    let bytes = value.as_bytes();
    let mut parts = Vec::new();
    let mut depth: i64 = 0;
    let mut part_start = start;
    for index in start..bytes.len() {
        match bytes[index] {
            b'(' => depth += 1,
            b')' => {
                if depth == 0 {
                    parts.push((value[part_start..index].to_string(), part_start));
                    break;
                }
                depth -= 1;
            }
            byte if depth == 0 && (byte as char).is_whitespace() => {
                parts.push((value[part_start..index].to_string(), part_start));
                part_start = index + 1;
            }
            _ => {}
        }
    }
    parts
        .into_iter()
        .filter(|(text, _)| !text.is_empty())
        .collect()
}

/// One reported unscaled number in a declaration value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub number: String,
    pub index: usize,
    pub end_index: usize,
    pub message: String,
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Checks one declaration value for relative `oklch()`/`oklab()` colors
/// whose lightness mixes `l` with unscaled numbers. `value_index` is where
/// the value starts in the declaration text.
pub fn check_value(value: &str, value_index: usize) -> Vec<Finding> {
    let bytes = value.as_bytes();
    let lower = value.to_lowercase();
    let mut findings = Vec::new();
    let mut from = 0;
    while from < value.len() {
        // /\b(?:oklch|oklab)\(\s*from\s/gi
        let mut matched = None;
        let mut at = from;
        while at < value.len() {
            let rest = &lower[at..];
            let name_len = if rest.starts_with("oklch(") || rest.starts_with("oklab(") {
                6
            } else {
                at += 1;
                continue;
            };
            if at > 0 && is_word(bytes[at - 1]) {
                at += 1;
                continue;
            }
            let mut cursor = at + name_len;
            while cursor < bytes.len() && (bytes[cursor] as char).is_whitespace() {
                cursor += 1;
            }
            if lower[cursor..].starts_with("from")
                && bytes
                    .get(cursor + 4)
                    .is_some_and(|byte| (*byte as char).is_whitespace())
            {
                matched = Some(at);
                break;
            }
            at += 1;
        }
        let Some(at) = matched else { break };
        // from, the origin color, then the lightness channel
        let open = value[at..]
            .find('(')
            .map_or(value.len(), |offset| at + offset);
        if let Some((lightness, lightness_index)) = arguments_at(value, open + 1).get(2) {
            for number in unscaled_numbers(lightness) {
                let index = value_index + lightness_index + number.index;
                findings.push(Finding {
                    message: format!(
                        "Unscaled number ({}) next to `l` in a relative oklch() or oklab() \
                         lightness. Write {} * var(--oklch-l), since older Android WebViews \
                         compute that lightness on a 0 to 100 scale.",
                        number.text, number.text
                    ),
                    end_index: index + number.text.len(),
                    number: number.text,
                    index,
                });
            }
        }
        from = open + 1;
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reported(text: &str) -> Vec<String> {
        unscaled_numbers(text)
            .into_iter()
            .map(|number| number.text)
            .collect()
    }

    #[test]
    fn sums_and_comparisons_need_scaling() {
        assert_eq!(reported("calc(l + 0.1)"), ["0.1"]);
        assert_eq!(reported("min(l, 0.5)"), ["0.5"]);
        assert_eq!(reported("clamp(0.2, l, 0.8)"), ["0.2", "0.8"]);
        assert_eq!(reported("calc(0.1 + l - 0.2)"), ["0.1", "0.2"]);
    }

    #[test]
    fn factors_and_scaled_numbers_are_fine() {
        assert!(reported("l").is_empty());
        assert!(reported("calc(l * 0.5)").is_empty());
        assert!(reported("calc(l / 2)").is_empty());
        assert!(reported("calc(0.5 * var(--oklch-l) + l)").is_empty());
        assert!(reported("min(l, 0.5 * var(--oklch-l))").is_empty());
        assert!(reported("calc(l + 0)").is_empty());
        assert!(reported("0.5").is_empty());
    }

    #[test]
    fn unknown_parts_pass_numbers_through() {
        assert_eq!(reported("min(var(--x), 0.5)"), Vec::<String>::new());
        assert_eq!(reported("calc(min(var(--x), 0.5) + l)"), ["0.5"]);
        assert!(reported("calc(foo(l) + 0.5)").is_empty());
        assert!(reported("50%").is_empty());
        assert!(reported("l + $").is_empty());
    }

    #[test]
    fn offsets_point_at_the_number() {
        let numbers = unscaled_numbers("min(l, 0.5)");
        assert_eq!(
            numbers,
            [UnscaledNumber {
                text: "0.5".into(),
                index: 7
            }]
        );
    }

    #[test]
    fn check_value_finds_lightness_channel() {
        let findings = check_value("oklch(from var(--c) min(l, 0.5) c h)", 7);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].number, "0.5");
        assert_eq!(findings[0].index, 34);
        assert_eq!(findings[0].end_index, 37);
        assert!(check_value("oklch(0.5 0.1 20)", 0).is_empty());
        assert!(check_value("oklab(from red l a b)", 0).is_empty());
        assert!(check_value("xoklch(from red min(l, 0.5) c h)", 0).is_empty());
        assert_eq!(check_value("OKLCH(FROM red calc(l + .1) c h)", 0).len(), 1);
    }

    #[test]
    fn arguments_split_at_top_level() {
        assert_eq!(
            arguments_at("from var(--c) l c h)", 0),
            [
                ("from".to_string(), 0),
                ("var(--c)".to_string(), 5),
                ("l".to_string(), 14),
                ("c".to_string(), 16),
                ("h".to_string(), 18),
            ]
        );
    }
}
