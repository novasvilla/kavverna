struct Command {
    phrase: &'static str,
    mark: &'static str,
    /// Matched even without punctuation around it. Only for phrases nobody says as prose.
    bare: bool,
    ends_sentence: bool,
}

const fn mark(phrase: &'static str, mark: &'static str) -> Command {
    Command { phrase, mark, bare: false, ends_sentence: false }
}

const fn sentence_end(phrase: &'static str, mark: &'static str) -> Command {
    Command { phrase, mark, bare: false, ends_sentence: true }
}

// Longest first, so "punto y aparte" is never read as "punto".
const SPANISH: &[Command] = &[
    sentence_end("punto y aparte", ".\n\n"),
    sentence_end("punto y seguido", "."),
    Command { phrase: "nueva línea", mark: "\n", bare: true, ends_sentence: false },
    mark("dos puntos", ":"),
    sentence_end("punto", "."),
    mark("coma", ","),
];

const ENGLISH: &[Command] = &[
    sentence_end("new paragraph", "\n\n"),
    Command { phrase: "new line", mark: "\n", bare: true, ends_sentence: false },
    sentence_end("full stop", "."),
    sentence_end("period", "."),
    mark("comma", ","),
];

const DELIMITERS: &[char] = &[',', '.', ';', ':'];

/// Replaces spoken punctuation with the mark it names.
///
/// Whisper writes a spoken command set off by its own punctuation ("y, coma, si"), so a command
/// counts only when punctuation stands on both sides of it, or on one side with the text's edge
/// on the other. That keeps "que no se coma la tarta" intact. The punctuation Whisper put around
/// the command is dropped, since the command replaces it.
pub fn apply(text: &str, language: &str) -> String {
    let commands = match language {
        "es" => SPANISH,
        "en" => ENGLISH,
        _ => return text.to_owned(),
    };
    let words = word_spans(text);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut capitalise_next = false;
    let mut index = 0;

    while index < words.len() {
        let Some((command, length)) = commands.iter().find_map(|command| {
            matches_at(text, &words, index, command.phrase).map(|length| (command, length))
        }) else {
            index += 1;
            continue;
        };
        let first = words[index];
        let last = words[index + length - 1];
        let before = index.checked_sub(1).map_or(0, |previous| words[previous].1);
        let after = words.get(index + length).map_or(text.len(), |next| next.0);

        let left = before + text[before..first.0].trim_end_matches(is_consumable).len();
        let right =
            last.1 + (after - last.1 - text[last.1..after].trim_start_matches(is_consumable).len());
        let left_punctuated = text[left..first.0].contains(DELIMITERS);
        let right_punctuated = text[last.1..right].contains(DELIMITERS);
        let at_start = left == 0;
        let at_end = right == text.len();
        let delimited =
            (left_punctuated && (right_punctuated || at_end)) || (right_punctuated && at_start);

        if !(delimited || command.bare) {
            index += 1;
            continue;
        }

        push(&mut out, &text[cursor..left.max(cursor)], capitalise_next);
        out.push_str(command.mark);
        if !at_end && !command.mark.ends_with('\n') {
            out.push(' ');
        }
        capitalise_next = command.ends_sentence;
        cursor = right;
        index += length;
    }
    push(&mut out, &text[cursor..], capitalise_next);
    out
}

fn is_consumable(c: char) -> bool {
    c.is_whitespace() || DELIMITERS.contains(&c)
}

fn word_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = None;
    for (offset, c) in text.char_indices() {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(offset),
            (false, Some(begun)) => {
                spans.push((begun, offset));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(begun) = start {
        spans.push((begun, text.len()));
    }
    spans
}

/// The number of words the phrase covers when it starts at `index`, separated only by spaces.
fn matches_at(text: &str, words: &[(usize, usize)], index: usize, phrase: &str) -> Option<usize> {
    let mut length = 0;
    for expected in phrase.split(' ') {
        let (start, end) = *words.get(index + length)?;
        if length > 0 && !text[words[index + length - 1].1..start].chars().all(char::is_whitespace)
        {
            return None;
        }
        if text[start..end].to_lowercase() != expected {
            return None;
        }
        length += 1;
    }
    Some(length)
}

fn push(out: &mut String, chunk: &str, capitalise: bool) {
    let mut chars = chunk.chars();
    match chars.next() {
        Some(first) if capitalise => {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
        _ => out.push_str(chunk),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comma_whisper_set_off_with_commas_becomes_one_comma() {
        assert_eq!(
            apply(
                "compara la salida con pactl y, coma, si hace falta, coma, abre un pull request.",
                "es"
            ),
            "compara la salida con pactl y, si hace falta, abre un pull request."
        );
    }

    #[test]
    fn coma_inside_a_clause_is_a_word() {
        assert_eq!(apply("que no se coma la tarta", "es"), "que no se coma la tarta");
    }

    #[test]
    fn coma_with_punctuation_on_one_side_only_is_a_word() {
        assert_eq!(apply("que no se coma, la tarta", "es"), "que no se coma, la tarta");
    }

    #[test]
    fn coma_alone_is_a_word() {
        assert_eq!(apply("coma", "es"), "coma");
    }

    #[test]
    fn punto_y_aparte_starts_a_capitalised_paragraph() {
        assert_eq!(
            apply("primera línea, punto y aparte, segunda", "es"),
            "primera línea.\n\nSegunda"
        );
    }

    #[test]
    fn nueva_linea_breaks_the_line_even_undelimited() {
        assert_eq!(apply("hola nueva línea adiós", "es"), "hola\nadiós");
    }

    #[test]
    fn a_full_stop_at_the_end_replaces_whisper_own() {
        assert_eq!(apply("abre un pull request, punto.", "es"), "abre un pull request.");
    }

    #[test]
    fn punto_y_seguido_wins_over_punto() {
        assert_eq!(apply("uno, punto y seguido, dos", "es"), "uno. Dos");
    }

    #[test]
    fn dos_puntos_needs_delimiting() {
        assert_eq!(apply("lista, dos puntos, pan", "es"), "lista: pan");
        assert_eq!(apply("los dos puntos clave", "es"), "los dos puntos clave");
    }

    #[test]
    fn commands_match_regardless_of_case() {
        assert_eq!(apply("hola. Coma, adiós", "es"), "hola, adiós");
    }

    #[test]
    fn text_around_a_command_is_left_byte_for_byte() {
        assert_eq!(apply("¿3.5 «sí», coma, «no»?", "es"), "¿3.5 «sí», «no»?");
    }

    #[test]
    fn a_full_stop_capitalises_what_follows() {
        assert_eq!(apply("hola, punto, adiós", "es"), "hola. Adiós");
        assert_eq!(apply("hello, full stop, goodbye", "en"), "hello. Goodbye");
    }

    #[test]
    fn a_comma_does_not_capitalise() {
        assert_eq!(apply("hola, coma, adiós", "es"), "hola, adiós");
    }

    #[test]
    fn english_comma() {
        assert_eq!(apply("first, comma, second", "en"), "first, second");
    }

    #[test]
    fn english_full_stop_and_period() {
        assert_eq!(apply("one, full stop, two, period.", "en"), "one. Two.");
    }

    #[test]
    fn english_new_line_and_new_paragraph() {
        assert_eq!(apply("one new line two", "en"), "one\ntwo");
        assert_eq!(apply("one, new paragraph, two", "en"), "one\n\nTwo");
    }

    #[test]
    fn a_language_without_commands_is_left_alone() {
        assert_eq!(apply("eins, comma, zwei", "de"), "eins, comma, zwei");
    }
}
