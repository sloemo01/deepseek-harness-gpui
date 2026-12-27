//! The address a page could not be loaded from. The original's browser shows it
//! as a page of its own, with the page before it a step back. WebKit stays on
//! the page before.

#[derive(Default)]
pub(super) struct Missed {
    /// What a load begun by an address or a link asks for.
    asked: Option<String>,
    failed: Option<String>,
    /// The person went back from the failed address.
    left: bool,
}

impl Missed {
    /// A load is allowed. It has no `address` if it goes back or forward,
    /// repeats the page, or sends something.
    pub(super) fn ask(&mut self, address: Option<String>) {
        self.asked = address;
    }

    pub(super) fn start(&mut self) {
        self.failed = None;
        self.left = false;
    }

    pub(super) fn arrive(&mut self) {
        self.asked = None;
    }

    pub(super) fn fail(&mut self) {
        self.failed = self.asked.take();
        self.left = false;
    }

    pub(super) fn leave(&mut self) {
        self.left = true;
    }

    /// The failed address, while it is what the person sees.
    pub(super) fn shown(&self) -> Option<&str> {
        self.failed.as_deref().filter(|_| !self.left)
    }

    /// The failed address, once it is a step ahead.
    pub(super) fn ahead(&self) -> Option<&str> {
        self.failed.as_deref().filter(|_| self.left)
    }
}

/// How the original names a page without a title.
pub(super) fn untitled(address: &str) -> String {
    let name = address.strip_prefix("http://").unwrap_or(address);
    let host = name.strip_prefix("https://").unwrap_or(name);
    match name.strip_suffix('/') {
        Some(bare) if host.find('/') == Some(host.len() - 1) => bare.to_owned(),
        _ => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_address_is_a_step_of_its_own() {
        let mut missed = Missed::default();
        let begin = |missed: &mut Missed, address: Option<&str>| {
            missed.ask(address.map(str::to_owned));
            missed.start();
        };
        begin(&mut missed, Some("https://a.test/"));
        missed.arrive();
        assert_eq!((missed.shown(), missed.ahead()), (None, None));

        begin(&mut missed, Some("https://b.test/"));
        missed.fail();
        assert_eq!((missed.shown(), missed.ahead()), (Some("https://b.test/"), None));
        missed.leave();
        assert_eq!((missed.shown(), missed.ahead()), (None, Some("https://b.test/")));

        // Trying again fails again, and then arrives.
        begin(&mut missed, Some("https://b.test/"));
        assert_eq!((missed.shown(), missed.ahead()), (None, None));
        missed.fail();
        assert_eq!(missed.shown(), Some("https://b.test/"));
        begin(&mut missed, Some("https://b.test/"));
        missed.arrive();
        assert_eq!((missed.shown(), missed.ahead()), (None, None));

        // Going back to a page that fails leaves the page before it.
        begin(&mut missed, None);
        missed.fail();
        assert_eq!((missed.shown(), missed.ahead()), (None, None));
    }

    #[test]
    fn a_page_without_a_title_is_named_by_its_address() {
        assert_eq!(untitled("http://127.0.0.1:1/"), "127.0.0.1:1");
        assert_eq!(untitled("http://a.test/one/"), "a.test/one/");
        assert_eq!(untitled("http://a.test/one?two"), "a.test/one?two");
        assert_eq!(untitled("https://a.test/"), "https://a.test");
        assert_eq!(untitled("https://a.test/one"), "https://a.test/one");
    }
}
