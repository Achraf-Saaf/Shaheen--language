/// Whether a log's Arabic came out double-encoded.
///
/// Mojibake Arabic is Latin-1 supplement characters (`à`–`ÿ`), because
/// `Ø§Ø®Ø·Ø§` is what UTF-8 Arabic bytes look like when they are decoded as
/// Windows-1252 and then re-encoded. Real Arabic output uses U+0600..U+06FF and
/// never puts three of those Latin-1 characters in a row, so their presence
/// says the binary was built from mis-encoded source — the compiler's bug, not
/// the user's.
fn looks_mojibake(text: &str) -> bool {
    let longest_run = text
        .chars()
        .map(|c| matches!(c, '\u{a0}'..='\u{ff}' | '\u{152}' | '\u{153}' | '\u{2013}'..='\u{2026}'))
        .fold((0usize, 0usize), |(best, run), is_suspect| {
            if is_suspect {
                let run = run + 1;
                (best.max(run), run)
            } else {
                (best, 0)
            }
        })
        .0;
    longest_run >= 3
}
