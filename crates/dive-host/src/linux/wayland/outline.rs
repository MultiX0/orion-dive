//! Finds a window in the picture of the screen by the line that the desktop draws around it.
//!
//! No protocol tells where a window stands. But its program knows how large its content is, and labwc draws a line of one colour around the content and
//! the title above it. So the content is where such a line runs around a place of exactly this width, and not much higher than the content. A second place
//! that fits as well means that nothing was found: nobody knows then which of them it is.

use crate::Frame;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline { pub x: i32, pub y: i32, colour: u32, thick: i32 }

/// The thickest line that is still taken for the edge of a window.
const THICKEST: i32 = 24;
const SAMPLES: i32 = 24;

struct Picture<'a> { points: &'a [[u8; 4]], w: i32, h: i32 }

impl<'a> Picture<'a> {
    fn new(f: &'a Frame) -> Self { Self { points: f.data.as_chunks().0, w: f.w as i32, h: f.h as i32 } }

    fn at(&self, x: i32, y: i32) -> Option<u32> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h { return None; }
        self.points.get((y * self.w + x) as usize).map(|p| u32::from_le_bytes(*p) & 0xff_ffff)
    }

    /// How far the colour goes on from here in one direction, at most a little more than a line can be thick.
    fn run(&self, (x, y): (i32, i32), (dx, dy): (i32, i32), colour: u32) -> i32 { (0..=THICKEST).take_while(|i| self.at(x + dx * i, y + dy * i) == Some(colour)).count() as i32 }

    /// The line on one side, looked at in several places: how thick it is, and whether it is a line at all and not part of a plain area.
    fn thickness(&self, start: (i32, i32), along: (i32, i32), long: i32, out: (i32, i32), colour: u32) -> Option<i32> {
        let runs: Vec<i32> = (0..SAMPLES).map(|i| { let d = (long - 1) * i / (SAMPLES - 1); self.run((start.0 + along.0 * d, start.1 + along.1 * d), out, colour) }).collect();
        let thick = *runs.iter().min()?;
        // Whatever lies behind the line can have its colour in places, but not everywhere.
        (thick >= 1 && thick <= THICKEST && runs.iter().filter(|r| **r == thick).count() as i32 >= SAMPLES / 3).then_some(thick)
    }

    /// Whether the line runs along the upper edge too, above a title of at most this height.
    fn closed(&self, x: i32, y: i32, w: i32, title: i32, colour: u32) -> bool {
        // The corners can be round, and buttons can stand in the title.
        (0..=title).any(|t| (0..SAMPLES).all(|i| self.at(x + w / 4 + w / 2 * i / (SAMPLES - 1), y - 1 - t) == Some(colour)))
    }

    /// Whether the content of a window of this size can begin here.
    fn check(&self, x: i32, y: i32, (w, h): (i32, i32), title: i32, colour: u32) -> Option<Outline> {
        let thick = self.thickness((x - 1, y), (0, 1), h, (-1, 0), colour)?;
        let same = |t: Option<i32>| t == Some(thick);
        let inside = (0..SAMPLES).filter(|i| {
            let (dx, dy) = ((w - 1) * i / (SAMPLES - 1), (h - 1) * i / (SAMPLES - 1));
            [(x, y + dy), (x + w - 1, y + dy), (x + dx, y + h - 1)].iter().filter(|p| self.at(p.0, p.1) != Some(colour)).count() >= 2
        }).count() as i32;
        (inside >= SAMPLES / 3 && self.closed(x, y, w, title, colour) && same(self.thickness((x + w, y), (0, 1), h, (1, 0), colour)) && same(self.thickness((x, y + h), (1, 0), w, (0, 1), colour)))
            .then_some(Outline { x, y, colour, thick })
    }
}

/// Every place where the line fits. `title` is the greatest height that a title can have.
pub fn find(f: &Frame, size: (i32, i32), title: i32) -> Vec<Outline> {
    let (p, (w, h)) = (Picture::new(f), size);
    let mut found = Vec::new();
    if w < 24 || h < 24 || w + 2 > p.w || h + 1 > p.h || p.points.len() < (p.w * p.h) as usize { return found; }
    let (wide, line) = (p.w as usize, w as usize + 2);
    // For every column the number of points of the same colour that end in this row, itself included.
    let mut down = vec![0i32; wide];
    let mut above: &[[u8; 4]] = &[];
    for (y, row) in p.points.chunks_exact(wide).enumerate() {
        for (x, d) in down.iter_mut().enumerate() { *d = if above.get(x).is_some_and(|a| a[..3] == row[x][..3]) { *d + 1 } else { 1 }; }
        above = row;
        if (y as i32) < h { continue; }
        let mut across = 0;
        for x in 0..wide {
            across = if x > 0 && row[x][..3] == row[x - 1][..3] { across + 1 } else { 1 };
            // The lower line with both its corners, and above the corners the lines on the sides.
            if across < line || down[x] <= h || down[x + 1 - line] <= h { continue; }
            let colour = u32::from_le_bytes(row[x]) & 0xff_ffff;
            if let Some(o) = p.check((x + 2 - line) as i32, y as i32 - h, size, title, colour) { found.push(o); }
        }
    }
    found
}

/// Whether the line is still where it was. An open menu or a message may lie above a part of it.
pub fn still(f: &Frame, size: (i32, i32), o: &Outline) -> bool {
    let (p, (w, h)) = (Picture::new(f), size);
    let seen = (0..SAMPLES).map(|i| {
        let (dx, dy) = ((w - 1) * i / (SAMPLES - 1), (h - 1) * i / (SAMPLES - 1));
        let line = |x, y, out: (i32, i32)| p.at(x, y) == Some(o.colour) && p.at(x + out.0 * (o.thick - 1), y + out.1 * (o.thick - 1)) == Some(o.colour);
        [(o.x - 1, o.y + dy, (-1, 0)), (o.x + w, o.y + dy, (1, 0)), (o.x + dx, o.y + h, (0, 1))].iter().filter(|(x, y, out)| line(*x, *y, *out)).count()
    }).sum::<usize>();
    seen * 2 >= SAMPLES as usize * 3
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: u32 = 0xaaaaaa;

    fn screen(w: u32, h: u32, ground: impl Fn(i32, i32) -> u32) -> Frame {
        Frame { w, h, data: (0..h as i32).flat_map(|y| (0..w as i32).map(move |x| (x, y))).flat_map(|(x, y)| ground(x, y).to_le_bytes()).collect() }
    }

    fn fill(f: &mut Frame, (x, y, w, h): (i32, i32, i32, i32), colour: impl Fn(i32, i32) -> u32) {
        for b in y.max(0)..(y + h).min(f.h as i32) { for a in x.max(0)..(x + w).min(f.w as i32) {
            let i = (b * f.w as i32 + a) as usize * 4;
            f.data[i..i + 4].copy_from_slice(&colour(a, b).to_le_bytes());
        } }
    }

    /// As labwc draws it, with its title above.
    fn window(f: &mut Frame, (x, y, w, h): (i32, i32, i32, i32), thick: i32, line: u32) {
        fill(f, (x - thick, y - 26 - thick, w + 2 * thick, h + 26 + 2 * thick), |_, _| line);
        fill(f, (x, y - 26, w, 26), |a, _| if a % 7 == 0 { 0x222222 } else { 0xe1dedb });
        fill(f, (x, y, w, h), |a, b| if (a / 9 + b / 13) % 5 == 0 { 0x101010 } else { 0xffffff });
    }

    fn noise(x: i32, y: i32) -> u32 { (x as u32).wrapping_mul(2_654_435_761).wrapping_add((y as u32).wrapping_mul(40_503)).rotate_left(7) & 0xff_ffff }

    fn places(f: &Frame, size: (i32, i32)) -> Vec<(i32, i32)> { find(f, size, 48).iter().map(|o| (o.x, o.y)).collect() }

    #[test]
    fn a_window_is_found_on_every_ground() {
        for thick in [1, 2, 5] {
            for ground in [(|_, _| 0) as fn(i32, i32) -> u32, noise, |_, _| LINE, |x, _| if x < 400 { LINE } else { 0x334455 }] {
                let mut f = screen(800, 480, ground);
                window(&mut f, (133, 71, 400, 300), thick, 0x777777);
                assert_eq!(places(&f, (400, 300)), [(133, 71)], "{thick}");
                // A little less in height could also be a higher title.
                for near in [(401, 300), (399, 300), (400, 270), (400, 340)] { assert!(places(&f, near).is_empty(), "{near:?}"); }
                assert!(still(&f, (400, 300), &find(&f, (400, 300), 48)[0]));
            }
        }
    }

    #[test]
    fn plain_areas_and_empty_screens_hold_no_window() {
        assert!(places(&screen(800, 480, |_, _| 0xffffff), (300, 200)).is_empty());
        let mut f = screen(800, 480, |_, _| 0x305070);
        // Small pictures on a plain ground, as on a desktop.
        for i in 0..5 { fill(&mut f, (30, 20 + i * 80, 48, 48), noise); }
        assert!(places(&f, (300, 200)).is_empty());
    }

    #[test]
    fn a_window_that_is_partly_hidden_is_not_found_anew_but_still_known() {
        let mut f = screen(800, 480, noise);
        window(&mut f, (200, 100, 400, 300), 1, LINE);
        let before = find(&f, (400, 300), 48);
        // A menu that begins at the edge.
        fill(&mut f, (195, 100, 150, 200), |_, _| 0xfafafa);
        assert!(places(&f, (400, 300)).is_empty());
        assert!(still(&f, (400, 300), &before[0]));
        // The window has gone somewhere else.
        let mut f = screen(800, 480, noise);
        window(&mut f, (210, 100, 400, 300), 1, LINE);
        assert!(!still(&f, (400, 300), &before[0]));
    }

    #[test]
    fn two_windows_of_one_size_are_both_told() {
        let mut f = screen(1280, 720, noise);
        window(&mut f, (20, 100, 500, 300), 1, LINE);
        window(&mut f, (700, 200, 500, 300), 1, 0x444444);
        assert_eq!(places(&f, (500, 300)), [(20, 100), (700, 200)]);
    }

    #[test]
    fn a_window_beyond_the_edge_is_not_found() {
        let mut f = screen(800, 480, noise);
        window(&mut f, (-30, 100, 400, 300), 1, LINE);
        assert!(places(&f, (400, 300)).is_empty());
        window(&mut f, (300, 250, 400, 300), 1, LINE);
        assert!(places(&f, (400, 300)).is_empty());
    }

    /// cargo test --release -p dive-host -- --ignored --nocapture how_long_a_search
    #[test]
    #[ignore = "it only prints times"]
    fn how_long_a_search_takes() {
        for (w, h) in [(800, 480), (1920, 1080)] {
            for (name, ground) in [("plain", (|_, _| 0x305070) as fn(i32, i32) -> u32), ("a photo", noise)] {
                let mut f = screen(w, h, ground);
                window(&mut f, (100, 60, 500, 300), 1, LINE);
                let t = std::time::Instant::now();
                assert_eq!(find(&f, (500, 300), 48).len(), 1);
                println!("{w} x {h}, {name}: {:.1?}", t.elapsed());
            }
        }
    }
}
