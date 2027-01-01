//! A network line made worse on purpose, for checks of an online race (row
//! 871): the same model for the game's socket (`crate::net_session::Wire`) and
//! for races in made-up time (grid-remote-car).

/// Written as `DELAY,JITTER,LOSS`, then in any order `;burst=EVERY,LEAST,MOST`
/// (nothing sent arrives for that long), `;jump=EVERY,LASTS,DELAY` (another
/// delay for a while, the first time after EVERY) and `;twice=SHARE` (a second
/// copy, later). Times one way in ms, EVERY and LASTS in s, shares in %.
#[derive(Clone, Debug)]
pub struct Line {
    delay: f64,
    /// ± this much: messages overtake each other.
    jitter: f64,
    loss: f64,
    twice: f64,
    burst: Option<[f64; 3]>,
    jump: Option<[f64; 3]>,
    /// The burst that comes or runs: from, to, s.
    silent: [f64; 2],
    random: u64,
}

impl Line {
    pub fn parse(text: &str, seed: u64) -> Result<Self, String> {
        let bad = |what: &str| format!("{what}: a line is DELAY,JITTER,LOSS[;burst=EVERY,LEAST,MOST][;jump=EVERY,LASTS,DELAY][;twice=SHARE]");
        let numbers = |text: &str| -> Option<Vec<f64>> {
            text.split(',').map(|v| v.trim().parse().ok().filter(|v: &f64| v.is_finite() && *v >= 0.)).collect()
        };
        let mut parts = text.split(';');
        let first = parts.next().and_then(numbers).filter(|v| v.len() == 3).ok_or_else(|| bad(text))?;
        // Never all zero, for the generator.
        let random = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut line = Self {
            delay: first[0] / 1e3, jitter: first[1] / 1e3, loss: first[2] / 100., twice: 0., burst: None, jump: None,
            silent: [f64::INFINITY; 2], random,
        };
        for part in parts {
            match part.split_once('=').and_then(|(key, v)| Some((key.trim(), numbers(v)?))) {
                Some(("burst", v)) if v.len() == 3 && v[0] > 0. && v[1] <= v[2] => {
                    line.burst = Some([v[0], v[1] / 1e3, v[2] / 1e3]);
                    line.next_burst(0.);
                }
                Some(("jump", v)) if v.len() == 3 && v[0] > 0. => line.jump = Some([v[0], v[1], v[2] / 1e3]),
                Some(("twice", v)) if v.len() == 1 => line.twice = v[0] / 100.,
                _ => return Err(bad(part)),
            }
        }
        Ok(line)
    }

    /// A line that changes nothing.
    pub fn plain() -> Self {
        Self::parse("0,0,0", 1).expect("a written line")
    }

    fn random(&mut self) -> f64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 11) as f64 / (1u64 << 53) as f64
    }

    /// From half to one and a half times EVERY after `now`.
    fn next_burst(&mut self, now: f64) {
        let Some([every, least, most]) = self.burst else { return };
        let from = now + every * (0.5 + self.random());
        self.silent = [from, from + least + (most - least) * self.random()];
    }

    /// When a message sent at `now` arrives, s: never, once or twice. `now`
    /// must not go back.
    pub fn arrivals(&mut self, now: f64) -> impl Iterator<Item = f64> + use<> {
        let [lost, shift, again, later] = std::array::from_fn(|_| self.random());
        while now >= self.silent[1] {
            self.next_burst(self.silent[1]);
        }
        let delay = match self.jump {
            Some([every, lasts, delay]) if now >= every && now % every < lasts => delay,
            _ => self.delay,
        };
        let at = now + (delay + (shift * 2. - 1.) * self.jitter).max(0.);
        let arrives = lost >= self.loss && now < self.silent[0];
        let second = (again < self.twice).then_some(at + 0.005 + later * (delay + self.jitter));
        arrives.then_some(at).into_iter().chain(second.filter(|_| arrives))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a line does to a message every 10 ms for `seconds`.
    fn sent(text: &str, seconds: usize) -> Vec<(f64, Vec<f64>)> {
        let mut line = Line::parse(text, 5).unwrap();
        (0..seconds * 100).map(|k| k as f64 * 0.01).map(|now| (now, line.arrivals(now).map(|at| at - now).collect())).collect()
    }

    #[test]
    fn a_plain_line_changes_nothing() {
        assert!(sent("0,0,0", 10).iter().all(|(_, on_the_way)| on_the_way == &[0.]));
    }

    #[test]
    fn delay_jitter_loss_and_doubles_are_as_written() {
        let all = sent("100,20,10;twice=5", 100);
        let first: Vec<f64> = all.iter().filter_map(|(_, w)| w.first().copied()).collect();
        assert!((8800..9200).contains(&first.len()), "{}", first.len());
        assert!(first.iter().all(|w| (0.0799..0.1201).contains(w)));
        let twice = all.iter().filter(|(_, w)| w.len() == 2).count();
        assert!((350..550).contains(&twice), "{twice}");
        // Some overtake others.
        let arrivals: Vec<f64> = all.iter().filter_map(|(now, w)| Some(now + w.first()?)).collect();
        assert!(arrivals.windows(2).any(|a| a[1] < a[0]));
    }

    #[test]
    fn a_burst_is_silence_of_the_written_length() {
        let all = sent("20,0,0;burst=5,200,500", 100);
        let mut gaps = Vec::new();
        for (_, way) in &all {
            match (way.is_empty(), gaps.last_mut()) {
                (true, Some(n)) => *n += 1,
                (true, None) => gaps.push(1),
                (false, _) => gaps.push(0),
            }
        }
        gaps.retain(|n| *n > 0);
        assert!((14..28).contains(&gaps.len()), "{gaps:?}");
        assert!(gaps.iter().all(|n| (19..=51).contains(n)), "{gaps:?}");
    }

    #[test]
    fn the_ping_jumps_and_comes_back() {
        for (now, way) in sent("20,0,0;jump=10,3,125", 60) {
            let high = now >= 10. && now % 10. < 3.;
            assert!((way[0] - if high { 0.125 } else { 0.02 }).abs() < 1e-9, "{now}: {way:?}");
        }
    }

    #[test]
    fn a_wrong_line_is_refused() {
        for text in ["", "1,2", "1,2,3,4", "a,0,0", "-1,0,0", "0,0,0;burst=5", "0,0,0;jump=0,1,1", "0,0,0;x=1", "inf,0,0"] {
            assert!(Line::parse(text, 1).is_err(), "{text}");
        }
    }
}
