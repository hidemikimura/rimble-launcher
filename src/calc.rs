//! Inline calculator: a small recursive-descent evaluator for arithmetic input.
//!
//! Grammar (lowest to highest precedence):
//! ```text
//! expr    := term (('+' | '-') term)*
//! term    := unary (('*' | '/' | '%') unary)*
//! unary   := ('+' | '-') unary | power
//! power   := primary ('^' unary)?
//! primary := number | '(' expr ')'
//! ```

/// Results with an absolute value at or above this are shown in exponent form.
const LARGE_NUMBER_LIMIT: f64 = 1e15;
/// Non-zero results with an absolute value below this are shown in exponent form.
const SMALL_NUMBER_LIMIT: f64 = 1e-10;
/// Decimal places kept before trimming trailing zeros.
const DECIMAL_PLACES: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Number(f64),
    Op(char),
    LParen,
    RParen,
}

/// Evaluates `input` and returns the formatted result, but only when the
/// input actually looks like a calculation (it contains a binary operator or
/// parentheses). Plain numbers such as `42` return `None`.
pub fn calculate(input: &str) -> Option<String> {
    let tokens = tokenize(&normalize(input))?;
    if !looks_like_expression(&tokens) {
        return None;
    }
    let value = Parser::new(&tokens).parse()?;
    format_number(value)
}

/// Maps full-width characters (typed through a Japanese IME) and common
/// alternative operator symbols to their ASCII equivalents. Thousands
/// separators are dropped.
fn normalize(input: &str) -> String {
    input
        .chars()
        .filter(|c| !matches!(c, ',' | '，'))
        .map(|c| match c {
            '０'..='９' => char::from(b'0' + (c as u32 - '０' as u32) as u8),
            '＋' => '+',
            '－' | '−' | 'ー' => '-',
            '＊' | '×' | 'x' | 'X' => '*',
            '／' | '÷' => '/',
            '（' => '(',
            '）' => ')',
            '．' | '。' => '.',
            '＾' => '^',
            '％' => '%',
            '　' => ' ',
            other => other,
        })
        .collect()
}

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            ' ' | '\t' => i += 1,
            '+' | '-' | '*' | '/' | '%' | '^' => {
                tokens.push(Token::Op(c));
                i += 1;
            }
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            '0'..='9' | '.' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let text: String = chars[start..i].iter().collect();
                tokens.push(Token::Number(text.parse().ok()?));
            }
            _ => return None,
        }
    }
    Some(tokens)
}

/// A leading sign alone (`-5`) is not a calculation; anything with an
/// operator after the first token, or with parentheses, is.
fn looks_like_expression(tokens: &[Token]) -> bool {
    let has_paren = tokens.iter().any(|t| matches!(t, Token::LParen));
    let has_operator = tokens.iter().skip(1).any(|t| matches!(t, Token::Op(_)));
    let has_number = tokens.iter().any(|t| matches!(t, Token::Number(_)));
    has_number && (has_paren || has_operator)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn parse(mut self) -> Option<f64> {
        let value = self.expr()?;
        (self.pos == self.tokens.len() && value.is_finite()).then_some(value)
    }

    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.pos).copied()
    }

    fn next_op_in(&mut self, ops: &[char]) -> Option<char> {
        match self.peek() {
            Some(Token::Op(op)) if ops.contains(&op) => {
                self.pos += 1;
                Some(op)
            }
            _ => None,
        }
    }

    fn expr(&mut self) -> Option<f64> {
        let mut value = self.term()?;
        while let Some(op) = self.next_op_in(&['+', '-']) {
            let rhs = self.term()?;
            value = if op == '+' { value + rhs } else { value - rhs };
        }
        Some(value)
    }

    fn term(&mut self) -> Option<f64> {
        let mut value = self.unary()?;
        while let Some(op) = self.next_op_in(&['*', '/', '%']) {
            let rhs = self.unary()?;
            value = match op {
                '*' => value * rhs,
                _ if rhs == 0.0 => return None,
                '/' => value / rhs,
                _ => value % rhs,
            };
        }
        Some(value)
    }

    fn unary(&mut self) -> Option<f64> {
        match self.next_op_in(&['+', '-']) {
            Some('-') => self.unary().map(|v| -v),
            Some(_) => self.unary(),
            None => self.power(),
        }
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.primary()?;
        if self.next_op_in(&['^']).is_some() {
            let exponent = self.unary()?;
            return Some(base.powf(exponent));
        }
        Some(base)
    }

    fn primary(&mut self) -> Option<f64> {
        let token = self.peek()?;
        self.pos += 1;
        match token {
            Token::Number(n) => Some(n),
            Token::LParen => {
                let value = self.expr()?;
                (self.peek() == Some(Token::RParen)).then(|| {
                    self.pos += 1;
                    value
                })
            }
            _ => None,
        }
    }
}

/// Formats a result for display: integers without a decimal point, other
/// values with trailing zeros trimmed, extreme magnitudes in exponent form.
pub fn format_number(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let value = if value == 0.0 { 0.0 } else { value }; // drop negative zero
    let magnitude = value.abs();
    if magnitude >= LARGE_NUMBER_LIMIT || (magnitude != 0.0 && magnitude < SMALL_NUMBER_LIMIT) {
        return Some(format!("{value:e}"));
    }
    if value.fract() == 0.0 {
        return Some(format!("{}", value as i64));
    }
    let fixed = format!("{value:.DECIMAL_PLACES$}");
    Some(fixed.trim_end_matches('0').trim_end_matches('.').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calc(s: &str) -> Option<String> {
        calculate(s)
    }

    #[test]
    fn adds_simple_integers() {
        assert_eq!(calc("1+5").as_deref(), Some("6"));
    }

    #[test]
    fn respects_operator_precedence() {
        assert_eq!(calc("2+3*4").as_deref(), Some("14"));
        assert_eq!(calc("(2+3)*4").as_deref(), Some("20"));
    }

    #[test]
    fn power_is_right_associative_and_binds_tighter_than_unary_minus() {
        assert_eq!(calc("2^3^2").as_deref(), Some("512"));
        assert_eq!(calc("-2^2").as_deref(), Some("-4"));
        assert_eq!(calc("2^-1").as_deref(), Some("0.5"));
    }

    #[test]
    fn handles_decimals_and_trims_trailing_zeros() {
        assert_eq!(calc("0.1+0.2").as_deref(), Some("0.3"));
        assert_eq!(calc("10/4").as_deref(), Some("2.5"));
        assert_eq!(calc("1/3").as_deref(), Some("0.3333333333"));
    }

    #[test]
    fn supports_modulo_and_whitespace() {
        assert_eq!(calc(" 10 % 3 ").as_deref(), Some("1"));
    }

    #[test]
    fn accepts_full_width_and_alternative_symbols() {
        assert_eq!(calc("１＋５").as_deref(), Some("6"));
        assert_eq!(calc("3×4").as_deref(), Some("12"));
        assert_eq!(calc("8÷2").as_deref(), Some("4"));
        assert_eq!(calc("1,000*2").as_deref(), Some("2000"));
    }

    #[test]
    fn ignores_input_that_is_not_a_calculation() {
        assert_eq!(calc("42"), None);
        assert_eq!(calc("-5"), None);
        assert_eq!(calc("safari"), None);
        assert_eq!(calc(""), None);
    }

    #[test]
    fn rejects_malformed_expressions() {
        assert_eq!(calc("1+"), None);
        assert_eq!(calc("(1+2"), None);
        assert_eq!(calc("1+2)"), None);
        assert_eq!(calc("1..2+1"), None);
    }

    #[test]
    fn rejects_division_by_zero() {
        assert_eq!(calc("1/0"), None);
        assert_eq!(calc("1%0"), None);
    }

    #[test]
    fn parenthesised_single_number_counts_as_expression() {
        assert_eq!(calc("(7)").as_deref(), Some("7"));
    }

    #[test]
    fn formats_extreme_magnitudes_in_exponent_form() {
        assert_eq!(format_number(1e20).as_deref(), Some("1e20"));
        assert_eq!(format_number(1e-12).as_deref(), Some("1e-12"));
        assert_eq!(format_number(-0.0).as_deref(), Some("0"));
        assert_eq!(format_number(f64::NAN), None);
    }
}
