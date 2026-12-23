//! Mean wall time per frame of the named parts of one system (diagnostic).
use std::time::{Duration, Instant};

/// Reports every 300 frames; without a running clock every call is a branch.
pub(crate) struct Sections<const N: usize> {
    frames: u64,
    spent: [Duration; N],
    last: Option<Instant>,
}

impl<const N: usize> Default for Sections<N> {
    fn default() -> Self {
        Self { frames: 0, spent: [Duration::ZERO; N], last: None }
    }
}

impl<const N: usize> Sections<N> {
    pub(crate) fn start(&mut self, enabled: bool) {
        self.last = enabled.then(Instant::now);
    }

    /// Adds the time since the previous mark to section `index`.
    pub(crate) fn mark(&mut self, index: usize) {
        if let Some(last) = &mut self.last {
            let now = Instant::now();
            self.spent[index] += now - *last;
            *last = now;
        }
    }

    pub(crate) fn finish(&mut self, name: &str, labels: [&str; N]) {
        if self.last.take().is_none() {
            return;
        }
        self.frames += 1;
        if self.frames.is_multiple_of(300) {
            let mut line = format!("{name} frames={}", self.frames);
            for (label, spent) in labels.iter().zip(self.spent) {
                line += &format!(" {label}_us={:.1}", spent.as_secs_f64() * 1e6 / self.frames as f64);
            }
            println!("{line}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Sections;

    #[test]
    fn time_goes_to_the_marked_section_and_only_while_enabled() {
        let mut sections = Sections::<2>::default();
        sections.start(false);
        sections.mark(0);
        sections.finish("off", ["a", "b"]);
        assert_eq!((sections.frames, sections.spent[0].as_nanos()), (0, 0));
        sections.start(true);
        std::thread::sleep(std::time::Duration::from_millis(2));
        sections.mark(1);
        sections.finish("on", ["a", "b"]);
        assert!(sections.frames == 1 && sections.spent[0].is_zero() && sections.spent[1].as_millis() >= 2);
    }
}
