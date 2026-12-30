//! Going between the tabs of the Plugins page, as between Chat and Trajectory:
//! the line under the names glides, the page being left fades out and the next
//! one comes in from the side of its tab.

use dsh_client_ui_plugin_manager::units::{
    u151a::page_view::{BarMotion, Moves},
    u153b::navigation::Navigation,
};
use dsh_ui_prelude::ActiveTheme as _;
use gpui::{App, Instant, IntoElement as _};

use crate::app::tab_change::{AWAY, FROM, IN, Line, Moved, OUT, curve, fall, since};

/// What a picture shows below the tabs.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shown {
    /// The page being left, while it is still in the picture.
    pub(super) leaving: Option<Navigation>,
    pub(super) opacity: f32,
    pub(super) shift: f32,
    /// Another picture has to follow.
    pub(super) moving: bool,
}

const REST: Shown = Shown {
    leaving: None,
    opacity: 1.0,
    shift: 0.0,
    moving: false,
};

#[derive(Default)]
pub(super) struct TabMove {
    pub(super) line: Line,
    /// The page of the last picture, with its opacity and offset.
    drawn: Option<(Navigation, f32, f32)>,
    leave: Option<Instant>,
    came: Option<Instant>,
    /// To the right is 1, to the left is -1.
    way: f32,
    /// Opacity and offset that the page being left started with.
    from: (f32, f32),
}

impl TabMove {
    /// The picture at `now` for the page that is chosen. `place` tells where a
    /// tab stands in the row.
    pub(super) fn at(
        &mut self,
        chosen: &Navigation,
        place: impl Fn(&str) -> usize,
        now: Instant,
        reduced: bool,
    ) -> Shown {
        let Some((drawn, opacity, shift)) = self.drawn.clone().filter(|_| !reduced) else {
            return self.rest(chosen);
        };
        if drawn.tab == chosen.tab {
            // Chosen again while it was on its way out.
            if self.leave.take().is_some() {
                return self.rest(chosen);
            }
        } else {
            if self.leave.is_none() {
                self.leave = Some(now);
                self.came = None;
                self.from = (opacity, shift);
                self.way = if place(&chosen.tab) > place(&drawn.tab) {
                    1.0
                } else {
                    -1.0
                };
            }
            let passed = self.leave.map_or(OUT, |left| since(left, now));
            if passed < OUT {
                let t = fall(passed / OUT);
                let opacity = self.from.0 * (1.0 - t);
                let shift = self.from.1 + (-AWAY * self.way - self.from.1) * t;
                self.drawn = Some((drawn.clone(), opacity, shift));
                return Shown {
                    leaving: Some(drawn),
                    opacity,
                    shift,
                    moving: true,
                };
            }
            self.leave = None;
            self.came = Some(now);
        }
        let Some(came) = self.came else {
            return self.rest(chosen);
        };
        let passed = since(came, now);
        if passed >= IN {
            return self.rest(chosen);
        }
        let t = curve(passed / IN);
        let shown = Shown {
            leaving: None,
            opacity: t,
            shift: FROM * self.way * (1.0 - t),
            moving: true,
        };
        self.drawn = Some((chosen.clone(), shown.opacity, shown.shift));
        shown
    }

    /// How the bar and the page below it show `shown`.
    pub(super) fn motion(
        &self,
        chosen: String,
        shown: &Shown,
        cx: &App,
    ) -> (Option<BarMotion>, Option<Moves>) {
        let p = cx.theme().palette;
        let (lit, unlit) = (p.alias_state_business_primary, p.alias_label_tertiary);
        self.line.select(&chosen);
        let line = self.line.clone();
        let (opacity, shift, leaving) = (shown.opacity, shown.shift, shown.leaving.is_some());
        let bar = BarMotion {
            chosen,
            line: self.line.under(lit).into_any_element(),
            color: Box::new(move |tab, chosen| line.color(tab, chosen, lit, unlit)),
            actions: Box::new(move |actions| {
                Moved::new(actions, opacity, 0.0, false).into_any_element()
            }),
        };
        let page: Moves =
            Box::new(move |page| Moved::new(page, opacity, shift, leaving).into_any_element());
        (Some(bar), Some(page))
    }

    /// The page that is on its way out.
    #[cfg(test)]
    pub(super) fn leaving(&self) -> Option<&Navigation> {
        self.leave.and(self.drawn.as_ref()).map(|(page, ..)| page)
    }

    fn rest(&mut self, chosen: &Navigation) -> Shown {
        self.leave = None;
        self.came = None;
        self.drawn = Some((chosen.clone(), 1.0, 0.0));
        REST
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn on(tab: &str) -> Navigation {
        Navigation {
            tab: tab.into(),
            ..Navigation::default()
        }
    }

    fn place(tab: &str) -> usize {
        usize::from(tab == "discover")
    }

    #[test]
    fn one_page_goes_before_the_next_one_comes() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let (mine, discover) = (on("installed"), on("discover"));
        let mut tabs = TabMove::default();
        assert_eq!(tabs.at(&mine, place, at(0), false), REST);

        let first = tabs.at(&discover, place, at(10), false);
        assert_eq!((first.leaving, first.opacity), (Some(mine.clone()), 1.0));
        let going = tabs.at(&discover, place, at(60), false);
        assert_eq!(going.leaving, Some(mine.clone()));
        assert!(going.opacity < 1.0 && going.shift < 0.0, "{going:?}");

        let comes = tabs.at(&discover, place, at(110), false);
        assert_eq!(
            (comes.leaving, comes.opacity, comes.shift),
            (None, 0.0, FROM)
        );
        let near = tabs.at(&discover, place, at(200), false);
        assert!(
            near.opacity > 0.5 && near.shift < FROM / 2.0 && near.moving,
            "{near:?}"
        );
        assert_eq!(tabs.at(&discover, place, at(400), false), REST);

        tabs.at(&mine, place, at(500), false);
        let back = tabs.at(&mine, place, at(600), false);
        assert_eq!((back.leaving, back.shift), (None, -FROM));
    }

    #[test]
    fn a_page_inside_a_tab_and_reduced_motion_show_at_once() {
        let now = Instant::now();
        let mut tabs = TabMove::default();
        let mine = on("installed");
        tabs.at(&mine, place, now, false);
        let mut detail = mine.clone();
        detail.set_view(dsh_client_ui_plugin_manager::units::u153b::navigation::View::More);
        assert_eq!(tabs.at(&detail, place, now, false), REST);
        assert_eq!(tabs.at(&on("discover"), place, now, true), REST);
    }

    #[test]
    fn a_change_of_mind_keeps_the_page_that_was_there() {
        let start = Instant::now();
        let mut tabs = TabMove::default();
        let (mine, discover) = (on("installed"), on("discover"));
        tabs.at(&mine, place, start, false);
        tabs.at(&discover, place, start, false);
        tabs.at(&discover, place, start + Duration::from_millis(40), false);
        assert_eq!(
            tabs.at(&mine, place, start + Duration::from_millis(50), false),
            REST
        );
    }
}
