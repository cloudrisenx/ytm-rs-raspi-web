//! Where the arrow keys, or those of a remote, go next among all that can be pressed.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spot {
    /// What it lies on, as in `Spot` of ui/theme.slint. -1: the frame of a list.
    pub layer: i32,
    pub list: i32,
    /// Where a slider stands, or -1.
    pub value: f32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Spot {
    fn middle(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The place of `value` on a slider.
    pub fn at(&self, value: f32) -> (f32, f32) {
        let (x, y) = self.middle();
        if self.h > self.w { (x, self.y + self.h - 10.0 - value * (self.h - 20.0)) } else { (self.x + (value * self.w).clamp(1.0, self.w - 1.0), y) }
    }
}

/// How far `spot` lies outside its list's `frame`, up (less than 0) or down.
pub fn beyond(spot: &Spot, frame: &Spot, room: f32) -> f32 {
    let (above, below) = (spot.y - room - frame.y, spot.y + spot.h + room - frame.y - frame.h);
    if above < 0.0 { above } else { below.max(0.0) }
}

/// Those that can be reached in `layer`: the player bar is there with the pages and Now playing,
/// the keyboard with whatever is typed into.
fn reachable(spots: &[Spot], layer: i32) -> impl Iterator<Item = &Spot> {
    spots.iter().filter(move |s| s.w > 0.0 && s.h > 0.0 && (s.layer == layer || s.layer == 9 && [0, 1].contains(&layer) || s.layer == 6))
}

fn in_view(spots: &[Spot], s: &Spot) -> bool {
    let (x, y) = s.middle();
    s.list < 0 || spots.iter().find(|f| f.layer == -1 && f.list == s.list).is_none_or(|f| x >= f.x && x <= f.x + f.w && y >= f.y && y <= f.y + f.h)
}

/// Where the keys start: the first thing in the page, else the first there is.
pub fn first(spots: &[Spot], layer: i32) -> Option<Spot> {
    let main = |s: &&Spot| [0, 1, 3, 4].contains(&s.list);
    let all: Vec<&Spot> = reachable(spots, layer).filter(|s| in_view(spots, s)).collect();
    let top = |a: &&&Spot, b: &&&Spot| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap_or(std::cmp::Ordering::Equal);
    all.iter().filter(|s| main(s) && s.layer == layer).min_by(top).or_else(|| all.iter().min_by(top)).map(|s| (**s).clone())
}

/// The nearest `way` of `from`; "stay" is what lies where `from` was.
pub fn next(spots: &[Spot], from: &Spot, way: &str, layer: i32) -> Option<Spot> {
    let (fx, fy) = from.middle();
    if way == "stay" {
        let off = |s: &Spot| (s.middle().0 - fx).abs() + (s.middle().1 - fy).abs() + (s.w - from.w).abs() + (s.h - from.h).abs();
        return reachable(spots, layer).filter(|s| in_view(spots, s)).min_by(|a, b| off(a).total_cmp(&off(b))).cloned();
    }
    let along = ["left", "right"].contains(&way);
    let sign = if ["right", "down"].contains(&way) { 1.0 } else { -1.0 };
    // How far it is that way, plus three times how far beside it.
    let far = |s: &Spot| {
        let (x, y) = s.middle();
        let gap = |a: f32, al: f32, b: f32, bl: f32| (b - a - al).max(a - b - bl).max(0.0);
        let (ahead, beside, skew) = if along { (sign * (x - fx), gap(from.y, from.h, s.y, s.h), (y - fy).abs()) } else { (sign * (y - fy), gap(from.x, from.w, s.x, s.w), (x - fx).abs()) };
        // It has to begin further on too: a wide field above a row does not lie left of it.
        let begins = sign * if along { s.x - from.x } else { s.y - from.y };
        (ahead > 1.0 && begins > 0.0).then_some((beside, ahead + 3.0 * beside + 0.2 * skew))
    };
    let nearest = |keep: &dyn Fn(&Spot, f32) -> bool| {
        let all = reachable(spots, layer).filter_map(|s| far(s).filter(|(beside, _)| keep(s, *beside)).map(|(_, d)| (s, d)));
        all.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(s, _)| s.clone())
    };
    // Up and down go through a list to its end, also past what is in view; only then out of it.
    let same = |s: &Spot, beside: f32| from.list >= 0 && s.list == from.list && beside == 0.0;
    let within = if along { None } else { nearest(&same) };
    // Settings' parts lie beside its rows, not under them.
    if within.is_none() && way == "down" && from.list == 4 {
        return None;
    }
    within.or_else(|| nearest(&|s, _| in_view(spots, s))).or_else(|| {
        // From the top to the player bar, which a long list keeps far below.
        reachable(spots, layer).filter(|s| way == "up" && s.layer == 9 && from.layer != 9 && s.value < 0.0).min_by(|a, b| (a.middle().0 - fx).abs().total_cmp(&(b.middle().0 - fx).abs())).cloned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(layer: i32, list: i32, x: f32, y: f32, w: f32, h: f32) -> Spot {
        Spot { layer, list, value: -1.0, x, y, w, h }
    }

    /// A side menu, a list of rows with a heart each, taller than its frame, and the bar.
    fn screen() -> Vec<Spot> {
        let mut all = vec![spot(-1, 0, 264.0, 58.0, 980.0, 578.0), spot(0, -1, 14.0, 69.0, 208.0, 48.0), spot(0, -1, 14.0, 117.0, 208.0, 48.0), spot(0, -1, 396.0, 7.0, 560.0, 42.0)];
        for i in 0..14 {
            all.push(spot(0, 0, 264.0, 60.0 + i as f32 * 62.0, 980.0, 56.0));
            all.push(spot(0, 0, 1100.0, 66.0 + i as f32 * 62.0, 32.0, 44.0));
        }
        all.push(spot(9, -1, 617.0, 659.0, 46.0, 46.0));
        all.push(spot(2, 5, 500.0, 300.0, 200.0, 36.0));
        all
    }

    #[test]
    fn arrows_reach_what_lies_that_way() {
        let all = screen();
        let go = |from: &Spot, way| next(&all, from, way, 0).unwrap();
        let first = first(&all, 0).unwrap();
        assert_eq!((first.x, first.y), (264.0, 60.0));
        assert_eq!(go(&first, "down").y, 122.0);
        assert_eq!(go(&first, "down").x, 264.0);
        let heart = go(&first, "right");
        assert_eq!(heart.x, 1100.0);
        // A button that isn't shown on this row tells no height, and is passed by.
        let hidden = [all.clone(), vec![spot(0, 0, 700.0, 82.0, 32.0, 0.0)]].concat();
        assert_eq!(next(&hidden, &first, "right", 0).unwrap().x, 1100.0);
        assert_eq!((go(&heart, "down").x, go(&heart, "left").x), (1100.0, 264.0));
        assert_eq!(go(&first, "left").x, 14.0);
        assert_eq!(go(&first, "up").y, 7.0);
        // Up from the top: the bar.
        assert_eq!(go(&go(&first, "up"), "up").layer, 9);
        // Through the whole list before the bar, which lies nearer.
        let ninth = spot(0, 0, 264.0, 60.0 + 9.0 * 62.0, 980.0, 56.0);
        assert_eq!(go(&ninth, "down").y, 60.0 + 10.0 * 62.0);
    }

    #[test]
    fn a_menu_keeps_the_keys_and_a_list_follows_them() {
        let all = screen();
        assert_eq!(first(&all, 2).unwrap().list, 5);
        assert!(next(&all, &first(&all, 2).unwrap(), "down", 2).is_none());
        let frame = &all[0];
        // The end of a card of Settings, with a part of it lower down at the side.
        let sheet = [spot(5, 4, 900.0, 130.0, 52.0, 26.0), spot(5, -1, 60.0, 190.0, 212.0, 32.0)];
        assert!(next(&sheet, &sheet[0], "down", 5).is_none());
        assert_eq!(next(&sheet, &sheet[0], "left", 5), Some(sheet[1].clone()));
        assert_eq!(beyond(&spot(0, 0, 264.0, 100.0, 10.0, 56.0), frame, 12.0), 0.0);
        assert_eq!(beyond(&spot(0, 0, 264.0, 40.0, 10.0, 56.0), frame, 12.0), -30.0);
        assert_eq!(beyond(&spot(0, 0, 264.0, 620.0, 10.0, 56.0), frame, 12.0), 52.0);
    }

    #[test]
    fn a_slider_is_pressed_where_its_value_is() {
        let bar = spot(9, -1, 100.0, 0.0, 90.0, 44.0);
        assert_eq!((bar.at(0.5), bar.at(0.0), bar.at(1.0)), ((145.0, 22.0), (101.0, 22.0), (189.0, 22.0)));
        assert_eq!(spot(5, 4, 0.0, 0.0, 40.0, 120.0).at(1.0), (20.0, 10.0));
    }
}
