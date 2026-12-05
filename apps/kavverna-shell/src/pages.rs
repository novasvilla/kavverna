//! The panel's pages, in tab order: a page's number is its place here.

pub struct Page {
    pub name: &'static str,
}

pub const PAGES: [Page; 5] = [
    Page { name: "energy" },
    Page { name: "sound" },
    Page { name: "monitoring" },
    Page { name: "clipboard" },
    Page { name: "tools" },
];

/// An unknown name opens the first page rather than nothing.
pub fn number(name: &str) -> i32 {
    PAGES.iter().position(|page| page.name == name).unwrap_or(0) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_are_todays_tabs_in_order() {
        let names: Vec<_> = PAGES.iter().map(|page| page.name).collect();
        assert_eq!(names, ["energy", "sound", "monitoring", "clipboard", "tools"]);
    }

    #[test]
    fn every_page_name_opens_its_tab() {
        for (at, page) in PAGES.iter().enumerate() {
            assert_eq!(number(page.name), at as i32);
        }
    }

    #[test]
    fn an_unknown_page_opens_energy() {
        assert_eq!(number("banana"), 0);
        assert_eq!(number(""), 0);
    }
}
