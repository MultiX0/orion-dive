//! Changes the rate of a mono stream, without clicks between its pieces.

/// Zero crossings of the filter on each side.
const SIDE: usize = 16;

pub struct Resampler {
    up: usize,
    down: usize,
    taps: usize,
    /// One row of the filter for each of the `up` places between two samples.
    rows: Vec<f32>,
    past: Vec<f32>,
    at: usize,
    phase: usize,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        let divisor = gcd(from.max(1), to.max(1));
        let (up, down) = ((to.max(1) / divisor) as usize, (from.max(1) / divisor) as usize);
        // Going down, the filter gets longer and cuts what the new rate cannot hold.
        let stretch = (down as f64 / up as f64).max(1.0);
        let half = (SIDE as f64 * stretch).ceil();
        let taps = half as usize * 2;
        let mut rows = Vec::with_capacity(if up == down { 0 } else { up * taps });
        if up != down {
            for phase in 0..up {
                let row: Vec<f64> = (0..taps).map(|k| {
                    let x = k as f64 - (half - 1.0) - phase as f64 / up as f64;
                    let t = std::f64::consts::PI * x * 0.93 / stretch;
                    let window = (1.0 - (x / half).powi(2)).max(0.0).sqrt();
                    (if t.abs() < 1e-9 { 1.0 } else { t.sin() / t }) * bessel(9.0 * window) / bessel(9.0)
                }).collect();
                let sum: f64 = row.iter().sum();
                rows.extend(row.iter().map(|v| (v / sum) as f32));
            }
        }
        Self { up, down, taps, rows, past: vec![0.0; half as usize - 1], at: 0, phase: 0 }
    }

    /// Appends the sound at the new rate to `out`.
    pub fn run(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.up == self.down { return out.extend_from_slice(input); }
        self.past.extend_from_slice(input);
        while self.at + self.taps <= self.past.len() {
            let row = &self.rows[self.phase * self.taps..][..self.taps];
            out.push(dot(row, &self.past[self.at..self.at + self.taps]));
            self.phase += self.down;
            self.at += self.phase / self.up;
            self.phase %= self.up;
        }
        let used = self.at.min(self.past.len());
        self.past.drain(..used);
        self.at -= used;
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0.0; 8];
    for (a, b) in a.chunks_exact(8).zip(b.chunks_exact(8)) { for i in 0..8 { lanes[i] += a[i] * b[i]; } }
    let rest = a.len() / 8 * 8;
    lanes.iter().sum::<f32>() + a[rest..].iter().zip(&b[rest..]).map(|(a, b)| a * b).sum::<f32>()
}

/// The window's base function, as a series.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..40 { term *= (x / 2.0 / k as f64).powi(2); sum += term; }
    sum
}

fn gcd(a: u32, b: u32) -> u32 { if b == 0 { a } else { gcd(b, a % b) } }

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn tone(hz: f64, rate: u32, seconds: f64) -> Vec<f32> { (0..(rate as f64 * seconds) as usize).map(|n| (TAU * hz * n as f64 / rate as f64).sin() as f32 * 0.5).collect() }

    fn convert(input: &[f32], from: u32, to: u32, piece: usize) -> Vec<f32> {
        let (mut r, mut out) = (Resampler::new(from, to), Vec::new());
        for p in input.chunks(piece) { r.run(p, &mut out); }
        out
    }

    /// Loudness of what is left when the best fitting tone is taken away, in decibels below the tone.
    fn noise(sound: &[f32], hz: f64, rate: u32) -> f64 {
        let s = &sound[rate as usize / 20..sound.len() - rate as usize / 20];
        let wave = |n: usize| (TAU * hz * n as f64 / rate as f64).sin_cos();
        let mut m = [0.0; 5];
        for (n, v) in s.iter().enumerate() { let (sin, cos) = wave(n); for (m, x) in m.iter_mut().zip([sin * sin, sin * cos, cos * cos, sin * *v as f64, cos * *v as f64]) { *m += x; } }
        let whole = m[0] * m[2] - m[1] * m[1];
        let (a, b) = ((m[3] * m[2] - m[4] * m[1]) / whole, (m[4] * m[0] - m[3] * m[1]) / whole);
        let rest: f64 = s.iter().enumerate().map(|(n, v)| { let (sin, cos) = wave(n); (*v as f64 - a * sin - b * cos).powi(2) }).sum::<f64>() / s.len() as f64;
        10.0 * ((a * a + b * b) / 2.0 / rest.max(1e-15)).log10()
    }

    #[test]
    fn speech_frequencies_pass_unchanged_at_every_usual_rate() {
        for (from, to) in [(48000, 16000), (44100, 16000), (16000, 24000), (24000, 48000), (24000, 44100), (24000, 96000), (8000, 16000), (32000, 16000), (192000, 16000), (22050, 16000)] {
            for hz in [200.0, 1000.0, 3400.0] {
                let out = convert(&tone(hz, from, 1.0), from, to, 480);
                assert!((out.len() as i64 - to as i64).abs() < to as i64 / 100, "{from} to {to} gave {}", out.len());
                let clean = noise(&out, hz, to);
                assert!(clean > 70.0, "{from} to {to} at {hz} Hz: {clean:.0} dB");
            }
        }
    }

    #[test]
    fn what_the_new_rate_cannot_hold_does_not_come_back_as_a_false_tone() {
        for hz in [9000.0, 12000.0, 20000.0] {
            let out = convert(&tone(hz, 48000, 0.5), 48000, 16000, 480);
            let loud = out[400..out.len() - 400].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(loud < 0.5 * 0.001, "{hz} Hz leaves {loud}");
        }
    }

    #[test]
    fn the_size_of_the_pieces_makes_no_difference() {
        let sound = tone(440.0, 44100, 0.3);
        let whole = convert(&sound, 44100, 16000, sound.len());
        for piece in [1, 7, 441, 1024] { assert_eq!(convert(&sound, 44100, 16000, piece), whole); }
    }
}
