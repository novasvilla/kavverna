use crate::Segment;
use std::time::Duration;

/// Speech this close to the end of the buffer may still be cut mid-word, so two passes agreeing
/// on it proves nothing.
const SETTLING_MARGIN: Duration = Duration::from_secs(1);

/// How many leading segments of `current` read the same as in `previous` and end far enough
/// from `buffer_end` that the next pass cannot change them.
pub fn settled_prefix(previous: &[Segment], current: &[Segment], buffer_end: Duration) -> usize {
    previous
        .iter()
        .zip(current)
        .take_while(|(before, now)| {
            before.text.trim() == now.text.trim() && now.end + SETTLING_MARGIN <= buffer_end
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Segment;
    use std::time::Duration;

    fn segment(text: &str, start_ms: u64, end_ms: u64) -> Segment {
        Segment {
            text: text.into(),
            start: Duration::from_millis(start_ms),
            end: Duration::from_millis(end_ms),
        }
    }

    #[test]
    fn two_passes_agreeing_on_the_first_segment_settle_it() {
        let prev = [segment(" hola a todos", 0, 3000), segment(" esto es", 3000, 6000)];
        let cur = [segment("hola a todos ", 0, 3000), segment(" esto es una prueba", 3000, 7000)];
        assert_eq!(settled_prefix(&prev, &cur, Duration::from_secs(10)), 1);
    }

    #[test]
    fn a_segment_ending_half_a_second_before_the_buffer_end_is_never_settled() {
        let prev = [segment("hola", 0, 9500)];
        let cur = [segment("hola", 0, 9500)];
        assert_eq!(settled_prefix(&prev, &cur, Duration::from_secs(10)), 0);
    }

    #[test]
    fn a_segment_ending_exactly_one_second_before_the_buffer_end_is_settled() {
        let prev = [segment("hola", 0, 9000)];
        let cur = [segment("hola", 0, 9000)];
        assert_eq!(settled_prefix(&prev, &cur, Duration::from_secs(10)), 1);
    }

    #[test]
    fn segments_the_previous_pass_never_saw_are_not_settled() {
        let prev = [segment("uno", 0, 1000)];
        let cur = [segment("uno", 0, 1000), segment("dos", 1000, 2000)];
        assert_eq!(settled_prefix(&prev, &cur, Duration::from_secs(10)), 1);
    }

    #[test]
    fn agreement_stops_at_the_first_disagreement() {
        let prev =
            [segment("uno", 0, 1000), segment("dos", 1000, 2000), segment("tres", 2000, 3000)];
        let cur =
            [segment("uno", 0, 1000), segment("dosis", 1000, 2000), segment("tres", 2000, 3000)];
        assert_eq!(settled_prefix(&prev, &cur, Duration::from_secs(10)), 1);
    }

    #[test]
    fn a_short_buffer_settles_nothing() {
        let prev = [segment("hola", 0, 300)];
        let cur = [segment("hola", 0, 300)];
        assert_eq!(settled_prefix(&prev, &cur, Duration::from_millis(500)), 0);
    }
}
