//! The history as a list shows it: one worded row per entry, the steps that turn the rows shown
//! into the rows wanted, and the window of rows a scroll asks for.

use crate::entry::MAX_CHARACTERS;
use crate::{Kind, Summary, Window};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

/// The kind a person would name: a text that is one web address is a link. Judged on the
/// preview, which keeps the start of the text, and a link longer than the cut is still one
/// address with no spaces in it.
pub fn kind_name(kind: Kind, preview: &str) -> &'static str {
    let address = preview.trim().trim_end_matches('\u{2026}');
    let link = (address.starts_with("https://") || address.starts_with("http://"))
        && !address.contains(char::is_whitespace);
    if kind == Kind::Text && link { "link" } else { kind.as_str() }
}

/// One row as the list draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: i64,
    pub kind: Kind,
    pub kind_name: &'static str,
    pub preview: String,
    pub pinned: bool,
    /// Milliseconds since the epoch, which is what a QML Date takes.
    pub copied_at: i64,
    pub copied_at_text: String,
    /// A local path, empty for none.
    pub thumbnail: String,
    pub thumbnail_width: i32,
    pub thumbnail_height: i32,
}

impl Row {
    pub fn from_summary(summary: &Summary, now: Option<&Moment>) -> Self {
        let copied_at = summary
            .copied_at
            .duration_since(UNIX_EPOCH)
            .map(|since| since.as_millis() as i64)
            .unwrap_or(0);
        let copied_at_text = match (now, local_moment(copied_at.div_euclid(1000))) {
            (Some(now), Some(then)) => copied_at_text(&then, now),
            _ => String::new(),
        };
        let (thumbnail_width, thumbnail_height) = summary
            .image
            .as_ref()
            .map(|image| image.thumbnail_size())
            .map_or((0, 0), |(width, height)| (width as i32, height as i32));
        Self {
            id: summary.id,
            kind: summary.kind,
            kind_name: kind_name(summary.kind, &summary.preview),
            preview: summary.preview.clone(),
            pinned: summary.pinned,
            copied_at,
            copied_at_text,
            thumbnail: summary
                .thumbnail
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default(),
            thumbnail_width,
            thumbnail_height,
        }
    }
}

/// One step that turns the rows shown into the rows wanted. Each is announced to the view on
/// its own, so a `ListView` keeps its delegates and its place instead of starting over.
#[derive(Debug, PartialEq, Eq)]
pub enum Edit {
    Remove {
        at: usize,
        count: usize,
    },
    /// Rows `at..at + count` of the new list, landing at the same position.
    Insert {
        at: usize,
        count: usize,
    },
    Change {
        at: usize,
    },
}

/// Rows are matched by id. A row that moved, which pinning and putting back both do, goes as a
/// removal and an insertion; a row whose id stayed but whose content did not is a change.
pub fn edits(old: &[Row], new: &[Row]) -> Vec<Edit> {
    let wanted: HashSet<i64> = new.iter().map(|row| row.id).collect();
    let mut steps = Vec::new();
    let mut working: Vec<&Row> = old.iter().collect();

    // From the end, so a removal never shifts a position still to be looked at.
    let mut at = working.len();
    while at > 0 {
        if wanted.contains(&working[at - 1].id) {
            at -= 1;
            continue;
        }
        let end = at;
        while at > 0 && !wanted.contains(&working[at - 1].id) {
            at -= 1;
        }
        steps.push(Edit::Remove { at, count: end - at });
        working.drain(at..end);
    }

    let mut present: HashSet<i64> = working.iter().map(|row| row.id).collect();
    let mut at = 0;
    while at < new.len() {
        if working.get(at).is_some_and(|row| row.id == new[at].id) {
            if *working[at] != new[at] {
                steps.push(Edit::Change { at });
                working[at] = &new[at];
            }
            at += 1;
            continue;
        }
        if present.contains(&new[at].id)
            && let Some(from) = working.iter().skip(at).position(|row| row.id == new[at].id)
        {
            steps.push(Edit::Remove { at: at + from, count: 1 });
            working.remove(at + from);
            steps.push(Edit::Insert { at, count: 1 });
            working.insert(at, &new[at]);
            at += 1;
            continue;
        }
        let count = new[at..].iter().take_while(|row| !present.contains(&row.id)).count();
        steps.push(Edit::Insert { at, count });
        working.splice(at..at, new[at..at + count].iter());
        present.extend(new[at..at + count].iter().map(|row| row.id));
        at += count;
    }

    if working.len() > new.len() {
        steps.push(Edit::Remove { at: new.len(), count: working.len() - new.len() });
    }
    steps
}

pub fn replay(rows: &mut Vec<Row>, new: &[Row], edit: &Edit) {
    match *edit {
        Edit::Remove { at, count } => {
            rows.drain(at..at + count);
        }
        Edit::Insert { at, count } => {
            rows.splice(at..at, new[at..at + count].iter().cloned());
        }
        Edit::Change { at } => rows[at] = new[at].clone(),
    }
}

/// How many rows a scroll to the end asks for at a time.
const PAGE_STEP: usize = 100;

/// The window that shows more below. It grows until a snapshot would carry as many rows as the
/// history thread allows in one read, and then slides down instead.
pub fn further(window: Window, total: usize) -> Option<Window> {
    if window.offset + window.limit >= total {
        return None;
    }
    let grown = (window.limit + PAGE_STEP).min(Window::MAX_LIMIT);
    if grown > window.limit {
        return Some(Window { offset: window.offset, limit: grown });
    }
    let offset = (window.offset + PAGE_STEP).min(total - window.limit);
    Some(Window { offset, limit: window.limit })
}

/// The window that shows more above, after a slide down left the top behind.
pub fn earlier(window: Window) -> Option<Window> {
    (window.offset > 0)
        .then(|| Window { offset: window.offset.saturating_sub(PAGE_STEP), limit: window.limit })
}

/// After deletions a window can start past the end, showing nothing of a history that still
/// has rows. It steps back so its last row is the last entry.
pub fn step_back(window: Window, shown: usize, total: usize) -> Option<Window> {
    (shown == 0 && total > 0 && window.offset > 0)
        .then(|| Window { offset: total.saturating_sub(window.limit), limit: window.limit })
}

/// Why an edit cannot be made, in a sentence for the editor; `None` when it can.
pub fn rewrite_refusal(kind: Option<Kind>, text: &str) -> Option<&'static str> {
    match kind {
        None => Some("That entry is no longer in the history."),
        Some(Kind::Image | Kind::Files) => Some("Only text can be edited."),
        Some(Kind::Text) if text.trim().is_empty() => Some("An entry cannot be empty."),
        Some(Kind::Text) if text.trim().chars().count() > MAX_CHARACTERS => {
            Some("That is longer than an entry can hold.")
        }
        Some(Kind::Text) => None,
    }
}

/// The text entries of a selection in the order picked, and the sentence that says what
/// happened to them. Pictures and files have nothing to join.
pub fn joined(selection: &[(i64, Kind)]) -> (Vec<i64>, String) {
    let ids: Vec<i64> =
        selection.iter().filter(|(_, kind)| *kind == Kind::Text).map(|(id, _)| *id).collect();
    let left_out = selection.len() - ids.len();
    let sentence = match (ids.len(), left_out) {
        (0, _) => "Nothing selected is text to join.".to_owned(),
        (1, 0) => "Pasted 1 entry".to_owned(),
        (count, 0) => format!("Pasted {count} entries"),
        (1, _) => "Pasted 1 entry, without the pictures and files".to_owned(),
        (count, _) => format!("Pasted {count} entries, without the pictures and files"),
    };
    (ids, sentence)
}

/// A wall clock reading in the local time zone, as much of it as a row shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

fn local_moment(seconds: i64) -> Option<Moment> {
    let time = seconds as libc::time_t;
    // SAFETY: an all zero `tm` is a valid value of a plain C struct, and `localtime_r` writes
    // only into the one it is given, which lives for the whole call.
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    let filled = unsafe { libc::localtime_r(&time, &mut parts) };
    if filled.is_null() {
        return None;
    }
    Some(Moment {
        year: i64::from(parts.tm_year) + 1900,
        month: u32::try_from(parts.tm_mon + 1).ok()?,
        day: u32::try_from(parts.tm_mday).ok()?,
        hour: u32::try_from(parts.tm_hour).ok()?,
        minute: u32::try_from(parts.tm_min).ok()?,
    })
}

/// Days since 1970-01-01 for a proleptic Gregorian date, after Howard Hinnant's algorithm.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = i64::from(if month > 2 { month - 3 } else { month + 9 });
    let of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + of_year;
    era * 146_097 + of_era - 719_468
}

const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// The time alone today, the day before as yesterday, and a date further back, with the year
/// once it is not this one.
fn copied_at_text(then: &Moment, now: &Moment) -> String {
    let clock = format!("{:02}:{:02}", then.hour, then.minute);
    let days = days_from_civil(now.year, now.month, now.day)
        - days_from_civil(then.year, then.month, then.day);
    let month = MONTHS[(then.month as usize).clamp(1, 12) - 1];
    match days {
        ..=0 => clock,
        1 => format!("Yesterday {clock}"),
        _ if then.year == now.year => format!("{} {month}", then.day),
        _ => format!("{} {month} {}", then.day, then.year),
    }
}

pub fn now_moment() -> Option<Moment> {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    local_moment(i64::try_from(seconds).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: i64, preview: &str) -> Row {
        Row {
            id,
            kind: Kind::Text,
            kind_name: "text",
            preview: preview.into(),
            pinned: false,
            copied_at: 0,
            copied_at_text: String::new(),
            thumbnail: String::new(),
            thumbnail_width: 0,
            thumbnail_height: 0,
        }
    }

    fn rows(ids: &[i64]) -> Vec<Row> {
        ids.iter().map(|id| row(*id, &format!("entry {id}"))).collect()
    }

    /// Replays the steps the way the view does and checks they land on the new list.
    fn replayed(old: &[Row], new: &[Row]) -> Vec<Edit> {
        let steps = edits(old, new);
        let mut shown = old.to_vec();
        for step in &steps {
            replay(&mut shown, new, step);
        }
        assert_eq!(shown, new, "the steps {steps:?} did not arrive at the new list");
        steps
    }

    #[test]
    fn a_new_copy_is_one_insert_at_the_top() {
        let steps = replayed(&rows(&[3, 2, 1]), &rows(&[4, 3, 2, 1]));
        assert_eq!(steps, vec![Edit::Insert { at: 0, count: 1 }]);
    }

    #[test]
    fn a_forgotten_entry_is_one_removal() {
        let steps = replayed(&rows(&[5, 4, 3, 2, 1]), &rows(&[5, 4, 2, 1]));
        assert_eq!(steps, vec![Edit::Remove { at: 2, count: 1 }]);
    }

    #[test]
    fn clearing_runs_together_into_few_removals() {
        let steps = replayed(&rows(&[6, 5, 4, 3, 2, 1]), &rows(&[6, 3]));
        assert_eq!(steps, vec![Edit::Remove { at: 4, count: 2 }, Edit::Remove { at: 1, count: 2 }]);
    }

    #[test]
    fn an_edited_or_pinned_row_in_place_is_a_change() {
        let mut new = rows(&[3, 2, 1]);
        new[1].preview = "fixed".into();
        new[2].pinned = true;
        let steps = replayed(&rows(&[3, 2, 1]), &new);
        assert_eq!(steps, vec![Edit::Change { at: 1 }, Edit::Change { at: 2 }]);
    }

    #[test]
    fn a_row_put_back_moves_to_the_top_without_a_reset() {
        let steps = replayed(&rows(&[4, 3, 2, 1]), &rows(&[2, 4, 3, 1]));
        assert_eq!(steps, vec![Edit::Remove { at: 2, count: 1 }, Edit::Insert { at: 0, count: 1 }]);
    }

    #[test]
    fn nothing_moved_is_nothing_to_say() {
        assert!(replayed(&rows(&[3, 2, 1]), &rows(&[3, 2, 1])).is_empty());
    }

    #[test]
    fn a_window_sliding_down_drops_the_top_and_adds_the_bottom() {
        let old: Vec<i64> = (0..10).collect();
        let new: Vec<i64> = (3..13).collect();
        let steps = replayed(&rows(&old), &rows(&new));
        assert_eq!(steps, vec![Edit::Remove { at: 0, count: 3 }, Edit::Insert { at: 7, count: 3 }]);
    }

    #[test]
    fn any_shuffle_still_arrives() {
        let old = rows(&[1, 2, 3, 4, 5, 6, 7, 8]);
        for new in [
            vec![8, 7, 6, 5, 4, 3, 2, 1],
            vec![9, 1, 10, 3, 11, 5],
            vec![2, 1],
            vec![],
            vec![12, 13],
            vec![5, 6, 7, 8, 1, 2, 3, 4],
        ] {
            replayed(&old, &rows(&new));
        }
        replayed(&[], &rows(&[1, 2, 3]));
    }

    #[test]
    fn scrolling_grows_the_window_and_then_slides_it() {
        let first = Window::default();
        assert_eq!(further(first, 80), None, "everything is already shown");
        assert_eq!(further(first, 3000), Some(Window { offset: 0, limit: 200 }));

        let full = Window { offset: 0, limit: Window::MAX_LIMIT };
        assert_eq!(further(full, 3000), Some(Window { offset: 100, limit: Window::MAX_LIMIT }));
        assert_eq!(
            further(Window { offset: 2450, limit: Window::MAX_LIMIT }, 3000),
            Some(Window { offset: 2500, limit: Window::MAX_LIMIT }),
            "the last slide stops at the end"
        );
        assert_eq!(further(Window { offset: 2500, limit: Window::MAX_LIMIT }, 3000), None);

        assert_eq!(earlier(first), None);
        assert_eq!(
            earlier(Window { offset: 50, limit: 500 }),
            Some(Window { offset: 0, limit: 500 })
        );
    }

    #[test]
    fn a_window_left_past_the_end_steps_back() {
        let past = Window { offset: 300, limit: 100 };
        assert_eq!(step_back(past, 0, 250), Some(Window { offset: 150, limit: 100 }));
        assert_eq!(step_back(past, 0, 40), Some(Window { offset: 0, limit: 100 }));
        assert_eq!(step_back(past, 0, 0), None, "an empty history has nowhere to go back to");
        assert_eq!(step_back(past, 5, 305), None, "rows are showing");
        assert_eq!(step_back(Window::default(), 0, 10), None, "already at the top");
    }

    #[test]
    fn an_edit_is_refused_in_a_sentence() {
        assert_eq!(rewrite_refusal(Some(Kind::Text), "fixed"), None);
        assert!(rewrite_refusal(Some(Kind::Text), "  \n ").is_some());
        assert!(rewrite_refusal(Some(Kind::Text), &"x".repeat(MAX_CHARACTERS + 1)).is_some());
        assert!(rewrite_refusal(Some(Kind::Image), "words").is_some());
        assert!(rewrite_refusal(Some(Kind::Files), "words").is_some());
        assert!(rewrite_refusal(None, "words").is_some());
    }

    #[test]
    fn a_selection_joins_its_text_in_the_order_picked() {
        let picked = [(5, Kind::Text), (2, Kind::Image), (9, Kind::Text)];
        assert_eq!(
            joined(&picked),
            (vec![5, 9], "Pasted 2 entries, without the pictures and files".into())
        );
        assert_eq!(joined(&[(1, Kind::Text)]), (vec![1], "Pasted 1 entry".into()));
        assert_eq!(joined(&[(1, Kind::Files)]).0, Vec::<i64>::new());
        assert_eq!(joined(&[]).1, "Nothing selected is text to join.");
    }

    #[test]
    fn a_row_says_when_in_the_fewest_words() {
        let now = Moment { year: 2026, month: 3, day: 1, hour: 9, minute: 5 };
        let at = |year, month, day| Moment { year, month, day, hour: 14, minute: 7 };
        assert_eq!(copied_at_text(&at(2026, 3, 1), &now), "14:07");
        assert_eq!(copied_at_text(&at(2026, 2, 28), &now), "Yesterday 14:07");
        assert_eq!(copied_at_text(&at(2026, 2, 27), &now), "27 Feb");
        assert_eq!(copied_at_text(&at(2025, 12, 31), &now), "31 Dec 2025");
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2024, 2, 29), 19_782);
    }

    #[test]
    fn a_link_is_one_address_and_nothing_else() {
        assert_eq!(kind_name(Kind::Text, "https://example.org/a?b=c"), "link");
        assert_eq!(kind_name(Kind::Text, "  http://example.org "), "link");
        let long = format!("https://example.org/{}\u{2026}", "x".repeat(200));
        assert_eq!(kind_name(Kind::Text, &long), "link");
        assert_eq!(kind_name(Kind::Text, "see https://example.org"), "text");
        assert_eq!(kind_name(Kind::Text, "https://example.org and more"), "text");
        assert_eq!(kind_name(Kind::Files, "https://example.org"), "files");
        assert_eq!(kind_name(Kind::Image, "1920\u{d7}1080"), "image");
    }
}
