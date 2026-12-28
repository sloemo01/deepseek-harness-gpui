//! Where a page shown over the window leaves room for what the window draws.

use dsh_ui_prelude::gpui::{Bounds, Pixels};

/// The holes `covers`, each with a corner radius, make in what is shown at
/// `area`. A cover inside another adds nothing; others that overlap there
/// merge into one square hole, since an even-odd outline would show the
/// content again where two holes meet. A hole keeps the part of its cover
/// outside `area`, so its corners stay where the cover has them.
pub fn holes(area: &Bounds<Pixels>, covers: &[(Bounds<Pixels>, f32)]) -> Vec<(Bounds<Pixels>, f32)> {
    let inside = |cover: &Bounds<Pixels>| cover.intersect(area);
    let mut holes: Vec<_> = covers.iter().copied().filter(|(cover, _)| !inside(cover).is_empty()).collect();
    let mut ix = 0;
    while ix < holes.len() {
        match (ix + 1..holes.len()).find(|other| inside(&holes[ix].0).intersects(&inside(&holes[*other].0))) {
            Some(other) => {
                let (one, two) = (holes[ix], holes.swap_remove(other));
                let both = inside(&one.0).union(&inside(&two.0));
                holes[ix] = [one, two].into_iter().find(|hole| inside(&hole.0) == both).unwrap_or((both, 0.0));
                ix = 0;
            }
            None => ix += 1,
        }
    }
    holes
}
