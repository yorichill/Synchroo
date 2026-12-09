//! Access rules: a tiny boolean language over item counts and options.
//!
//! ```text
//! Mothwing Cloak || Mantis Claw          any of two items
//! Crystal Heart && (Isma's Tear || ACID) both sides
//! GRUBS:10                               at least 10 of a token
//! option:ProficientCombat                a player option is on
//! !option:RandomizeElevatorPass          a player option is off
//! true / false
//! ```

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    True,
    False,
    /// At least `count` of a token (item name, event or item effect).
    Has(String, u32),
    /// A player option evaluates to non-zero.
    Option(String),
    /// A player option evaluates to zero (`!option:Name`).
    NotOption(String),
    All(Vec<Rule>),
    Any(Vec<Rule>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleError {
    pub rule: String,
    pub message: String,
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid rule {:?}: {}", self.rule, self.message)
    }
}

impl std::error::Error for RuleError {}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    And,
    Or,
    Open,
    Close,
    Term(String),
}

fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let mut out = vec![];
    let mut term = String::new();
    // Parentheses inside a name, as in `Dectus Medallion (Left)`, are part of the name.
    let mut name_parens = 0usize;
    let mut chars = src.chars().peekable();
    let flush = |term: &mut String, out: &mut Vec<Tok>| {
        let t = term.trim();
        if !t.is_empty() {
            out.push(Tok::Term(t.to_string()));
        }
        term.clear();
    };
    while let Some(c) = chars.next() {
        match c {
            '&' | '|' => {
                if chars.peek() != Some(&c) {
                    return Err(format!("single '{c}', use '{c}{c}'"));
                }
                chars.next();
                flush(&mut term, &mut out);
                name_parens = 0;
                out.push(if c == '&' { Tok::And } else { Tok::Or });
            }
            '(' if !term.trim().is_empty() => {
                name_parens += 1;
                term.push(c);
            }
            ')' if name_parens > 0 => {
                name_parens -= 1;
                term.push(c);
            }
            '(' => {
                flush(&mut term, &mut out);
                out.push(Tok::Open);
            }
            ')' => {
                flush(&mut term, &mut out);
                out.push(Tok::Close);
            }
            _ => term.push(c),
        }
    }
    flush(&mut term, &mut out);
    Ok(out)
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn expr(&mut self) -> Result<Rule, String> {
        let mut parts = vec![self.conj()?];
        while self.peek() == Some(&Tok::Or) {
            self.pos += 1;
            parts.push(self.conj()?);
        }
        Ok(if parts.len() == 1 {
            parts.pop().unwrap()
        } else {
            Rule::Any(parts)
        })
    }

    fn conj(&mut self) -> Result<Rule, String> {
        let mut parts = vec![self.atom()?];
        while self.peek() == Some(&Tok::And) {
            self.pos += 1;
            parts.push(self.atom()?);
        }
        Ok(if parts.len() == 1 {
            parts.pop().unwrap()
        } else {
            Rule::All(parts)
        })
    }

    fn atom(&mut self) -> Result<Rule, String> {
        match self.toks.get(self.pos).cloned() {
            Some(Tok::Open) => {
                self.pos += 1;
                let inner = self.expr()?;
                if self.peek() != Some(&Tok::Close) {
                    return Err("missing ')'".into());
                }
                self.pos += 1;
                Ok(inner)
            }
            Some(Tok::Term(t)) => {
                self.pos += 1;
                Ok(term(&t))
            }
            Some(other) => Err(format!("unexpected {other:?}")),
            None => Err("unexpected end of rule".into()),
        }
    }
}

fn term(t: &str) -> Rule {
    match t {
        "true" => return Rule::True,
        "false" => return Rule::False,
        _ => {}
    }
    if let Some(opt) = t.strip_prefix("!option:") {
        return Rule::NotOption(opt.trim().to_string());
    }
    if let Some(opt) = t.strip_prefix("option:") {
        return Rule::Option(opt.trim().to_string());
    }
    if let Some((name, n)) = t.rsplit_once(':') {
        if let Ok(n) = n.trim().parse::<u32>() {
            return Rule::Has(name.trim().to_string(), n);
        }
    }
    Rule::Has(t.to_string(), 1)
}

impl Rule {
    pub fn parse(src: &str) -> Result<Rule, RuleError> {
        let err = |message: String| RuleError {
            rule: src.to_string(),
            message,
        };
        let toks = tokenize(src).map_err(err)?;
        if toks.is_empty() {
            return Ok(Rule::True);
        }
        let mut p = Parser { toks, pos: 0 };
        let rule = p.expr().map_err(err)?;
        if p.pos != p.toks.len() {
            return Err(err(format!("unexpected {:?}", p.toks[p.pos])));
        }
        Ok(rule)
    }

    /// Parse a list of rules that must all hold (the YAML `rules: [...]` field).
    pub fn parse_all(rules: &[String]) -> Result<Rule, RuleError> {
        let mut parts = rules
            .iter()
            .map(|r| Rule::parse(r))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(match parts.len() {
            0 => Rule::True,
            1 => parts.pop().unwrap(),
            _ => Rule::All(parts),
        })
    }

    /// Every token name the rule reads.
    pub fn tokens(&self, out: &mut Vec<String>) {
        match self {
            Rule::Has(t, _) => out.push(t.clone()),
            Rule::All(v) | Rule::Any(v) => v.iter().for_each(|r| r.tokens(out)),
            _ => {}
        }
    }

    /// Every option name the rule reads.
    pub fn options(&self, out: &mut Vec<String>) {
        match self {
            Rule::Option(o) | Rule::NotOption(o) => out.push(o.clone()),
            Rule::All(v) | Rule::Any(v) => v.iter().for_each(|r| r.options(out)),
            _ => {}
        }
    }
}

/// A rule with token names replaced by indices, for fast evaluation.
#[derive(Debug, Clone, PartialEq)]
pub enum Compiled {
    True,
    False,
    Has(usize, u32),
    All(Vec<Compiled>),
    Any(Vec<Compiled>),
}

impl Compiled {
    /// `token` maps a name to its index; options are resolved now.
    pub fn compile(
        rule: &Rule,
        token: &mut impl FnMut(&str) -> Option<usize>,
        option: &impl Fn(&str) -> bool,
    ) -> Result<Compiled, String> {
        Ok(match rule {
            Rule::True => Compiled::True,
            Rule::False => Compiled::False,
            Rule::Option(o) => {
                if option(o) {
                    Compiled::True
                } else {
                    Compiled::False
                }
            }
            Rule::NotOption(o) => {
                if option(o) {
                    Compiled::False
                } else {
                    Compiled::True
                }
            }
            Rule::Has(t, n) => match token(t) {
                Some(i) => Compiled::Has(i, *n),
                None => return Err(format!("unknown item or event {t:?}")),
            },
            // An option that is off makes its branch impossible: fold it away, so a
            // location behind a disabled option compiles to `False` and can be dropped.
            Rule::All(v) => {
                let parts = v
                    .iter()
                    .map(|r| Compiled::compile(r, token, option))
                    .collect::<Result<Vec<_>, _>>()?;
                if parts.contains(&Compiled::False) {
                    Compiled::False
                } else {
                    Compiled::All(parts)
                }
            }
            Rule::Any(v) => {
                let parts = v
                    .iter()
                    .map(|r| Compiled::compile(r, token, option))
                    .collect::<Result<Vec<_>, _>>()?;
                if !parts.is_empty() && parts.iter().all(|p| *p == Compiled::False) {
                    Compiled::False
                } else {
                    Compiled::Any(parts)
                }
            }
        })
    }

    pub fn eval(&self, counts: &[f64]) -> bool {
        match self {
            Compiled::True => true,
            Compiled::False => false,
            Compiled::Has(i, n) => counts[*i] >= f64::from(*n),
            Compiled::All(v) => v.iter().all(|r| r.eval(counts)),
            Compiled::Any(v) => v.iter().any(|r| r.eval(counts)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(t: &str, n: u32) -> Rule {
        Rule::Has(t.into(), n)
    }

    #[test]
    fn parses_names_with_spaces_and_apostrophes() {
        assert_eq!(
            Rule::parse("Crystal Heart && Isma's Tear").unwrap(),
            Rule::All(vec![has("Crystal Heart", 1), has("Isma's Tear", 1)])
        );
    }

    #[test]
    fn and_binds_tighter_than_or() {
        assert_eq!(
            Rule::parse("A || B && C").unwrap(),
            Rule::Any(vec![has("A", 1), Rule::All(vec![has("B", 1), has("C", 1)])])
        );
        assert_eq!(
            Rule::parse("(A || B) && C").unwrap(),
            Rule::All(vec![Rule::Any(vec![has("A", 1), has("B", 1)]), has("C", 1)])
        );
    }

    #[test]
    fn counts_options_and_literals() {
        assert_eq!(Rule::parse("GRUBS:10").unwrap(), has("GRUBS", 10));
        assert_eq!(
            Rule::parse("option:ProficientCombat").unwrap(),
            Rule::Option("ProficientCombat".into())
        );
        assert_eq!(
            Rule::parse("!option:Elevators").unwrap(),
            Rule::NotOption("Elevators".into())
        );
        assert_eq!(Rule::parse("true").unwrap(), Rule::True);
        assert_eq!(Rule::parse("  ").unwrap(), Rule::True);
    }

    #[test]
    fn parentheses_inside_names_are_kept() {
        assert_eq!(
            Rule::parse("Dectus Medallion (Left) && (Dectus Medallion (Right) || Torrent)")
                .unwrap(),
            Rule::All(vec![
                has("Dectus Medallion (Left)", 1),
                Rule::Any(vec![has("Dectus Medallion (Right)", 1), has("Torrent", 1)])
            ])
        );
    }

    #[test]
    fn rejects_malformed_rules() {
        assert!(Rule::parse("A & B").is_err());
        assert!(Rule::parse("(A || B").is_err());
        assert!(Rule::parse("A &&").is_err());
        assert!(Rule::parse("A B ) C").is_err());
    }

    #[test]
    fn evaluates_compiled_rules() {
        let rule = Rule::parse("(A || B:2) && option:Hard").unwrap();
        let names = ["A", "B"];
        let mut lookup = |t: &str| names.iter().position(|n| *n == t);
        let on = Compiled::compile(&rule, &mut lookup, &|_| true).unwrap();
        let off = Compiled::compile(&rule, &mut lookup, &|_| false).unwrap();
        assert!(on.eval(&[1.0, 0.0]));
        assert!(!on.eval(&[0.0, 1.0]));
        assert!(on.eval(&[0.0, 2.0]));
        assert!(!off.eval(&[1.0, 2.0]));
        assert!(Compiled::compile(&Rule::parse("C").unwrap(), &mut lookup, &|_| true).is_err());
    }
}
