//! The engraver's trace: what it decided and why, as lines of text, for
//! the engraving debugger (`docs/ENGRAVING-DEBUG.md`). Off unless a
//! layout is run inside [`capture`]; then each decision that is traced
//! adds a line. It costs one thread-local check otherwise.
//!
//! The lines are words separated by spaces, the first naming the record,
//! in the vocabulary of LilyPond's own trace (`nix/lilypond-trace.patch`)
//! where the two describe the same thing, so that they can be set side by
//! side: `SPRING`, `ROD`, `LINE` (a candidate line's force), `PICK` (the
//! lines chosen), and others per stage.

use std::cell::RefCell;

thread_local! {
    static SINK: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

/// Runs `f` with the trace on, returning what it gave and the lines traced.
/// (Nested captures each get their own lines.)
pub fn capture<R>(f: impl FnOnce() -> R) -> (R, Vec<String>) {
    let outer = SINK.with(|s| s.borrow_mut().replace(Vec::new()));
    let r = f();
    let lines = SINK.with(|s| std::mem::replace(&mut *s.borrow_mut(), outer)).unwrap_or_default();
    (r, lines)
}

/// Whether the trace is on (to skip work done only for it).
pub fn on() -> bool {
    SINK.with(|s| s.borrow().is_some())
}

/// Adds a line, when the trace is on.
pub fn line(text: impl FnOnce() -> String) {
    SINK.with(|s| {
        if let Some(v) = s.borrow_mut().as_mut() {
            v.push(text());
        }
    });
}

/// `trace!("SPRING {} {}", a, b)`: a line, formatted only when the trace
/// is on.
#[macro_export]
macro_rules! trace {
    ($($t:tt)*) => {
        $crate::trace::line(|| format!($($t)*))
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn captures_only_inside() {
        crate::trace!("LOST {}", 1);
        let ((), lines) = super::capture(|| {
            crate::trace!("KEPT {}", 2);
            let ((), inner) = super::capture(|| crate::trace!("INNER"));
            assert_eq!(inner, vec!["INNER"]);
        });
        assert_eq!(lines, vec!["KEPT 2"]);
        assert!(!super::on());
    }
}
