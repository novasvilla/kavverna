/// Words Whisper does not know, and what it tends to write instead of them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Vocabulary {
    pub words: Vec<String>,
    /// Pairs of (what Whisper wrote, the word meant).
    pub replacements: Vec<(String, String)>,
}

impl Vocabulary {
    /// Whisper's initial prompt, which biases decoding toward these spellings.
    pub fn prompt(&self) -> String {
        if self.words.is_empty() {
            return String::new();
        }
        format!("{}.", self.words.join(", "))
    }

    pub fn correct(&self, text: &str) -> String {
        self.replacements
            .iter()
            .filter(|(alias, _)| !alias.is_empty())
            .fold(text.to_owned(), |text, (alias, word)| replace_whole_word(&text, alias, word))
    }
}

fn replace_whole_word(text: &str, alias: &str, word: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut previous: Option<char> = None;
    for (start, c) in text.char_indices() {
        let at_boundary = !previous.is_some_and(char::is_alphanumeric);
        previous = Some(c);
        if start < cursor || !at_boundary {
            continue;
        }
        let Some(length) = prefix_length(&text[start..], alias) else {
            continue;
        };
        if text[start + length..].chars().next().is_some_and(char::is_alphanumeric) {
            continue;
        }
        out.push_str(&text[cursor..start]);
        out.push_str(word);
        cursor = start + length;
    }
    out.push_str(&text[cursor..]);
    out
}

/// Bytes of `text` that spell `alias` ignoring case, compared character by character because
/// lowercasing can change a string's length and with it every offset after.
fn prefix_length(text: &str, alias: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    for expected in alias.chars() {
        let (_, actual) = chars.next()?;
        if !actual.to_lowercase().eq(expected.to_lowercase()) {
            return None;
        }
    }
    Some(chars.next().map_or(text.len(), |(offset, _)| offset))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vocabulary() -> Vocabulary {
        Vocabulary {
            words: vec!["Kavverna".into(), "PipeWire".into()],
            replacements: vec![
                ("caverna".into(), "Kavverna".into()),
                ("pywire".into(), "PipeWire".into()),
            ],
        }
    }

    #[test]
    fn the_prompt_lists_the_words() {
        assert_eq!(vocabulary().prompt(), "Kavverna, PipeWire.");
    }

    #[test]
    fn no_words_make_no_prompt() {
        assert_eq!(Vocabulary { words: vec![], replacements: vec![] }.prompt(), "");
    }

    #[test]
    fn aliases_are_replaced_whatever_their_case() {
        assert_eq!(
            vocabulary().correct("sobre caverna, PyWire y la nueva"),
            "sobre Kavverna, PipeWire y la nueva"
        );
    }

    #[test]
    fn an_alias_inside_a_longer_word_is_left_alone() {
        assert_eq!(vocabulary().correct("cavernas"), "cavernas");
        assert_eq!(vocabulary().correct("lacaverna"), "lacaverna");
    }

    #[test]
    fn an_alias_of_several_words_is_replaced() {
        let v = Vocabulary {
            words: vec!["pactl".into()],
            replacements: vec![("pack T1".into(), "pactl".into())],
        };
        assert_eq!(v.correct("usa Pack t1 ahora"), "usa pactl ahora");
    }

    #[test]
    fn non_ascii_text_keeps_its_offsets() {
        let v = Vocabulary {
            words: vec!["Kavverna".into()],
            replacements: vec![("caverna".into(), "Kavverna".into())],
        };
        assert_eq!(v.correct("ÁÉÍ caverna ñandú CAVERNA"), "ÁÉÍ Kavverna ñandú Kavverna");
    }
}
