//! Minimal zero-dependency JSON parser/serializer for consensus-watch.
//! Supports exactly what the `consensus-watch/claims/v1` input and
//! `consensus-watch/v1` report shapes need: objects, arrays, strings,
//! numbers, bools, null.

use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Int(i64),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

impl Json {
    pub fn obj() -> Json {
        Json::Obj(BTreeMap::new())
    }
    pub fn insert(&mut self, k: &str, v: Json) {
        if let Json::Obj(m) = self {
            m.insert(k.to_string(), v);
        }
    }
    pub fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.get(k),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        if let Json::Str(s) = self {
            Some(s)
        } else {
            None
        }
    }
    /// Borrow as an array (0.3.0 additive; v1/v2 report shapes).
    pub fn as_arr(&self) -> Option<&Vec<Json>> {
        if let Json::Arr(a) = self {
            Some(a)
        } else {
            None
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            Json::Int(i) => Some(*i as f64),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Int(i) => Some(*i),
            Json::Num(n) => Some(*n as i64),
            _ => None,
        }
    }
    pub fn to_string_pretty(&self, indent: usize) -> String {
        let mut s = String::new();
        write_pretty(self, indent, 0, &mut s);
        s
    }
}

fn write_pretty(j: &Json, indent: usize, depth: usize, out: &mut String) {
    let pad = " ".repeat(indent * depth);
    let pad2 = " ".repeat(indent * (depth + 1));
    match j {
        Json::Obj(m) if !m.is_empty() => {
            out.push('{');
            out.push('\n');
            let n = m.len();
            for (i, (k, v)) in m.iter().enumerate() {
                let _ = write!(out, "{}{}: ", pad2, quote(k));
                write_pretty(v, indent, depth + 1, out);
                if i + 1 < n {
                    out.push(',');
                }
                out.push('\n');
            }
            let _ = write!(out, "{}}}", pad);
        }
        Json::Obj(_) => out.push_str("{}"),
        Json::Arr(a) if !a.is_empty() => {
            out.push('[');
            out.push('\n');
            for (i, v) in a.iter().enumerate() {
                out.push_str(&pad2);
                write_pretty(v, indent, depth + 1, out);
                if i + 1 < a.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            let _ = write!(out, "{pad}]");
        }
        Json::Arr(_) => out.push_str("[]"),
        _ => out.push_str(&scalar(j)),
    }
}

fn scalar(j: &Json) -> String {
    match j {
        Json::Null => "null".into(),
        Json::Bool(b) => b.to_string(),
        Json::Int(i) => i.to_string(),
        Json::Num(n) => {
            if n.is_finite() && *n == (*n as i64 as f64) && n.abs() < 1e15 {
                format!("{:.1}", n)
            } else {
                format!("{}", n)
            }
        }
        Json::Str(s) => quote(s),
        Json::Arr(_) | Json::Obj(_) => unreachable!(),
    }
}

pub fn quote(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

pub fn parse(src: &str) -> Result<Json, String> {
    let b: Vec<char> = src.chars().collect();
    let mut p = P { b: &b, i: 0 };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.i != p.b.len() {
        return Err(format!("trailing input at char {}", p.i));
    }
    Ok(v)
}

struct P<'a> {
    b: &'a [char],
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<char> {
        self.b.get(self.i).copied()
    }
    fn eat(&mut self, c: char) -> Result<(), String> {
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at char {}", c, self.i))
        }
    }
    fn value(&mut self) -> Result<Json, String> {
        match self
            .peek()
            .ok_or_else(|| "unexpected end of input".to_string())?
        {
            '{' => self.object(),
            '[' => self.array(),
            '"' => Ok(Json::Str(self.string()?)),
            't' => {
                self.lit("true")?;
                Ok(Json::Bool(true))
            }
            'f' => {
                self.lit("false")?;
                Ok(Json::Bool(false))
            }
            'n' => {
                self.lit("null")?;
                Ok(Json::Null)
            }
            _ => self.number(),
        }
    }
    fn lit(&mut self, s: &str) -> Result<(), String> {
        for c in s.chars() {
            self.eat(c)?;
        }
        Ok(())
    }
    fn object(&mut self) -> Result<Json, String> {
        self.eat('{')?;
        let mut m = BTreeMap::new();
        self.ws();
        if self.peek() == Some('}') {
            self.i += 1;
            return Ok(Json::Obj(m));
        }
        loop {
            self.ws();
            let k = self.string()?;
            self.ws();
            self.eat(':')?;
            self.ws();
            let v = self.value()?;
            m.insert(k, v);
            self.ws();
            match self.peek() {
                Some(',') => {
                    self.i += 1;
                }
                Some('}') => {
                    self.i += 1;
                    return Ok(Json::Obj(m));
                }
                _ => return Err(format!("expected ',' or '}}' at char {}", self.i)),
            }
        }
    }
    fn array(&mut self) -> Result<Json, String> {
        self.eat('[')?;
        let mut a = Vec::new();
        self.ws();
        if self.peek() == Some(']') {
            self.i += 1;
            return Ok(Json::Arr(a));
        }
        loop {
            self.ws();
            a.push(self.value()?);
            self.ws();
            match self.peek() {
                Some(',') => {
                    self.i += 1;
                }
                Some(']') => {
                    self.i += 1;
                    return Ok(Json::Arr(a));
                }
                _ => return Err(format!("expected ',' or ']' at char {}", self.i)),
            }
        }
    }
    fn string(&mut self) -> Result<String, String> {
        self.eat('"')?;
        let mut s = String::new();
        loop {
            let c = self
                .b
                .get(self.i)
                .copied()
                .ok_or_else(|| "unterminated string".to_string())?;
            self.i += 1;
            match c {
                '"' => return Ok(s),
                '\\' => {
                    let e = self
                        .b
                        .get(self.i)
                        .copied()
                        .ok_or_else(|| "bad escape".to_string())?;
                    self.i += 1;
                    match e {
                        '"' => s.push('"'),
                        '\\' => s.push('\\'),
                        '/' => s.push('/'),
                        'n' => s.push('\n'),
                        'r' => s.push('\r'),
                        't' => s.push('\t'),
                        'b' => s.push('\u{8}'),
                        'f' => s.push('\u{c}'),
                        'u' => {
                            let mut cp = 0u32;
                            for _ in 0..4 {
                                let h = self
                                    .b
                                    .get(self.i)
                                    .copied()
                                    .ok_or_else(|| "bad \\u".to_string())?;
                                self.i += 1;
                                cp = cp * 16
                                    + h.to_digit(16).ok_or_else(|| "bad hex digit".to_string())?;
                            }
                            if let Some(ch) = char::from_u32(cp) {
                                s.push(ch);
                            }
                        }
                        _ => return Err(format!("bad escape '\\{}'", e)),
                    }
                }
                c => s.push(c),
            }
        }
    }
    fn number(&mut self) -> Result<Json, String> {
        let start = self.i;
        if self.peek() == Some('-') {
            self.i += 1;
        }
        let mut is_float = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                self.i += 1;
            } else if c == '.' || c == 'e' || c == 'E' {
                is_float = true;
                self.i += 1;
            } else if c == '+' || c == '-' {
                self.i += 1;
            } else {
                break;
            }
        }
        let t: String = self.b[start..self.i].iter().collect();
        if t.is_empty() {
            return Err(format!("invalid value at char {}", start));
        }
        if is_float {
            t.parse::<f64>().map(Json::Num).map_err(|e| e.to_string())
        } else {
            match t.parse::<i64>() {
                Ok(i) => Ok(Json::Int(i)),
                Err(_) => t.parse::<f64>().map(Json::Num).map_err(|e| e.to_string()),
            }
        }
    }
}
