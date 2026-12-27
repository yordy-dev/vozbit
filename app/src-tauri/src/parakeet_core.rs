//! Audio ownership and timestamped reconciliation, independent of the desktop and ASR.
#[derive(Clone, Debug)]
pub(crate) struct Word {
    pub(crate) text: String,
    pub(crate) start: f64,
    pub(crate) end: f64,
}

pub(crate) struct Window {
    pub(crate) samples: Vec<f32>,
    pub(crate) offset: f64,
    pub(crate) from: f64,
    pub(crate) until: f64,
}

#[derive(Default)]
pub(crate) struct Planner {
    pub(crate) rate: u32,
    samples: Vec<f32>,
    owned: usize,
}

impl Planner {
    pub(crate) fn append(&mut self, samples: &[f32], rate: u32) -> Result<(), String> {
        if rate == 0 || (self.rate != 0 && rate != self.rate) {
            return Err("Cambió la frecuencia del audio anticipado".into());
        }
        self.rate = rate;
        self.samples.extend_from_slice(samples);
        Ok(())
    }

    pub(crate) fn frames(&self) -> usize {
        self.samples.len()
    }

    pub(crate) fn extend_left(&self, window: &Window, offset: f64) -> Window {
        let start = (offset * self.rate as f64).round() as usize;
        let end = (window.offset * self.rate as f64).round() as usize + window.samples.len();
        Window {
            samples: self.samples[start..end].to_vec(),
            offset,
            from: window.from,
            until: window.until,
        }
    }

    pub(crate) fn next(&mut self, final_audio: bool) -> Option<Window> {
        let rate = self.rate as usize;
        let remaining = self.samples.len().saturating_sub(self.owned);
        if remaining == 0 || rate == 0 {
            return None;
        }
        let (cut, end) = if final_audio {
            (self.samples.len(), self.samples.len())
        } else {
            if remaining < self.step(rate) {
                return None;
            }
            let silence = rate / 2;
            let tail = &self.samples[self.samples.len() - silence..];
            let rms =
                (tail.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / silence as f64).sqrt();
            if rms < 0.0015 {
                (self.samples.len() - rate / 4, self.samples.len())
            } else if remaining >= self.step(rate)+self.lookahead(rate) {
                // Half a second of future audio and three seconds of left context protect
                // words at a forced boundary. Ownership is reconciled by timestamps.
                (self.owned + self.step(rate), self.owned + self.step(rate)+self.lookahead(rate))
            } else {
                return None;
            }
        };
        let start = self.owned.saturating_sub(self.context(rate));
        let window = Window {
            samples: self.samples[start..end].to_vec(),
            offset: start as f64 / rate as f64,
            from: self.owned as f64 / rate as f64,
            until: cut as f64 / rate as f64,
        };
        self.owned = cut;
        Some(window)
    }
    fn step(&self,rate:usize)->usize{3*rate}
    fn lookahead(&self,rate:usize)->usize{rate/2}
    fn context(&self,rate:usize)->usize{3*rate}
}

#[derive(Default, Clone)]
pub(crate) struct Transcript {
    words: Vec<Word>,
}

impl Transcript {
    // Only a re-decode of the same audio can resolve an accent at a seam
    // ("Si" -> "Sí."). Never accept a different number or a missing word.
    pub(crate) fn covers(&mut self, previous: &Self) -> bool {
        if self.words.len() < previous.words.len() { return false; }
        for (new, old) in self.words.iter_mut().zip(&previous.words) {
            if same_word(old, new) {
                new.clone_from(old);
            } else if (old.start - new.start).abs() > 0.16
                || (old.end - new.end).abs() > 0.24
                || unaccented(&old.text) != unaccented(&new.text)
            {
                return false;
            }
        }
        true
    }

    pub(crate) fn append(&mut self, mut words: Vec<Word>, window: &Window) -> Result<(), String> {
        offset_words(&mut words, window.offset)?;
        // Lookahead is useful context, but belongs to the following window.
        words.retain(|w| (w.start + w.end) / 2.0 < window.until);
        if self.words.is_empty() {
            self.words = words;
            return Ok(());
        }
        if words.is_empty() {
            return Ok(());
        }
        let anchor = find_anchor(&self.words, &words, window.offset);
        if let Some((_, b, matched, _)) = anchor {
            // Keep already-owned words stable. A new decode must confirm the
            // committed suffix before appending; it cannot rewrite that prefix.
            self.words.extend(words.into_iter().skip(b+matched));
            return Ok(());
        }
        // No shared speech is also valid when the boundary lies in silence.
        if self
            .words
            .last()
            .is_some_and(|w| w.end <= window.from + 0.2)
            && words.first().is_some_and(|w| w.start >= window.from - 0.2)
        {
            self.words.extend(words);
            return Ok(());
        }
        Err("No se pudo confirmar la unión del audio; se usará la grabación completa".into())
    }
    pub(crate) fn text(&self) -> String {
        self.words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

type Anchor = (usize, usize, usize, f64);

fn offset_words(words: &mut [Word], offset: f64) -> Result<(), String> {
    for word in words {
        if !word.start.is_finite() || !word.end.is_finite() || word.end < word.start {
            return Err("Parakeet devolvió tiempos inválidos".into());
        }
        word.start += offset;
        word.end += offset;
    }
    Ok(())
}

fn same_word(old: &Word, new: &Word) -> bool {
    normalize(&old.text) == normalize(&new.text) && (old.start - new.start).abs() <= 0.65
}

fn candidate(old: &[Word], new: &[Word], offset: f64) -> Option<(usize, f64)> {
    let token = normalize(&old[0].text);
    if old[0].start < offset || token.is_empty() || !same_word(&old[0], &new[0]) {
        return None;
    }
    let matched = old
        .iter()
        .zip(new)
        .take_while(|(a, b)| same_word(a, b))
        .count();
    if matched == 1 && token.chars().count() < 3 {
        return None;
    }
    Some((matched, (old[0].start - new[0].start).abs()))
}

fn better_anchor(previous: Option<Anchor>, matched: usize, distance: f64) -> bool {
    previous.is_none_or(|(_, _, best, gap)| matched > best || (matched == best && distance < gap))
}

fn find_anchor(old: &[Word], new: &[Word], offset: f64) -> Option<Anchor> {
    let mut anchor = None;
    for a in old.len().saturating_sub(32)..old.len() {
        for b in 0..new.len().min(32) {
            if let Some((matched, distance)) = candidate(&old[a..], &new[b..], offset) {
                if a+matched!=old.len(){continue;}
                if better_anchor(anchor, matched, distance) {
                    anchor = Some((a, b, matched, distance));
                }
            }
        }
    }
    // A lone short reply ("sí", "no") cannot provide a multi-word anchor.
    // Accept only the same isolated token at the same time, never a guessed
    // match between repeated syllables.
    anchor.or_else(|| {
        let last = old.last()?;
        let first = new.first()?;
        if last.start < offset || normalize(&last.text).is_empty()
            || !same_word(last, first)
            || (last.start - first.start).abs() > 0.15
            || (last.end - first.end).abs() > 0.2
            || old.iter().rev().nth(1).is_some_and(|w| w.end >= offset)
            || new.get(1).is_some_and(|w| w.start < first.end + 0.35)
        {
            return None;
        }
        Some((old.len()-1, 0, 1, 0.0))
    })
}


fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn unaccented(text: &str) -> String {
    normalize(text).chars().map(|c| match c {
        'á' => 'a', 'é' => 'e', 'í' => 'i', 'ó' => 'o', 'ú' => 'u', _ => c
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_pause_can_start_recognition_at_three_seconds(){
        let mut planner=Planner::default();planner.append(&vec![0.1;40000],16000).unwrap();planner.append(&vec![0.0;8000],16000).unwrap();let window=planner.next(false).expect("Do not wait six seconds after a short sentence");assert_eq!(window.until,2.75);assert_eq!(window.samples.len(),48000);
    }
    #[test]
    fn context_cannot_replace_a_previously_committed_word_with_a_new_accent(){
        let words=["La","clase","explica","la","ecuación","y","después","dicto","nombres"];
        let mut transcript=Transcript::default();let initial=words.iter().enumerate().map(|(i,text)|word(text,i as f64*0.5+0.1)).collect();
        transcript.append(initial,&window(0.0,5.0,0.0)).unwrap();let mut changed=words.iter().enumerate().map(|(i,text)|word(if *text=="dicto"{"dictó"}else{text},i as f64*0.5+0.1)).collect::<Vec<_>>();changed.push(word("exactos",5.5));
        transcript.append(changed,&window(5.0,7.0,0.0)).unwrap();assert_eq!(transcript.text(),"La clase explica la ecuación y después dicto nombres exactos");
    }
    fn word(text: &str, time: f64) -> Word {
        Word {
            text: text.into(),
            start: time,
            end: time + 0.2,
        }
    }
    fn window(from: f64, until: f64, offset: f64) -> Window {
        Window {
            samples: vec![],
            from,
            until,
            offset,
        }
    }

    #[test]
    fn continuous_paragraph_is_partitioned_without_losing_audio() {
        let mut p = Planner::default();
        let mut end = 0.0;
        for _ in 0..240 {
            p.append(&vec![0.1; 8000], 16000).unwrap();
            while let Some(w) = p.next(false) {
                assert_eq!(w.from, end);
                assert!(w.until - w.from <= 9.0);
                assert!(w.samples.len() <= 12 * 16000);
                end = w.until;
            }
        }
        let tail = p.next(true).unwrap();
        assert_eq!(tail.from, end);
        assert_eq!(tail.until, 120.0);
        assert!(end >= 112.0);
        assert!(p.next(true).is_none());
        assert_eq!(p.frames(), 120 * 16000);
    }

    #[test]
    fn short_dictation_stays_whole_and_pause_has_context() {
        let mut p = Planner::default();
        p.append(&vec![0.1; 2 * 16000], 16000).unwrap();
        assert!(p.next(false).is_none());
        let w = p.next(true).unwrap();
        assert_eq!(w.samples.len(), 2 * 16000);
        let mut p = Planner::default();
        p.append(&vec![0.1; 6 * 16000], 16000).unwrap();
        p.append(&vec![0.0; 8000], 16000).unwrap();
        let w = p.next(false).unwrap();
        assert!(w.until > 6.0 && w.until < 6.5);
        assert_eq!(w.offset, 0.0);
    }

    #[test]
    fn overlaps_do_not_duplicate_repeated_words_or_change_numbers() {
        let mut t = Transcript::default();
        t.append(
            vec![
                word("Hola", 0.2),
                word("hola,", 0.7),
                word("RUC", 1.2),
                word("10409027270.", 1.8),
            ],
            &window(0.0, 2.2, 0.0),
        )
        .unwrap();
        t.append(
            vec![
                word("RUC", 0.2),
                word("10409027270.", 0.8),
                word("La", 1.3),
                word("ecuación", 1.7),
                word("3x", 2.1),
            ],
            &window(2.2, 5.0, 1.0),
        )
        .unwrap();
        assert_eq!(t.text(), "Hola hola, RUC 10409027270. La ecuación 3x");
    }

    #[test]
    fn unconfirmed_lookahead_is_not_committed_twice() {
        let mut t = Transcript::default();
        t.append(
            vec![
                word("primera", 0.3),
                word("palabra", 1.0),
                word("segunda", 2.3),
            ],
            &window(0.0, 2.0, 0.0),
        )
        .unwrap();
        assert_eq!(t.text(), "primera palabra");
        t.append(
            vec![
                word("primera", 0.3),
                word("palabra", 1.0),
                word("segunda", 2.3),
            ],
            &window(2.0, 3.0, 0.0),
        )
        .unwrap();
        assert_eq!(t.text(), "primera palabra segunda");
    }

    #[test]
    fn retry_accepts_a_timed_accent_but_never_another_number_or_missing_word() {
        let old = Transcript { words: vec![word("Si", 0.96), word("13", 2.5)] };
        let mut corrected = Transcript { words: vec![word("Sí.", 0.96), word("13", 2.5)] };
        assert!(corrected.covers(&old));
        assert_eq!(corrected.text(), "Sí. 13");
        corrected.words[1] = word("3", 2.5);
        assert!(!corrected.covers(&old));
        corrected.words.pop();
        assert!(!corrected.covers(&old));
        corrected.words = vec![word("Sí", 1.8), word("13", 2.5)];
        assert!(!corrected.covers(&old));
    }

    #[test]
    fn conflicting_overlap_requests_complete_audio_instead_of_guessing() {
        let mut t = Transcript::default();
        t.append(vec![word("girasoles", 1.0)], &window(0.0, 2.0, 0.0))
            .unwrap();
        assert!(t
            .append(vec![word("girosol", 1.0)], &window(2.0, 3.0, 0.0))
            .is_err());
        assert_eq!(t.text(), "girasoles");
    }

    #[test]
    fn rejects_changed_sample_rate_without_losing_previous_samples() {
        let mut p = Planner::default();
        assert!(p.append(&[0.1], 0).is_err());
        assert_eq!(p.frames(), 0);
        p.append(&[0.1; 400], 48000).unwrap();
        assert!(p.append(&[0.1; 20], 44100).is_err());
        assert_eq!(p.frames(), 400);
    }

    #[test]
    fn overlap_does_not_introduce_capitals_in_the_middle_of_a_sentence() {
        let mut t = Transcript::default();
        t.append(
            vec![word("la", 0.4), word("explicación", 1.0)],
            &window(0.0, 2.0, 0.0),
        )
        .unwrap();
        t.append(
            vec![word("Explicación", 1.0), word("completa.", 2.2)],
            &window(2.0, 3.0, 0.0),
        )
        .unwrap();
        assert_eq!(t.text(), "la explicación completa.");
    }
}
