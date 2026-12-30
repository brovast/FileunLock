use std::sync::Arc;

use super::mask::MaskPattern;

pub trait CandidateSource: Send + Sync {
    fn total(&self) -> u128;
    fn get(&self, index: u128) -> Option<String>;
}

pub fn pow_sat(base: u128, exp: usize) -> u128 {
    let mut r = 1u128;
    for _ in 0..exp {
        match r.checked_mul(base) {
            Some(v) => r = v,
            None => return u128::MAX,
        }
    }
    r
}

pub struct BruteForceSource {
    chars: Vec<char>,
    min_len: usize,
    starts: Vec<u128>,
    total: u128,
}

impl BruteForceSource {
    pub fn new(chars: Vec<char>, min_len: usize, max_len: usize) -> Self {
        let mut starts = Vec::new();
        let mut total: u128 = 0;
        let base = chars.len() as u128;
        for len in min_len..=max_len {
            starts.push(total);
            total = total.saturating_add(pow_sat(base, len));
        }
        Self {
            chars,
            min_len,
            starts,
            total,
        }
    }

    fn candidate(&self, mut index: u128, len: usize) -> String {
        let mut buf = vec![' '; len];
        let base = self.chars.len() as u128;
        for pos in (0..len).rev() {
            buf[pos] = self.chars[(index % base) as usize];
            index /= base;
        }
        buf.into_iter().collect()
    }
}

impl CandidateSource for BruteForceSource {
    fn total(&self) -> u128 {
        self.total
    }

    fn get(&self, index: u128) -> Option<String> {
        if index >= self.total {
            return None;
        }
        let base = self.chars.len() as u128;
        for (i, start) in self.starts.iter().enumerate() {
            let len = self.min_len + i;
            let count = pow_sat(base, len);
            if index < start.saturating_add(count) {
                return Some(self.candidate(index - *start, len));
            }
        }
        None
    }
}

pub struct MaskSource {
    pattern: MaskPattern,
}

impl MaskSource {
    pub fn new(pattern: MaskPattern) -> Self {
        Self { pattern }
    }
}

impl CandidateSource for MaskSource {
    fn total(&self) -> u128 {
        self.pattern.total
    }

    fn get(&self, index: u128) -> Option<String> {
        if index >= self.pattern.total {
            return None;
        }
        Some(self.pattern.candidate(index))
    }
}

pub struct DictSource {
    words: Vec<String>,
}

impl DictSource {
    pub fn new(words: Vec<String>) -> Self {
        Self { words }
    }
}

impl CandidateSource for DictSource {
    fn total(&self) -> u128 {
        self.words.len() as u128
    }

    fn get(&self, index: u128) -> Option<String> {
        if index > usize::MAX as u128 {
            return None;
        }
        self.words.get(index as usize).cloned()
    }
}
pub struct ChainSource {
    parts: Vec<(u128, Arc<dyn CandidateSource>)>,
    total: u128,
}

impl ChainSource {
    pub fn new(parts: Vec<Arc<dyn CandidateSource>>) -> Self {
        let mut offsets = Vec::new();
        let mut total: u128 = 0;
        for p in &parts {
            offsets.push((total, p.clone()));
            total = total.saturating_add(p.total());
        }
        Self {
            parts: offsets,
            total,
        }
    }
}

impl CandidateSource for ChainSource {
    fn total(&self) -> u128 {
        self.total
    }

    fn get(&self, index: u128) -> Option<String> {
        if index >= self.total {
            return None;
        }
        for (offset, part) in &self.parts {
            let end = offset.saturating_add(part.total());
            if index >= *offset && index < end {
                return part.get(index - *offset);
            }
        }
        None
    }
}
