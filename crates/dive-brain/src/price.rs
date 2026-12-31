//! Prices per million tokens, from the public price list. An unknown model counts as the most expensive one here.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tokens { pub input: i64, pub output: i64, pub cache_read: i64, pub cache_write: i64 }

pub fn dollars(model: &str, t: Tokens) -> f64 {
    let (input, output, read, write) = match model {
        m if m.starts_with("claude-haiku-5-5") => (0.10, 0.50, 0.01, 0.125),
        m if m.starts_with("claude-sonnet-5-6") => (2.0, 10.0, 0.10, 2.5),
        m if m.starts_with("claude-opus-5-6") => (4.0, 20.0, 0.20, 5.0),
        _ => (8.0, 40.0, 0.80, 10.0),
    };
    (t.input as f64 * input + t.output as f64 * output + t.cache_read as f64 * read + t.cache_write as f64 * write) / 1e6
}
