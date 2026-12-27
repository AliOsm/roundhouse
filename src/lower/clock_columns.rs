//! Not a datetime's codec for a `t.time` column: Rails keeps the time of day alone, on 2000-01-01.

use crate::app::App;
use crate::expr::{Expr, ExprNode};
use crate::ident::Symbol;
use crate::schema::ColumnType;
use crate::span::Span;
use crate::ty::Ty;

/// Not one way: one `App` may be lowered for several targets.
pub fn mark(app: &mut App, ruby_family: bool) {
    for column in app.schema.tables.values_mut().flat_map(|table| &mut table.columns) {
        match column.col_type {
            ColumnType::Time if ruby_family && !column.array => column.col_type = ColumnType::Clock,
            ColumnType::Clock if !ruby_family => column.col_type = ColumnType::Time,
            _ => {}
        }
    }
}

pub fn has_clock_column(app: &App) -> bool {
    app.schema.tables.values().any(|table| table.columns.iter().any(|c| c.col_type == ColumnType::Clock))
}

/// Not a guess at any other form, which only a runtime can read.
pub fn stored_text(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let number = |text: &str, digits: std::ops::RangeInclusive<usize>| {
        (digits.contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse::<u32>().ok()).flatten()
    };
    let clock = match raw.split_once([' ', 'T']) {
        Some((day, clock)) => {
            let mut parts = day.split('-');
            number(parts.next()?, 4..=4)?;
            number(parts.next()?, 2..=2)?;
            number(parts.next()?, 2..=2)?;
            parts.next().is_none().then_some(clock)?
        }
        None => raw,
    };
    let (clock, fraction) = clock.split_once('.').unwrap_or((clock, ""));
    let mut parts = clock.split(':');
    let hour = number(parts.next()?, 1..=2).filter(|h| *h < 24)?;
    let min = number(parts.next()?, 2..=2).filter(|m| *m < 60)?;
    let sec = match parts.next() {
        Some(sec) => number(sec, 2..=2).filter(|s| *s < 60)?,
        None if fraction.is_empty() => 0,
        None => return None,
    };
    if parts.next().is_some() || (raw.ends_with('.') || !fraction.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let micros: String = fraction.chars().chain("000000".chars()).take(6).collect();
    Some(format!("2000-01-01 {hour:02}:{min:02}:{sec:02}.{micros}"))
}

/// Not the attribute's cast: Rails serializes a fixture's value without `Time.zone`.
pub(crate) fn fixture_text(value: Expr) -> Expr {
    let support = Expr::new(Span::synthetic(), ExprNode::Const { path: vec![Symbol::from("ActiveSupport")] });
    let text = ExprNode::Send { recv: Some(support), method: Symbol::from("clock_query_text"), args: vec![value], block: None, parenthesized: true };
    super::typing::with_ty(Expr::new(Span::synthetic(), text), Ty::Union { variants: vec![Ty::Str, Ty::Nil].into() })
}

pub(crate) fn is_fixture_text(value: &Expr) -> bool {
    matches!(&*value.node, ExprNode::Send { recv: Some(r), method, .. }
        if method.as_str() == "clock_query_text" && matches!(&*r.node, ExprNode::Const { path } if path.len() == 1 && path[0].as_str() == "ActiveSupport"))
}

#[cfg(test)]
mod tests {
    use super::stored_text;

    #[test]
    fn a_clock_written_plainly_is_stored_on_its_day() {
        for (raw, want) in [
            ("9:30", "09:30:00.000000"),
            ("09:30:15", "09:30:15.000000"),
            ("2026-05-06 07:08:09.5", "07:08:09.500000"),
            ("2026-05-06T07:08:09.1234567", "07:08:09.123456"),
        ] {
            assert_eq!(stored_text(raw).as_deref(), Some(format!("2000-01-01 {want}").as_str()), "{raw}");
        }
        for raw in ["", "junk", "3:04 PM", "24:00", "09:60", "09:30.5", "09:30:15.", "09:30Z", "5", "2026-05-06"] {
            assert_eq!(stored_text(raw), None, "{raw}");
        }
    }
}
