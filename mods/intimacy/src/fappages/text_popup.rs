//! Wraps a client's message for the text popup.
//! (Kino141 fork addition, kept out of the upstream file so upstream merges stay clean.)

/// One-line preview of a text for the message popup: game colour / button tags (`~...~`) dropped,
/// whitespace collapsed, cut at a word boundary to at most `max` characters with "...".
pub(super) fn text_popup_body(msg: &str, max: usize) -> String {
    let mut plain = String::new();
    let mut in_tag = false;
    for c in msg.chars() {
        match c {
            '~' => in_tag = !in_tag,
            _ if in_tag => {}
            c if c.is_whitespace() => {
                if !plain.ends_with(' ') && !plain.is_empty() {
                    plain.push(' ');
                }
            }
            c => plain.push(c),
        }
    }
    let plain = plain.trim_end().to_owned();
    if plain.chars().count() <= max {
        return plain;
    }
    let cut: String = plain.chars().take(max.saturating_sub(3)).collect();
    let cut = match cut.rfind(' ') {
        Some(i) if i > max / 2 => cut[..i].to_owned(),
        _ => cut,
    };
    format!("{}...", cut.trim_end_matches([' ', ',', '.', '-']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_popup_body_strips_tags_and_cuts_at_a_word() {
        assert_eq!(text_popup_body("~g~Hey~s~  there\n you", 110), "Hey there you");
        let long = "Saw your Fappages profile and had to hit you up. Want a private strip and pole show right in your living room tonight";
        let out = text_popup_body(long, 60);
        assert!(out.ends_with("...") && out.chars().count() <= 60, "{out}");
        assert!(out.starts_with("Saw your Fappages profile"));
    }
}
