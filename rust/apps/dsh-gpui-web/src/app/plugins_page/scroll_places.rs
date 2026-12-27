//! Where each page of the Plugins page is scrolled to. All of them share one
//! scroller, so without this a plugin opens as far down as the list was.

use std::collections::HashMap;

use dsh_client_ui_plugin_manager::units::u153b::navigation::{Navigation, View};
use gpui::{Pixels, Point, ScrollHandle};

/// A page opens at its top. Going back finds the page as it was left. The tabs
/// keep one place between them, so their shared header stays where it is.
#[derive(Default)]
pub(super) struct ScrollPlaces {
    shown: Navigation,
    left: Vec<(Navigation, Point<Pixels>)>,
}

impl ScrollPlaces {
    /// Move `scroll` when `page` is not the page shown before.
    pub(super) fn follow(&mut self, page: &Navigation, scroll: &ScrollHandle) {
        if self.shown == *page {
            return;
        }
        let left = std::mem::replace(&mut self.shown, page.clone());
        if left.view == View::List && page.view == View::List {
            return;
        }
        let back = self.left.iter().position(|(earlier, _)| earlier == page);
        let place = match back {
            // The pages opened from this one are done with.
            Some(index) => self.left.drain(index..).next().map(|(_, place)| place),
            None => {
                self.left.push((left, scroll.offset()));
                None
            }
        };
        // A plugin opened from a list later on is a new visit.
        if matches!(page.view, View::List | View::More) {
            self.left
                .retain(|(earlier, _)| matches!(earlier.view, View::List | View::More));
        }
        scroll.set_offset(place.unwrap_or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px};

    fn at(view: View) -> Navigation {
        Navigation {
            view,
            ..Navigation::default()
        }
    }

    fn package(name: &str) -> Navigation {
        at(View::Package {
            name: name.into(),
            origin: Default::default(),
        })
    }

    #[test]
    fn a_plugin_opens_at_its_top_and_the_list_is_found_as_it_was_left() {
        let (mut places, scroll) = (ScrollPlaces::default(), ScrollHandle::new());
        let to = |y: f32| scroll.set_offset(point(px(0.0), px(y)));
        let y = || f32::from(scroll.offset().y);
        let list = Navigation::default();
        let row = at(View::Row {
            name: "a".into(),
            row_id: "r".into(),
            origin: Default::default(),
        });

        places.follow(&list, &scroll);
        to(-170.0);
        places.follow(&package("a"), &scroll);
        assert_eq!(y(), 0.0);
        to(-40.0);
        places.follow(&package("a"), &scroll);
        assert_eq!(y(), -40.0, "drawing the same page again leaves it alone");
        places.follow(&row, &scroll);
        assert_eq!(y(), 0.0);
        to(-9.0);
        places.follow(&package("a"), &scroll);
        assert_eq!(y(), -40.0);
        places.follow(&list, &scroll);
        assert_eq!(y(), -170.0);
        places.follow(&package("a"), &scroll);
        assert_eq!(y(), 0.0, "opened anew");
        places.follow(&package("b"), &scroll);
        assert_eq!(y(), 0.0);
        places.follow(&list, &scroll);
        assert_eq!(y(), -170.0);
        assert!(places.left.is_empty());
    }

    #[test]
    fn another_tab_leaves_the_header_where_it_is() {
        let (mut places, scroll) = (ScrollPlaces::default(), ScrollHandle::new());
        let list = Navigation::default();
        let discover = Navigation {
            tab: "discover".into(),
            ..Navigation::default()
        };
        scroll.set_offset(point(px(0.0), px(-50.0)));
        places.follow(&discover, &scroll);
        assert_eq!(scroll.offset().y, px(-50.0));
        places.follow(&list, &scroll);
        assert_eq!(scroll.offset().y, px(-50.0));
    }
}
