//! Ground-truth token scrubber (0.3.0 — the lexical-leak fix).
//!
//! The 2026-12-31 battery rerun (api-consensus-pilot-2026-12-30
//! RESULTS-RERUN.md §6.5) filed an own goal: pilot question L3 asked "…so
//! consumers stop re-deriving the cell taxonomy kind. What is that key name?"
//! with ground truth `cell_kind` — the question leaked the answer by
//! construction. MiniMax-M3.1-Flash's "correct" answer on that cell was
//! lexical extraction, NOT fleet knowledge (it answered `kind` — wrong — on
//! the same question in the first draw). Weak models pattern-match prompt
//! wording instead of reasoning, so a leaky prompt silently fabricates a
//! "knowledgeable" seat.
//!
//! This module is the pre-flight that makes that impossible: every panel
//! prompt is scanned against the ground-truth answer's token set, and a
//! leaking prompt is REFUSED (hard error with a leak report naming each
//! token and where it occurs) — never downgraded to a warning.
//!
//! Token set extracted from a ground-truth answer:
//! * **numeric literals** — every digit-run (`474.7`, `87.4`, `299792458`),
//!   matched with non-digit boundaries, comma-insensitive (`5,063` matches
//!   `5063`);
//! * **distinctive words** — every alphanumeric token of length >= 3 after
//!   splitting GT on all non-alphanumerics AND `_` (`cell_kind` -> `cell` +
//!   `kind`), minus a built-in stopword list, matched whole-token
//!   case-insensitively;
//! * **exact phrases** — every sliding window of >= 3 consecutive GT words,
//!   matched as a contiguous word sequence.
//!
//! Allowlist: an unavoidable context word (e.g. the crate name `fleet-cell`
//! when the answer is `cell_kind`) may be allowlisted WITH AN EXPLICIT
//! REASON. Allowed hits never reject, but every allowance is recorded as a
//! receipt entry (token, reason, occurrence count) so a human auditor can
//! re-review each waiver. An allow entry without a reason is an error.
//!
//! Deterministic and zero-dependency: pure tokenization + matching, no
//! randomness, no locale, no regex crate.

use crate::json::Json;

/// Schema tag for leak-scan receipt JSON objects.
pub const LEAK_SCAN_SCHEMA: &str = "consensus-watch/leak-scan/v1";

/// Minimum word length for a distinctive-word leak token.
pub const MIN_WORD_LEN: usize = 3;

/// Minimum consecutive GT words for an exact-phrase leak token.
pub const MIN_PHRASE_WORDS: usize = 3;

/// Conservative English stopword list: these GT words never become
/// single-word leak tokens (they are unavoidable in any question prose).
/// This is NOT a general NLP stopword list — it is the exact set this
/// scrubber uses, pinned by the `stopwords_are_not_leak_tokens` KAT.
pub const STOPWORDS: &[&str] = &[
    "a", "about", "above", "after", "again", "all", "also", "an", "and", "any", "are", "as", "at",
    "be", "because", "been", "before", "being", "between", "both", "but", "by", "can", "could",
    "did", "do", "does", "each", "even", "every", "few", "for", "from", "further", "had", "has",
    "have", "he", "her", "here", "him", "his", "how", "i", "if", "in", "into", "is", "it", "its",
    "just", "may", "me", "might", "more", "most", "must", "my", "no", "nor", "not", "of", "on",
    "once", "only", "or", "other", "our", "out", "over", "own", "re", "same", "she", "should",
    "so", "some", "such", "than", "that", "the", "their", "them", "then", "there", "these", "they",
    "this", "those", "through", "too", "under", "until", "up", "us", "use", "used", "very", "was",
    "we", "were", "what", "when", "where", "which", "while", "who", "whom", "why", "will", "with",
    "would", "you", "your",
];

fn is_stopword(w: &str) -> bool {
    STOPWORDS.contains(&w)
}

/// True for chars kept inside a raw token ([A-Za-z0-9_]) — `_` is kept so
/// `cell_kind` survives as one raw token before the GT split rule.
fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Split text into raw tokens: maximal runs of `[A-Za-z0-9_]`, lowercased.
/// Everything else (spaces, hyphens, slashes, punctuation, newlines) is a
/// separator, so `fleet-cell` yields `fleet`,`cell`.
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        if is_word_char(c) {
            cur.push(c.to_ascii_lowercase());
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// True if `t` contains at least one digit.
fn has_digit(t: &str) -> bool {
    t.chars().any(|c| c.is_ascii_digit())
}

/// True if `t` has at least one ASCII letter.
fn has_letter(t: &str) -> bool {
    t.chars().any(|c| c.is_ascii_alphabetic())
}

/// Extract numeric literal tokens from a ground-truth answer: maximal runs
/// of digits with internal `.` (decimal) and `,` (thousands) separators,
/// commas stripped, e.g. `474.7` -> ["474.7"], `87.4%` -> ["87.4"].
fn numeric_tokens(gt: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let chars: Vec<char> = gt.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let mut tok = String::new();
            let mut j = i;
            while j < chars.len() {
                let c = chars[j];
                if c.is_ascii_digit() {
                    tok.push(c);
                    j += 1;
                } else if (c == '.' || c == ',')
                    && j + 1 < chars.len()
                    && chars[j + 1].is_ascii_digit()
                {
                    if c == '.' {
                        tok.push(c);
                    }
                    j += 1;
                } else {
                    break;
                }
            }
            while tok.ends_with('.') {
                tok.pop();
            }
            if has_digit(&tok) && !out.iter().any(|t: &String| t == &tok) {
                out.push(tok);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// The classes of leak tokens a ground-truth answer contributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenClass {
    /// A numeric literal of the answer (comma-insensitive).
    Numeric,
    /// A distinctive word of the answer (len >= MIN_WORD_LEN, not stopword).
    Word,
    /// An exact run of >= MIN_PHRASE_WORDS consecutive answer words.
    Phrase,
}

impl TokenClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            TokenClass::Numeric => "numeric",
            TokenClass::Word => "word",
            TokenClass::Phrase => "phrase",
        }
    }
}

/// One ground-truth-derived token to look for in a prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GtToken {
    pub text: String,
    pub class: TokenClass,
}

/// GT word stream: tokenize, split each raw token further on `_`, drop
/// empties. Digit-only words are kept here (the caller routes them to the
/// numeric rule); order and dedup are preserved.
pub fn gt_words(ground_truth: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for t in tokenize(ground_truth) {
        for w in t.split('_') {
            if w.is_empty() {
                continue;
            }
            if !words.iter().any(|x| x == w) {
                words.push(w.to_string());
            }
        }
    }
    words
}

/// Build the full GT token set of an answer.
pub fn extract_gt_tokens(ground_truth: &str) -> Vec<GtToken> {
    let mut out: Vec<GtToken> = Vec::new();
    for n in numeric_tokens(ground_truth) {
        out.push(GtToken {
            text: n,
            class: TokenClass::Numeric,
        });
    }
    let words = gt_words(ground_truth);
    for w in &words {
        if !has_letter(w) {
            continue; // pure-digit tokens belong to the numeric rule
        }
        if w.len() >= MIN_WORD_LEN && !is_stopword(w) && !out.iter().any(|t| &t.text == w) {
            out.push(GtToken {
                text: w.clone(),
                class: TokenClass::Word,
            });
        }
    }
    if words.len() >= MIN_PHRASE_WORDS {
        for k in MIN_PHRASE_WORDS..=words.len() {
            for s in 0..=(words.len() - k) {
                let phrase = words[s..s + k].join(" ");
                if !out.iter().any(|t| t.text == phrase) {
                    out.push(GtToken {
                        text: phrase,
                        class: TokenClass::Phrase,
                    });
                }
            }
        }
    }
    out
}

/// One located leak: which GT token, which class, and where it hit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeakHit {
    pub token: String,
    pub class: &'static str,
    /// 1-based line of the prompt where the hit starts.
    pub line: usize,
    /// 1-based column (char index) of the hit start.
    pub col: usize,
    /// The prompt line containing the hit (clipped).
    pub context: String,
}

/// A hard leak finding: the prompt must NOT be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeakReport {
    pub item_id: String,
    pub ground_truth: String,
    pub hits: Vec<LeakHit>,
}

impl LeakReport {
    pub fn to_json(&self) -> Json {
        let mut o = Json::obj();
        o.insert("schema", Json::Str(LEAK_SCAN_SCHEMA.into()));
        o.insert("status", Json::Str("rejected".into()));
        o.insert("item_id", Json::Str(self.item_id.clone()));
        o.insert("ground_truth", Json::Str(self.ground_truth.clone()));
        let hits: Vec<Json> = self
            .hits
            .iter()
            .map(|h| {
                let mut j = Json::obj();
                j.insert("token", Json::Str(h.token.clone()));
                j.insert("class", Json::Str(h.class.into()));
                j.insert("line", Json::Int(h.line as i64));
                j.insert("col", Json::Int(h.col as i64));
                j.insert("context", Json::Str(h.context.clone()));
                j
            })
            .collect();
        o.insert("hits", Json::Arr(hits));
        o
    }
    /// Human-readable multi-line report ("which tokens, where").
    pub fn render(&self) -> String {
        let mut s = format!(
            "LEAK REJECT item={}: prompt contains {} ground-truth token hit(s) (GT='{}'):",
            self.item_id,
            self.hits.len(),
            self.ground_truth
        );
        for h in &self.hits {
            s.push_str(&format!(
                "\n  [{}] '{}' at line {}:col {}: {}",
                h.class, h.token, h.line, h.col, h.context
            ));
        }
        s
    }
}

/// An allowlisted GT token that DID occur: recorded, not rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedHit {
    pub token: String,
    pub class: &'static str,
    pub reason: String,
    pub count: usize,
}

/// Clean-scan receipt: the prompt may be sent, with every allowance audited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanReceipt {
    pub item_id: String,
    pub gt_tokens_checked: usize,
    pub allowed: Vec<AllowedHit>,
}

impl ScanReceipt {
    pub fn to_json(&self) -> Json {
        let mut o = Json::obj();
        o.insert("schema", Json::Str(LEAK_SCAN_SCHEMA.into()));
        o.insert("status", Json::Str("clean".into()));
        o.insert("item_id", Json::Str(self.item_id.clone()));
        o.insert(
            "gt_tokens_checked",
            Json::Int(self.gt_tokens_checked as i64),
        );
        let al: Vec<Json> = self
            .allowed
            .iter()
            .map(|a| {
                let mut j = Json::obj();
                j.insert("token", Json::Str(a.token.clone()));
                j.insert("class", Json::Str(a.class.into()));
                j.insert("reason", Json::Str(a.reason.clone()));
                j.insert("count", Json::Int(a.count as i64));
                j
            })
            .collect();
        o.insert("allowed", Json::Arr(al));
        o
    }
}

/// One allowlist entry: a GT token waived with an explicit reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowEntry {
    pub token: String,
    pub reason: String,
}

/// Scan options: allowlist entries (each MUST carry a non-empty reason).
#[derive(Debug, Clone, Default)]
pub struct ScanOpts {
    pub allow: Vec<AllowEntry>,
}

impl ScanOpts {
    pub fn new() -> ScanOpts {
        ScanOpts::default()
    }
    /// Allow token `t` (case-insensitive) with explicit `reason`.
    /// Prefer [`ScanOpts::try_allow`] at boundaries: it rejects empty reasons.
    pub fn allow(mut self, t: &str, reason: &str) -> ScanOpts {
        self.allow.push(AllowEntry {
            token: t.to_ascii_lowercase(),
            reason: reason.to_string(),
        });
        self
    }
    pub fn try_allow(&mut self, t: &str, reason: &str) -> Result<(), String> {
        let r = reason.trim();
        if r.is_empty() {
            return Err(format!(
                "allowlist entry '{}' rejected: an allow MUST carry an explicit reason \
                 (leak waivers are audited via receipts)",
                t
            ));
        }
        self.allow.push(AllowEntry {
            token: t.to_ascii_lowercase(),
            reason: r.to_string(),
        });
        Ok(())
    }
    fn reason_for(&self, token: &str) -> Option<&str> {
        self.allow
            .iter()
            .find(|a| a.token == token)
            .map(|a| a.reason.as_str())
    }
}

/// (line, col) + context line of every raw token occurrence in the prompt.
fn word_positions(prompt: &str, want: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(want);
    let mut line = 1usize;
    let mut col = 1usize;
    let mut in_word = false;
    for c in prompt.chars() {
        if is_word_char(c) {
            if !in_word {
                if out.len() < want {
                    out.push((line, col));
                }
                in_word = true;
            }
            col += 1;
        } else {
            in_word = false;
            if c == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
    }
    out
}

fn line_at(prompt: &str, line: usize) -> String {
    let l = prompt.lines().nth(line.saturating_sub(1)).unwrap_or("");
    l.chars().take(400).collect()
}

/// Locate all occurrences of one GT token in the prompt.
/// Word tokens match whole raw tokens (case-insensitive) or any `_`-split
/// part of one (`fleet-cell` contains `cell`; `cell_kind` contains both);
/// numeric tokens match digit-delimited occurrences, comma-insensitive;
/// phrase tokens match contiguous word sequences.
fn find_occurrences(prompt: &str, tok: &GtToken) -> Vec<(usize, usize, String)> {
    let mut hits: Vec<(usize, usize, String)> = Vec::new();
    match tok.class {
        TokenClass::Numeric => {
            let p: Vec<char> = prompt.chars().filter(|c| *c != ',').collect();
            let t: Vec<char> = tok.text.chars().collect();
            if t.is_empty() {
                return hits;
            }
            let mut i = 0;
            while i + t.len() <= p.len() {
                if p[i..i + t.len()] == t[..] {
                    let before_ok = i == 0
                        || (!p[i - 1].is_ascii_digit() && p[i - 1] != '.' && p[i - 1] != ',');
                    let after = i + t.len();
                    let after_ok =
                        after == p.len() || (!p[after].is_ascii_digit() && p[after] != '.');
                    if before_ok && after_ok {
                        hits.push(num_pos(prompt, i, &tok.text));
                    }
                }
                i += 1;
            }
        }
        TokenClass::Word => {
            let words = tokenize(prompt);
            let positions = word_positions(prompt, words.len());
            for (wi, w) in words.iter().enumerate() {
                let hit = w == &tok.text || w.split('_').any(|s| s == tok.text);
                if hit {
                    let (line, col) = positions[wi];
                    hits.push((line, col, line_at(prompt, line)));
                }
            }
        }
        TokenClass::Phrase => {
            let words = tokenize(prompt);
            let phrase: Vec<&str> = tok.text.split(' ').collect();
            let positions = word_positions(prompt, words.len());
            if phrase.len() >= 2 && words.len() >= phrase.len() {
                for s in 0..=(words.len() - phrase.len()) {
                    if words[s..s + phrase.len()]
                        .iter()
                        .zip(phrase.iter())
                        .all(|(w, p)| w == p)
                    {
                        let (line, col) = positions[s];
                        hits.push((line, col, line_at(prompt, line)));
                    }
                }
            }
        }
    }
    hits
}

/// Map an offset in the comma-stripped prompt back to a prompt position.
fn num_pos(prompt: &str, commaless_idx: usize, needle: &str) -> (usize, usize, String) {
    // Walk the original prompt, skipping commas, until `commaless_idx` chars
    // of the comma-stripped stream have been consumed.
    let mut seen = 0;
    let mut line = 1;
    let mut col = 1;
    for c in prompt.chars() {
        if seen == commaless_idx {
            break;
        }
        if c != ',' {
            seen += 1;
        }
        if c == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    let _ = needle;
    (line, col, line_at(prompt, line))
}

/// Scan one rendered panel prompt against one ground-truth answer.
/// `Ok(ScanReceipt)` = safe to send (with audited allowances);
/// `Err(LeakReport)` = REFUSE to send — this is a hard error by design.
pub fn scan_prompt(
    item_id: &str,
    prompt: &str,
    ground_truth: &str,
    opts: &ScanOpts,
) -> Result<ScanReceipt, LeakReport> {
    let toks = extract_gt_tokens(ground_truth);
    let mut hard: Vec<LeakHit> = Vec::new();
    let mut allowed: Vec<AllowedHit> = Vec::new();
    for t in &toks {
        let occ = find_occurrences(prompt, t);
        if occ.is_empty() {
            continue;
        }
        match opts.reason_for(&t.text) {
            Some(reason) => {
                if let Some(a) = allowed.iter_mut().find(|a| a.token == t.text) {
                    a.count += occ.len();
                } else {
                    allowed.push(AllowedHit {
                        token: t.text.clone(),
                        class: t.class.as_str(),
                        reason: reason.to_string(),
                        count: occ.len(),
                    });
                }
            }
            None => {
                for (line, col, context) in occ {
                    hard.push(LeakHit {
                        token: t.text.clone(),
                        class: t.class.as_str(),
                        line,
                        col,
                        context,
                    });
                }
            }
        }
    }
    if hard.is_empty() {
        Ok(ScanReceipt {
            item_id: item_id.to_string(),
            gt_tokens_checked: toks.len(),
            allowed,
        })
    } else {
        Err(LeakReport {
            item_id: item_id.to_string(),
            ground_truth: ground_truth.to_string(),
            hits: hard,
        })
    }
}
