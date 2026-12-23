//! Fitting one line of text into a width budget.

/// Truncate `text` with a trailing ellipsis so it fits in `max_w` according
/// to the injected measurement. Returns the text unchanged when it already
/// fits; degrades to a bare ellipsis when nothing fits.
pub fn ellipsize(text: &str, max_w: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return text.to_string();
    }
    const ELLIPSIS: char = '…';
    let mut best = ELLIPSIS.to_string();
    for (i, _) in text.char_indices().skip(1) {
        let mut candidate = text[..i].to_string();
        candidate.push(ELLIPSIS);
        if measure(&candidate) <= max_w {
            best = candidate;
        } else {
            break;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn char_measure(text: &str) -> f32 {
        text.chars().count() as f32 * 7.0
    }

    #[test]
    fn test_ellipsize_keeps_short_labels_and_truncates_long_ones_within_budget() {
        let cases: [(&str, f32, &str); 3] = [
            ("Scale", 100.0, "Scale"),
            // 15 chars = 105px; an 8-char budget keeps a prefix plus "…".
            ("Angular Damping", 60.0, "Angular…"),
            // No prefix fits: a bare ellipsis is the floor.
            ("Anything", 3.0, "…"),
        ];
        for (label, budget, expected) in cases {
            assert_eq!(ellipsize(label, budget, char_measure), expected, "{label:?} in {budget}px");
        }
    }
}
