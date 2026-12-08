//! Split a command string into words, POSIX-shell style.
//!
//! Rex execs a session's command directly, so a configured agent command such as
//! `claude --model "opus 5"` has to be split into its arguments by `rw`.

use anyhow::{Result, bail};

/// Split `input` into words. Supports single quotes, double quotes (with `\"`,
/// `\\`, `\$` and `` \` `` escapes) and backslash escapes outside quotes.
pub fn split(input: &str) -> Result<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => word.push(c),
                        None => bail!("unterminated single quote in {input:?}"),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(c @ ('"' | '\\' | '$' | '`')) => word.push(c),
                            Some(c) => {
                                word.push('\\');
                                word.push(c);
                            }
                            None => bail!("unterminated double quote in {input:?}"),
                        },
                        Some(c) => word.push(c),
                        None => bail!("unterminated double quote in {input:?}"),
                    }
                }
            }
            '\\' => {
                in_word = true;
                match chars.next() {
                    Some(c) => word.push(c),
                    None => bail!("trailing backslash in {input:?}"),
                }
            }
            c => {
                in_word = true;
                word.push(c);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::split;

    fn s(input: &str) -> Vec<String> {
        split(input).unwrap()
    }

    #[test]
    fn splits_on_whitespace() {
        assert_eq!(s("  claude  --resume\tx "), ["claude", "--resume", "x"]);
    }

    #[test]
    fn empty_input_has_no_words() {
        assert!(s("   ").is_empty());
    }

    #[test]
    fn handles_quotes_and_escapes() {
        assert_eq!(
            s(r#"agent --msg "hello \"world\"" 'it''s' a\ b """#),
            ["agent", "--msg", "hello \"world\"", "its", "a b", ""]
        );
        assert_eq!(s(r#""a\nb""#), [r"a\nb"]);
        assert_eq!(s("pre'fix'\"ed\""), ["prefixed"]);
    }

    #[test]
    fn rejects_unterminated_quotes() {
        assert!(split("claude 'oops").is_err());
        assert!(split("claude \"oops").is_err());
        assert!(split("claude oops\\").is_err());
    }
}
