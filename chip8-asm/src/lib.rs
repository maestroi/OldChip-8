//! CHIP-8 assembler library.
//!
//! Syntax (case-insensitive instruction mnemonics, directives and registers):
//! - labels: `name:`
//! - constants: `NAME = expr` or `NAME .equ expr`
//! - directives: `.org expr`, `.db item[, item...]`, `.dw expr[, ...]`,
//!   `.ds count`, `.sprite name, item[, ...]`, `.end`
//! - comments start at `;`
//! - string data in `.db` / `.sprite` uses `"..."` with `\n`, `\t`, `\\`,
//!   `\"` and `\xNN` escapes.
//!
//! `.dw` is big-endian (matching CHIP-8 instruction words), `.db` is bytes.

use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.line, self.column, self.message
        )
    }
}

impl std::error::Error for Diagnostic {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceMapEntry {
    pub address: u16,
    pub length: u16,
    pub line: usize,
    pub column: usize,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assembly {
    pub bytes: Vec<u8>,
    pub origin: u16,
    pub symbols: BTreeMap<String, u16>,
    pub source_map: Vec<SourceMapEntry>,
}

#[derive(Clone, Debug)]
struct Token {
    text: String,
    col: usize,
}

#[derive(Clone, Debug)]
enum DataItem {
    Expr { text: String, col: usize },
    String(Vec<u8>),
}

#[derive(Clone, Debug)]
enum ParsedOp {
    Org {
        expr: String,
        col: usize,
    },
    Equ {
        name: String,
        expr: String,
        col: usize,
    },
    Db {
        items: Vec<DataItem>,
        col: usize,
    },
    Dw {
        items: Vec<(String, usize)>,
        col: usize,
    },
    Ds {
        count: String,
        col: usize,
    },
    Sprite {
        name: String,
        items: Vec<DataItem>,
        col: usize,
    },
    End,
    Instruction {
        mnemonic: String,
        ops: Vec<Token>,
        col: usize,
        text: String,
    },
}

#[derive(Clone, Debug)]
struct ParsedLine {
    line: usize,
    label: Option<(String, usize)>,
    op: Option<ParsedOp>,
}

fn err(line: usize, column: usize, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        line,
        column,
        message: message.into(),
    }
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.'
}

fn valid_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if is_ident_start(c) => {}
        _ => return false,
    }
    chars.all(is_ident_continue)
}

fn strip_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (idx, c) in line.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
        } else if c == ';' {
            return &line[..idx];
        }
    }
    line
}

fn tokenize(text: &str, start_col: usize) -> Result<Vec<Token>, Diagnostic> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || c == ',' {
            i += 1;
            continue;
        }
        let col = start_col + i;
        if c == '"' {
            let start = i;
            i += 1;
            let mut escaped = false;
            while i < chars.len() {
                let ch = chars[i];
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            if i > chars.len() || chars.get(i - 1) != Some(&'"') || (i == start + 1) {
                return Err(Diagnostic {
                    line: 0,
                    column: col,
                    message: "unterminated string literal".into(),
                });
            }
            tokens.push(Token {
                text: chars[start..i].iter().collect(),
                col,
            });
            continue;
        }
        let start = i;
        while i < chars.len() {
            let ch = chars[i];
            if ch.is_whitespace() || ch == ',' {
                break;
            }
            if ch == '"' {
                break;
            }
            i += 1;
        }
        tokens.push(Token {
            text: chars[start..i].iter().collect(),
            col,
        });
    }
    Ok(tokens)
}

fn parse_string(token: &Token, line_no: usize) -> Result<Vec<u8>, Diagnostic> {
    let s = &token.text;
    if !s.starts_with('"') || !s.ends_with('"') || s.len() < 2 {
        return Err(err(line_no, token.col, "expected string literal"));
    }
    let inner: Vec<char> = s[1..s.len() - 1].chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < inner.len() {
        let c = inner[i];
        if c != '\\' {
            let mut buf = [0u8; 4];
            for b in c.encode_utf8(&mut buf).as_bytes() {
                out.push(*b);
            }
            i += 1;
            continue;
        }
        i += 1;
        let Some(&esc) = inner.get(i) else {
            return Err(err(line_no, token.col, "unterminated escape"));
        };
        i += 1;
        match esc {
            'n' => out.push(b'\n'),
            't' => out.push(b'\t'),
            'r' => out.push(b'\r'),
            '0' => out.push(0),
            '\\' => out.push(b'\\'),
            '"' => out.push(b'"'),
            'x' => {
                let h1 = inner.get(i).copied();
                let h2 = inner.get(i + 1).copied();
                let (Some(h1), Some(h2)) = (h1, h2) else {
                    return Err(err(line_no, token.col, "expected two hex digits after \\x"));
                };
                let hex: String = [h1, h2].iter().collect();
                let v = u8::from_str_radix(&hex, 16)
                    .map_err(|_| err(line_no, token.col, "invalid hex escape"))?;
                out.push(v);
                i += 2;
            }
            other => return Err(err(line_no, token.col, format!("unknown escape \\{other}"))),
        }
    }
    Ok(out)
}

fn parse_data_items(tokens: &[Token], line_no: usize) -> Result<Vec<DataItem>, Diagnostic> {
    if tokens.is_empty() {
        return Err(err(line_no, 1, "expected data item"));
    }
    let mut items = Vec::new();
    for token in tokens {
        if token.text.starts_with('"') {
            items.push(DataItem::String(parse_string(token, line_no)?));
        } else {
            items.push(DataItem::Expr {
                text: token.text.clone(),
                col: token.col,
            });
        }
    }
    Ok(items)
}

fn join_tokens(tokens: &[Token]) -> String {
    tokens
        .iter()
        .map(|t| t.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_assignment_form(first: &str, rest_tokens: &[Token]) -> bool {
    if rest_tokens.len() < 2 {
        return false;
    }
    let _ = first;
    if rest_tokens[0].text == "=" {
        return true;
    }
    let second = rest_tokens[0].text.to_ascii_uppercase();
    matches!(second.as_str(), ".EQU" | "EQU")
}

fn parse_line(line_no: usize, raw: &str) -> Result<ParsedLine, Diagnostic> {
    let without_comment = strip_comment(raw);
    let trimmed_start = without_comment.len() - without_comment.trim_start().len();
    let mut rest = without_comment.trim_start();
    let mut label = None;
    if let Some(colon_pos) = rest.find(':') {
        let candidate = rest[..colon_pos].trim();
        let prefix_empty = rest[..colon_pos].chars().all(|c| c.is_whitespace());
        if !prefix_empty {
            if valid_ident(candidate.trim_end()) {
                let name = candidate.trim_end().to_ascii_uppercase();
                label = Some((name, trimmed_start + 1));
                rest = &rest[colon_pos + 1..];
            } else {
                return Err(err(line_no, trimmed_start + 1, "invalid label"));
            }
        }
    } else if rest.starts_with('.') {
        // directives may contain no colon; fall through
    }
    let trimmed = rest.trim_start();
    if trimmed.is_empty() {
        return Ok(ParsedLine {
            line: line_no,
            label,
            op: None,
        });
    }
    let col_offset = without_comment.len().saturating_sub(trimmed.len());
    let tokens = tokenize(trimmed, col_offset + 1).map_err(|mut e| {
        e.line = line_no;
        e
    })?;
    if tokens.is_empty() {
        return Ok(ParsedLine {
            line: line_no,
            label,
            op: None,
        });
    }
    let first = tokens[0].clone();
    let mnemonic = first.text.to_ascii_uppercase();
    let rest_tokens = &tokens[1..];
    let op = if mnemonic == ".ORG" || mnemonic == "ORG" {
        let expr = rest_tokens
            .first()
            .ok_or_else(|| err(line_no, first.col, "ORG requires an address expression"))?;
        ParsedOp::Org {
            expr: join_tokens(rest_tokens),
            col: expr.col,
        }
    } else if mnemonic == ".EQU" || mnemonic == "EQU" {
        let name_tok = rest_tokens
            .first()
            .ok_or_else(|| err(line_no, first.col, "EQU requires a name"))?;
        if !valid_ident(&name_tok.text) {
            return Err(err(line_no, name_tok.col, "invalid constant name"));
        }
        let expr_tok = rest_tokens
            .get(1)
            .ok_or_else(|| err(line_no, name_tok.col, "EQU requires an expression"))?;
        ParsedOp::Equ {
            name: name_tok.text.to_ascii_uppercase(),
            expr: join_tokens(&rest_tokens[1..]),
            col: expr_tok.col,
        }
    } else if mnemonic == ".DB" || mnemonic == "DB" {
        ParsedOp::Db {
            items: parse_data_items(rest_tokens, line_no)?,
            col: first.col,
        }
    } else if mnemonic == ".DW" || mnemonic == "DW" {
        if rest_tokens.is_empty() {
            return Err(err(
                line_no,
                first.col,
                "DW requires at least one expression",
            ));
        }
        ParsedOp::Dw {
            items: rest_tokens
                .iter()
                .map(|t| (t.text.clone(), t.col))
                .collect(),
            col: first.col,
        }
    } else if mnemonic == ".DS" || mnemonic == "DS" {
        let count = rest_tokens
            .first()
            .ok_or_else(|| err(line_no, first.col, "DS requires a byte count"))?;
        ParsedOp::Ds {
            count: join_tokens(rest_tokens),
            col: count.col,
        }
    } else if mnemonic == ".SPRITE" || mnemonic == "SPRITE" {
        let name_tok = rest_tokens
            .first()
            .ok_or_else(|| err(line_no, first.col, "SPRITE requires a name"))?;
        if !valid_ident(&name_tok.text) {
            return Err(err(line_no, name_tok.col, "invalid sprite name"));
        }
        let items = parse_data_items(&rest_tokens[1..], line_no)?;
        ParsedOp::Sprite {
            name: name_tok.text.to_ascii_uppercase(),
            items,
            col: first.col,
        }
    } else if mnemonic == ".END" || mnemonic == "END" {
        if !rest_tokens.is_empty() {
            return Err(err(line_no, rest_tokens[0].col, "END takes no operands"));
        }
        ParsedOp::End
    } else if mnemonic == "CONST" {
        let name_tok = rest_tokens
            .first()
            .ok_or_else(|| err(line_no, first.col, "CONST requires a name"))?;
        if !valid_ident(&name_tok.text) {
            return Err(err(line_no, name_tok.col, "invalid constant name"));
        }
        let expr_tok = rest_tokens
            .get(1)
            .ok_or_else(|| err(line_no, name_tok.col, "CONST requires an expression"))?;
        ParsedOp::Equ {
            name: name_tok.text.to_ascii_uppercase(),
            expr: join_tokens(&rest_tokens[1..]),
            col: expr_tok.col,
        }
    } else if is_assignment_form(&first.text, rest_tokens) {
        if !valid_ident(&first.text) {
            return Err(err(line_no, first.col, "invalid constant name"));
        }
        ParsedOp::Equ {
            name: first.text.to_ascii_uppercase(),
            expr: join_tokens(&rest_tokens[1..]),
            col: rest_tokens[1].col,
        }
    } else {
        // Remaining form: mnemonic operands or NAME = expr assignment.
        if valid_ident(&first.text) {
            ParsedOp::Instruction {
                mnemonic,
                ops: rest_tokens.to_vec(),
                col: first.col,
                text: trimmed.to_string(),
            }
        } else {
            return Err(err(line_no, first.col, "invalid mnemonic or syntax"));
        }
    };
    // `NAME = value`: tokenizer yields "NAME", "=", "value". The branch above
    // recognized "=" only when it is the second token; with a separate token
    // for "=" that is exactly rest_tokens[0]. If source wrote `NAME=value` it
    // is one token and will be rejected as an unknown mnemonic, which is fine.
    Ok(ParsedLine {
        line: line_no,
        label,
        op: Some(op),
    })
}

// --- expression evaluator -------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum ExprTok {
    Num(i64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,
    Pipe,
    Caret,
    Shl,
    Shr,
    Tilde,
    LParen,
    RParen,
}

fn lex_expr(s: &str, line_no: usize, col: usize) -> Result<Vec<ExprTok>, Diagnostic> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '0' && i + 1 < chars.len() && (chars[i + 1] == 'x' || chars[i + 1] == 'X') {
            i += 2;
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_hexdigit() || chars[i] == '_') {
                i += 1;
            }
            let text: String = chars[start..i].iter().filter(|&&c| c != '_').collect();
            if text.is_empty() {
                return Err(err(line_no, col + i, "expected hex digits"));
            }
            let v = i64::from_str_radix(&text, 16)
                .map_err(|_| err(line_no, col + start, "invalid hex number"))?;
            out.push(ExprTok::Num(v));
            continue;
        }
        if c == '0' && i + 1 < chars.len() && (chars[i + 1] == 'b' || chars[i + 1] == 'B') {
            i += 2;
            let start = i;
            while i < chars.len() && (chars[i] == '0' || chars[i] == '1' || chars[i] == '_') {
                i += 1;
            }
            let text: String = chars[start..i].iter().filter(|&&c| c != '_').collect();
            if text.is_empty() {
                return Err(err(line_no, col + i, "expected binary digits"));
            }
            let v = i64::from_str_radix(&text, 2)
                .map_err(|_| err(line_no, col + start, "invalid binary number"))?;
            out.push(ExprTok::Num(v));
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let text: String = chars[start..i].iter().filter(|&&c| c != '_').collect();
            if text.starts_with("0x") || text.starts_with("0X") {
                let v = i64::from_str_radix(&text[2..], 16)
                    .map_err(|_| err(line_no, col + start, "invalid number"))?;
                out.push(ExprTok::Num(v));
            } else {
                let v = text
                    .parse::<i64>()
                    .map_err(|_| err(line_no, col + start, format!("invalid number '{text}'")))?;
                out.push(ExprTok::Num(v));
            }
            continue;
        }
        if is_ident_start(c) {
            let start = i;
            i += 1;
            while i < chars.len() && is_ident_continue(chars[i]) {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            out.push(ExprTok::Ident(text.to_ascii_uppercase()));
            continue;
        }
        if c == '<' && i + 1 < chars.len() && chars[i + 1] == '<' {
            out.push(ExprTok::Shl);
            i += 2;
            continue;
        }
        if c == '>' && i + 1 < chars.len() && chars[i + 1] == '>' {
            out.push(ExprTok::Shr);
            i += 2;
            continue;
        }
        let tok = match c {
            '+' => ExprTok::Plus,
            '-' => ExprTok::Minus,
            '*' => ExprTok::Star,
            '/' => ExprTok::Slash,
            '%' => ExprTok::Percent,
            '&' => ExprTok::Amp,
            '|' => ExprTok::Pipe,
            '^' => ExprTok::Caret,
            '~' => ExprTok::Tilde,
            '(' => ExprTok::LParen,
            ')' => ExprTok::RParen,
            other => {
                return Err(err(
                    line_no,
                    col + i,
                    format!("unexpected character '{other}'"),
                ))
            }
        };
        out.push(tok);
        i += 1;
    }
    Ok(out)
}

struct ExprParser<'a> {
    toks: &'a [ExprTok],
    pos: usize,
    symbols: &'a BTreeMap<String, u16>,
    line: usize,
    col: usize,
}

impl ExprParser<'_> {
    fn peek(&self) -> Option<&ExprTok> {
        self.toks.get(self.pos)
    }
    fn next(&mut self) -> Option<&ExprTok> {
        let t = self.toks.get(self.pos);
        if t.is_some() {
            self.pos += 1;
        }
        t
    }
    fn parse_expr(&mut self) -> Result<i64, Diagnostic> {
        self.parse_bitor()
    }
    fn parse_bitor(&mut self) -> Result<i64, Diagnostic> {
        let mut v = self.parse_bitxor()?;
        while matches!(self.peek(), Some(ExprTok::Pipe)) {
            self.next();
            v |= self.parse_bitxor()?;
        }
        Ok(v)
    }
    fn parse_bitxor(&mut self) -> Result<i64, Diagnostic> {
        let mut v = self.parse_bitand()?;
        while matches!(self.peek(), Some(ExprTok::Caret)) {
            self.next();
            v ^= self.parse_bitand()?;
        }
        Ok(v)
    }
    fn parse_bitand(&mut self) -> Result<i64, Diagnostic> {
        let mut v = self.parse_shift()?;
        while matches!(self.peek(), Some(ExprTok::Amp)) {
            self.next();
            v &= self.parse_shift()?;
        }
        Ok(v)
    }
    fn parse_shift(&mut self) -> Result<i64, Diagnostic> {
        let mut v = self.parse_add()?;
        loop {
            match self.peek() {
                Some(ExprTok::Shl) => {
                    self.next();
                    let r = self.parse_add()?;
                    if !(0..=62).contains(&r) {
                        return Err(err(self.line, self.col, "shift amount out of range"));
                    }
                    v = v.wrapping_shl(r as u32);
                }
                Some(ExprTok::Shr) => {
                    self.next();
                    let r = self.parse_add()?;
                    if !(0..=63).contains(&r) {
                        return Err(err(self.line, self.col, "shift amount out of range"));
                    }
                    v = v.wrapping_shr(r as u32);
                }
                _ => break,
            }
        }
        Ok(v)
    }
    fn parse_add(&mut self) -> Result<i64, Diagnostic> {
        let mut v = self.parse_mul()?;
        loop {
            match self.peek() {
                Some(ExprTok::Plus) => {
                    self.next();
                    v = v.wrapping_add(self.parse_mul()?);
                }
                Some(ExprTok::Minus) => {
                    self.next();
                    v = v.wrapping_sub(self.parse_mul()?);
                }
                _ => break,
            }
        }
        Ok(v)
    }
    fn parse_mul(&mut self) -> Result<i64, Diagnostic> {
        let mut v = self.parse_unary()?;
        loop {
            match self.peek() {
                Some(ExprTok::Star) => {
                    self.next();
                    v = v.wrapping_mul(self.parse_unary()?);
                }
                Some(ExprTok::Slash) => {
                    self.next();
                    let r = self.parse_unary()?;
                    if r == 0 {
                        return Err(err(self.line, self.col, "division by zero"));
                    }
                    v /= r;
                }
                Some(ExprTok::Percent) => {
                    self.next();
                    let r = self.parse_unary()?;
                    if r == 0 {
                        return Err(err(self.line, self.col, "division by zero"));
                    }
                    v %= r;
                }
                _ => break,
            }
        }
        Ok(v)
    }
    fn parse_unary(&mut self) -> Result<i64, Diagnostic> {
        match self.peek().cloned() {
            Some(ExprTok::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(ExprTok::Minus) => {
                self.next();
                Ok(-self.parse_unary()?)
            }
            Some(ExprTok::Tilde) => {
                self.next();
                Ok(!self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }
    fn parse_primary(&mut self) -> Result<i64, Diagnostic> {
        match self.next().cloned() {
            Some(ExprTok::Num(v)) => Ok(v),
            Some(ExprTok::Ident(name)) => self
                .symbols
                .get(&name)
                .map(|&v| i64::from(v))
                .ok_or_else(|| err(self.line, self.col, format!("undefined symbol '{name}'"))),
            Some(ExprTok::LParen) => {
                let v = self.parse_expr()?;
                if !matches!(self.next(), Some(ExprTok::RParen)) {
                    return Err(err(self.line, self.col, "expected ')'"));
                }
                Ok(v)
            }
            Some(other) => Err(err(
                self.line,
                self.col,
                format!("unexpected token {other:?}"),
            )),
            None => Err(err(self.line, self.col, "expected expression")),
        }
    }
}

fn eval_expr(
    text: &str,
    symbols: &BTreeMap<String, u16>,
    line: usize,
    col: usize,
) -> Result<i64, Diagnostic> {
    let toks = lex_expr(text, line, col)?;
    if toks.is_empty() {
        return Err(err(line, col, "empty expression"));
    }
    let mut parser = ExprParser {
        toks: &toks,
        pos: 0,
        symbols,
        line,
        col,
    };
    let v = parser.parse_expr()?;
    if parser.pos != toks.len() {
        return Err(err(line, col, "trailing tokens in expression"));
    }
    Ok(v)
}

fn eval_u16(
    text: &str,
    symbols: &BTreeMap<String, u16>,
    line: usize,
    col: usize,
) -> Result<u16, Diagnostic> {
    let v = eval_expr(text, symbols, line, col)?;
    if !(0..=0xFFFF).contains(&v) {
        return Err(err(line, col, format!("value {v} does not fit in 16 bits")));
    }
    Ok(v as u16)
}

fn eval_u12(
    text: &str,
    symbols: &BTreeMap<String, u16>,
    line: usize,
    col: usize,
) -> Result<u16, Diagnostic> {
    let v = eval_expr(text, symbols, line, col)?;
    if !(0..=0xFFF).contains(&v) {
        return Err(err(
            line,
            col,
            format!("address {v} does not fit in 12 bits"),
        ));
    }
    Ok(v as u16)
}

fn eval_u8(
    text: &str,
    symbols: &BTreeMap<String, u16>,
    line: usize,
    col: usize,
) -> Result<u8, Diagnostic> {
    let v = eval_expr(text, symbols, line, col)?;
    if !(0..=0xFF).contains(&v) {
        return Err(err(line, col, format!("value {v} does not fit in 8 bits")));
    }
    Ok(v as u8)
}

fn eval_nibble(
    text: &str,
    symbols: &BTreeMap<String, u16>,
    line: usize,
    col: usize,
) -> Result<u8, Diagnostic> {
    let v = eval_expr(text, symbols, line, col)?;
    if !(0..=0xF).contains(&v) {
        return Err(err(line, col, format!("value {v} does not fit in 4 bits")));
    }
    Ok(v as u8)
}

// --- instruction encoder -------------------------------------------------

struct Encoder<'a> {
    symbols: &'a BTreeMap<String, u16>,
    line: usize,
}

impl Encoder<'_> {
    fn fail<T>(&self, col: usize, message: impl Into<String>) -> Result<T, Diagnostic> {
        Err(err(self.line, col, message))
    }
    fn reg(&self, token: &Token) -> Result<u8, Diagnostic> {
        let s = token.text.to_ascii_uppercase();
        let Some(hex) = s.strip_prefix('V') else {
            return self.fail(
                token.col,
                format!("expected register V0..VF, got '{}'", token.text),
            );
        };
        if hex.len() != 1 {
            return self.fail(token.col, format!("invalid register '{}'", token.text));
        }
        let digit = hex.chars().next().unwrap();
        let v = digit.to_digit(16).ok_or_else(|| {
            err(
                self.line,
                token.col,
                format!("invalid register '{}'", token.text),
            )
        })? as u8;
        Ok(v)
    }
    fn expect_ops<'b>(
        &self,
        ops: &'b [Token],
        count: usize,
        mnemonic: &str,
    ) -> Result<&'b [Token], Diagnostic> {
        if ops.len() != count {
            return self.fail(
                ops.first().map(|t| t.col).unwrap_or(1),
                format!("{mnemonic} expects {count} operand(s), got {}", ops.len()),
            );
        }
        Ok(ops)
    }
    fn imm8(&self, token: &Token) -> Result<u8, Diagnostic> {
        eval_u8(&token.text, self.symbols, self.line, token.col)
    }
    fn imm12(&self, token: &Token) -> Result<u16, Diagnostic> {
        eval_u12(&token.text, self.symbols, self.line, token.col)
    }
    fn encode(
        &self,
        mnemonic: &str,
        ops: &[Token],
        mnemonic_col: usize,
    ) -> Result<[u8; 2], Diagnostic> {
        let m = mnemonic.to_ascii_uppercase();
        let word = match m.as_str() {
            "CLS" => {
                self.expect_ops(ops, 0, &m)?;
                0x00E0
            }
            "RET" => {
                self.expect_ops(ops, 0, &m)?;
                0x00EE
            }
            "SYS" => {
                let ops = self.expect_ops(ops, 1, &m)?;
                self.imm12(&ops[0])?
            }
            "JP" => {
                if ops.len() == 1 {
                    0x1000 | self.imm12(&ops[0])?
                } else if ops.len() == 2 {
                    let r = self.reg(&ops[0])?;
                    if r != 0 {
                        return self.fail(ops[0].col, "JP V0, addr requires V0");
                    }
                    0xB000 | self.imm12(&ops[1])?
                } else {
                    return self.fail(mnemonic_col, "JP expects 1 or 2 operands");
                }
            }
            "CALL" => {
                let ops = self.expect_ops(ops, 1, &m)?;
                0x2000 | self.imm12(&ops[0])?
            }
            "SE" => {
                if ops.len() == 2 {
                    let x = self.reg(&ops[0])?;
                    if let Ok(y) = self.reg(&ops[1]) {
                        0x5000 | (u16::from(x) << 8) | (u16::from(y) << 4)
                    } else {
                        0x3000 | (u16::from(x) << 8) | u16::from(self.imm8(&ops[1])?)
                    }
                } else {
                    return self.fail(mnemonic_col, "SE expects 2 operands");
                }
            }
            "SNE" => {
                if ops.len() == 2 {
                    let x = self.reg(&ops[0])?;
                    if let Ok(y) = self.reg(&ops[1]) {
                        0x9000 | (u16::from(x) << 8) | (u16::from(y) << 4)
                    } else {
                        0x4000 | (u16::from(x) << 8) | u16::from(self.imm8(&ops[1])?)
                    }
                } else {
                    return self.fail(mnemonic_col, "SNE expects 2 operands");
                }
            }
            "LD" => self.encode_ld(ops, mnemonic_col)?,
            "ADD" => {
                if ops.len() == 2 {
                    if ops[0].text.eq_ignore_ascii_case("I") {
                        let x = self.reg(&ops[1])?;
                        0xF01E | (u16::from(x) << 8)
                    } else {
                        let x = self.reg(&ops[0])?;
                        if let Ok(y) = self.reg(&ops[1]) {
                            0x8004 | (u16::from(x) << 8) | (u16::from(y) << 4)
                        } else {
                            0x7000 | (u16::from(x) << 8) | u16::from(self.imm8(&ops[1])?)
                        }
                    }
                } else {
                    return self.fail(mnemonic_col, "ADD expects 2 operands");
                }
            }
            "OR" => self.alu(ops, mnemonic_col, &m, 1)?,
            "AND" => self.alu(ops, mnemonic_col, &m, 2)?,
            "XOR" => self.alu(ops, mnemonic_col, &m, 3)?,
            "SUB" => self.alu(ops, mnemonic_col, &m, 5)?,
            "SHR" => self.alu(ops, mnemonic_col, &m, 6)?,
            "SUBN" => self.alu(ops, mnemonic_col, &m, 7)?,
            "SHL" => self.alu(ops, mnemonic_col, &m, 0xE)?,
            "RND" => {
                let ops = self.expect_ops(ops, 2, &m)?;
                let x = self.reg(&ops[0])?;
                0xC000 | (u16::from(x) << 8) | u16::from(self.imm8(&ops[1])?)
            }
            "DRW" => {
                let ops = self.expect_ops(ops, 3, &m)?;
                let x = self.reg(&ops[0])?;
                let y = self.reg(&ops[1])?;
                let n = eval_nibble(&ops[2].text, self.symbols, self.line, ops[2].col)?;
                0xD000 | (u16::from(x) << 8) | (u16::from(y) << 4) | u16::from(n)
            }
            "SKP" => {
                let ops = self.expect_ops(ops, 1, &m)?;
                let x = self.reg(&ops[0])?;
                0xE09E | (u16::from(x) << 8)
            }
            "SKNP" => {
                let ops = self.expect_ops(ops, 1, &m)?;
                let x = self.reg(&ops[0])?;
                0xE0A1 | (u16::from(x) << 8)
            }
            _ => return self.fail(mnemonic_col, format!("unknown mnemonic '{mnemonic}'")),
        };
        Ok([(word >> 8) as u8, word as u8])
    }

    fn alu(
        &self,
        ops: &[Token],
        mnemonic_col: usize,
        m: &str,
        low: u16,
    ) -> Result<u16, Diagnostic> {
        if ops.len() != 2 {
            return self.fail(mnemonic_col, format!("{m} expects 2 operands"));
        }
        let x = self.reg(&ops[0])?;
        let y = self.reg(&ops[1])?;
        Ok(0x8000 | (u16::from(x) << 8) | (u16::from(y) << 4) | low)
    }

    fn encode_ld(&self, ops: &[Token], mnemonic_col: usize) -> Result<u16, Diagnostic> {
        if ops.len() != 2 {
            return self.fail(mnemonic_col, "LD expects 2 operands");
        }
        let a = ops[0].text.to_ascii_uppercase();
        let b = ops[1].text.to_ascii_uppercase();
        if a == "I" {
            return Ok(0xA000 | self.imm12(&ops[1])?);
        }
        if a == "DT" {
            let x = self.reg(&ops[1])?;
            return Ok(0xF015 | (u16::from(x) << 8));
        }
        if a == "ST" {
            let x = self.reg(&ops[1])?;
            return Ok(0xF018 | (u16::from(x) << 8));
        }
        if a == "[I]" {
            let x = self.reg(&ops[1])?;
            return Ok(0xF055 | (u16::from(x) << 8));
        }
        if a == "F" {
            let x = self.reg(&ops[1])?;
            return Ok(0xF029 | (u16::from(x) << 8));
        }
        if a == "B" {
            let x = self.reg(&ops[1])?;
            return Ok(0xF033 | (u16::from(x) << 8));
        }
        let x = self.reg(&ops[0])?;
        match b.as_str() {
            "DT" => Ok(0xF007 | (u16::from(x) << 8)),
            "K" => Ok(0xF00A | (u16::from(x) << 8)),
            "[I]" => Ok(0xF065 | (u16::from(x) << 8)),
            _ => {
                if let Ok(y) = self.reg(&ops[1]) {
                    Ok(0x8000 | (u16::from(x) << 8) | (u16::from(y) << 4))
                } else {
                    Ok(0x6000 | (u16::from(x) << 8) | u16::from(self.imm8(&ops[1])?))
                }
            }
        }
    }
}

fn item_len(item: &DataItem) -> usize {
    match item {
        DataItem::Expr { .. } => 1,
        DataItem::String(bytes) => bytes.len(),
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_data(
    items: &[DataItem],
    symbols: &BTreeMap<String, u16>,
    line_no: usize,
    addr: &mut u16,
    out: &mut [u8],
    origin: u16,
    line: usize,
    col: usize,
    text: &str,
    map: &mut Vec<SourceMapEntry>,
) -> Result<(), Diagnostic> {
    let start_addr = *addr;
    for item in items {
        match item {
            DataItem::Expr { text, col } => {
                let v = eval_u8(text, symbols, line_no, *col)?;
                let idx = (*addr - origin) as usize;
                out[idx] = v;
                *addr = addr
                    .checked_add(1)
                    .ok_or_else(|| err(line_no, *col, "address overflow"))?;
            }
            DataItem::String(bytes) => {
                for &b in bytes {
                    let idx = (*addr - origin) as usize;
                    out[idx] = b;
                    *addr = addr
                        .checked_add(1)
                        .ok_or_else(|| err(line_no, col, "address overflow"))?;
                }
            }
        }
    }
    map.push(SourceMapEntry {
        address: start_addr,
        length: *addr - start_addr,
        line,
        column: col,
        text: text.to_string(),
    });
    Ok(())
}

/// Assemble source with the standard CHIP-8 load address `0x200`.
pub fn assemble(source: &str) -> Result<Assembly, Diagnostic> {
    assemble_with_origin(source, 0x200)
}

/// Assemble source; output bytes begin at `origin` (default 0x200).
pub fn assemble_with_origin(source: &str, default_origin: u16) -> Result<Assembly, Diagnostic> {
    if default_origin > 0xFFF {
        return Err(err(1, 1, "origin must fit in 12 bits"));
    }
    let mut lines = Vec::new();
    for (i, raw) in source.lines().enumerate() {
        lines.push(parse_line(i + 1, raw)?);
    }

    let mut symbols: BTreeMap<String, u16> = BTreeMap::new();
    let mut addr: u16 = default_origin;
    let mut max_addr: u16 = default_origin;
    let mut ended = false;

    for parsed in &lines {
        if ended {
            break;
        }
        if let Some((name, col)) = &parsed.label {
            if symbols.contains_key(name) {
                return Err(err(parsed.line, *col, format!("duplicate symbol '{name}'")));
            }
            symbols.insert(name.clone(), addr);
        }
        let Some(op) = &parsed.op else {
            continue;
        };
        match op {
            ParsedOp::Org { expr, col } => {
                let new_addr = eval_u12(expr, &symbols, parsed.line, *col)?;
                if new_addr < default_origin {
                    return Err(err(
                        parsed.line,
                        *col,
                        format!("origin {new_addr:#x} is below default origin {default_origin:#x}"),
                    ));
                }
                if new_addr < addr {
                    return Err(err(parsed.line, *col, "origin must not move backwards"));
                }
                addr = new_addr;
                max_addr = max_addr.max(addr);
            }
            ParsedOp::Equ { name, expr, col } => {
                if symbols.contains_key(name) {
                    return Err(err(parsed.line, *col, format!("duplicate symbol '{name}'")));
                }
                let v = eval_u16(expr, &symbols, parsed.line, *col)?;
                symbols.insert(name.clone(), v);
            }
            ParsedOp::Db { items, .. } => {
                let len: usize = items.iter().map(item_len).sum();
                let end = addr as usize + len;
                if end > 0x1000 {
                    return Err(err(parsed.line, 1, "program exceeds CHIP-8 address space"));
                }
                addr = end as u16;
                max_addr = max_addr.max(addr);
            }
            ParsedOp::Dw { items, col } => {
                if addr as usize + items.len() * 2 > 0x1000 {
                    return Err(err(
                        parsed.line,
                        *col,
                        "program exceeds CHIP-8 address space",
                    ));
                }
                addr += (items.len() * 2) as u16;
                max_addr = max_addr.max(addr);
            }
            ParsedOp::Ds { count, col } => {
                let n = eval_expr(count, &symbols, parsed.line, *col)?;
                if !(0..=0x1000).contains(&n) {
                    return Err(err(parsed.line, *col, "DS count out of range"));
                }
                let end = addr as usize + n as usize;
                if end > 0x1000 {
                    return Err(err(
                        parsed.line,
                        *col,
                        "program exceeds CHIP-8 address space",
                    ));
                }
                addr = end as u16;
                max_addr = max_addr.max(addr);
            }
            ParsedOp::Sprite { name, items, col } => {
                if symbols.contains_key(name) {
                    return Err(err(parsed.line, *col, format!("duplicate symbol '{name}'")));
                }
                symbols.insert(name.clone(), addr);
                let len: usize = items.iter().map(item_len).sum();
                let end = addr as usize + len;
                if end > 0x1000 {
                    return Err(err(
                        parsed.line,
                        *col,
                        "program exceeds CHIP-8 address space",
                    ));
                }
                addr = end as u16;
                max_addr = max_addr.max(addr);
            }
            ParsedOp::End => ended = true,
            ParsedOp::Instruction { col, .. } => {
                if addr > 0xFFD {
                    return Err(err(
                        parsed.line,
                        *col,
                        "program exceeds CHIP-8 address space",
                    ));
                }
                addr += 2;
                max_addr = max_addr.max(addr);
            }
        }
    }

    // `NAME = expr` was parsed with name in `label` and op Instruction? No:
    // `NAME = expr` produces Equ with name NAME directly via parse_line's
    // branch below, so nothing extra is needed here.

    let size = (max_addr - default_origin) as usize;
    let mut bytes = vec![0u8; size];
    let mut map = Vec::new();
    addr = default_origin;
    ended = false;
    for parsed in &lines {
        if ended {
            break;
        }
        let Some(op) = &parsed.op else {
            continue;
        };
        match op {
            ParsedOp::Org { expr, col } => {
                let new_addr = eval_u12(expr, &symbols, parsed.line, *col)?;
                if new_addr < addr {
                    return Err(err(parsed.line, *col, "origin must not move backwards"));
                }
                addr = new_addr;
            }
            ParsedOp::Equ { .. } => {}
            ParsedOp::Db { items, col } => {
                emit_data(
                    items,
                    &symbols,
                    parsed.line,
                    &mut addr,
                    &mut bytes,
                    default_origin,
                    parsed.line,
                    *col,
                    "DB",
                    &mut map,
                )?;
            }
            ParsedOp::Dw { items, col } => {
                let start_addr = addr;
                for (text, col) in items {
                    let v = eval_u16(text, &symbols, parsed.line, *col)?;
                    let idx = (addr - default_origin) as usize;
                    bytes[idx] = (v >> 8) as u8;
                    bytes[idx + 1] = v as u8;
                    addr += 2;
                }
                map.push(SourceMapEntry {
                    address: start_addr,
                    length: addr - start_addr,
                    line: parsed.line,
                    column: *col,
                    text: "DW".into(),
                });
            }
            ParsedOp::Ds { count, col } => {
                let n = eval_expr(count, &symbols, parsed.line, *col)? as usize;
                let start_addr = addr;
                addr += n as u16;
                map.push(SourceMapEntry {
                    address: start_addr,
                    length: n as u16,
                    line: parsed.line,
                    column: *col,
                    text: "DS".into(),
                });
            }
            ParsedOp::Sprite { name, items, col } => {
                let start_addr = addr;
                let _ = name;
                let _ = start_addr;
                emit_data(
                    items,
                    &symbols,
                    parsed.line,
                    &mut addr,
                    &mut bytes,
                    default_origin,
                    parsed.line,
                    *col,
                    "SPRITE",
                    &mut map,
                )?;
            }
            ParsedOp::End => ended = true,
            ParsedOp::Instruction {
                mnemonic,
                ops,
                col,
                text,
            } => {
                let encoder = Encoder {
                    symbols: &symbols,
                    line: parsed.line,
                };
                let encoded = encoder.encode(mnemonic, ops, *col)?;
                let idx = (addr - default_origin) as usize;
                bytes[idx] = encoded[0];
                bytes[idx + 1] = encoded[1];
                map.push(SourceMapEntry {
                    address: addr,
                    length: 2,
                    line: parsed.line,
                    column: *col,
                    text: text.clone(),
                });
                addr += 2;
            }
        }
    }

    Ok(Assembly {
        bytes,
        origin: default_origin,
        symbols,
        source_map: map,
    })
}
