//! Similar sounds and automatic labels, both from CLAP vectors.
//!
//! CLAP puts every sound in the same narrow cone: two unrelated samples (a
//! kick and a hi-hat) still have a similarity of 0.99. So the index takes
//! the library's average vector away from each one first ("centering"),
//! and compares what is left. Centered similarities spread from about -0.3
//! for very different sounds to 1 for the same one, which is what the list
//! shows as a percentage.
//!
//! Each centered vector is kept as one signed byte per number with its own
//! scale, a quarter of the memory of plain floats: about 130 MB for 250,000
//! samples instead of 512 MB. Finding the closest sounds is a dot product
//! with each, a few milliseconds per ten thousand samples.
//!
//! Labels for badly named files come from their neighbours: the classifier
//! looks at the closest samples whose instrument (or genre) is known from a
//! clear name or a user correction, and lets them vote. So it learns from the
//! user's own library, and every correction makes the next guesses better.

use std::collections::HashMap;

/// Sums vectors to find their average, for building an index in two passes
/// without holding every vector at once.
#[derive(Debug, Clone)]
pub struct MeanBuilder {
    sum: Vec<f64>,
    count: usize,
}

impl MeanBuilder {
    pub fn new(dim: usize) -> Self {
        Self {
            sum: vec![0.0; dim],
            count: 0,
        }
    }

    /// Adds one vector; empty (all zero) vectors are left out.
    pub fn add(&mut self, v: &[f32]) {
        if v.len() != self.sum.len() || is_empty(v) {
            return;
        }
        for (s, x) in self.sum.iter_mut().zip(v) {
            *s += f64::from(*x);
        }
        self.count += 1;
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn mean(&self) -> Vec<f32> {
        let n = self.count.max(1) as f64;
        self.sum.iter().map(|s| (s / n) as f32).collect()
    }
}

/// Vectors for many samples, all of the same length, stored centered on the
/// library's average.
#[derive(Debug, Clone, Default)]
pub struct VectorIndex {
    pub dim: usize,
    pub ids: Vec<i64>,
    /// The centered unit vectors, one byte per number.
    codes: Vec<i8>,
    /// What one step of a code is worth, per vector.
    scale: Vec<f32>,
    /// Length of each vector after centering; 0 for an empty vector.
    norm: Vec<f32>,
    mean: Vec<f32>,
    /// Running sum and count of every vector in, for centering again as the
    /// library grows.
    sum: Vec<f64>,
    count: usize,
    /// How many vectors the current average came from.
    centered_at: usize,
    pos: HashMap<i64, usize>,
}

/// An index is centered again each time it doubles past this.
const RECENTER_FROM: usize = 8;

fn is_empty(v: &[f32]) -> bool {
    v.iter().all(|x| *x == 0.0)
}

impl VectorIndex {
    /// An index from flat `data`, `dim` numbers per id, centered on their
    /// average.
    pub fn new(dim: usize, ids: Vec<i64>, data: Vec<f32>) -> Self {
        assert_eq!(ids.len() * dim, data.len(), "one vector per id");
        let mut mean = MeanBuilder::new(dim);
        for v in data.chunks(dim.max(1)) {
            mean.add(v);
        }
        let mut index = Self::with_mean(dim, &mean);
        for (id, v) in ids.into_iter().zip(data.chunks(dim.max(1))) {
            index.insert(id, v);
        }
        index
    }

    /// An empty index centered on an average worked out beforehand, to be
    /// filled with the same vectors.
    pub fn with_mean(dim: usize, mean: &MeanBuilder) -> Self {
        Self {
            dim,
            mean: mean.mean(),
            sum: vec![0.0; dim],
            centered_at: mean.count(),
            ..Default::default()
        }
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn contains(&self, id: i64) -> bool {
        self.pos.contains_key(&id)
    }

    /// The vector stored for `id`, as it was before centering (close to the
    /// original, not exact). An empty vector comes back as zeros.
    pub fn vector(&self, id: i64) -> Option<Vec<f32>> {
        self.pos.get(&id).map(|&i| self.raw(i))
    }

    fn raw(&self, i: usize) -> Vec<f32> {
        if self.norm[i] == 0.0 {
            return vec![0.0; self.dim];
        }
        let k = self.scale[i] * self.norm[i];
        self.codes[i * self.dim..(i + 1) * self.dim]
            .iter()
            .zip(&self.mean)
            .map(|(c, m)| f32::from(*c) * k + m)
            .collect()
    }

    /// Centers `v` on the average and makes it unit length; `None` when
    /// nothing is left.
    fn center(&self, v: &[f32]) -> Option<(Vec<f32>, f32)> {
        if is_empty(v) {
            return None;
        }
        let mut c: Vec<f32> = if self.mean.len() == v.len() {
            v.iter().zip(&self.mean).map(|(x, m)| x - m).collect()
        } else {
            v.to_vec()
        };
        let n = dot(&c, &c).sqrt();
        if n < 1e-6 {
            return None;
        }
        c.iter_mut().for_each(|x| *x /= n);
        Some((c, n))
    }

    fn encode(&self, v: &[f32]) -> (Vec<i8>, f32, f32) {
        match self.center(v) {
            Some((u, n)) => {
                let m = u.iter().fold(0.0f32, |a, x| a.max(x.abs()));
                let scale = m / 127.0;
                let codes = u
                    .iter()
                    .map(|x| (x / scale).round().clamp(-127.0, 127.0) as i8)
                    .collect();
                (codes, scale, n)
            }
            None => (vec![0; self.dim], 0.0, 0.0),
        }
    }

    pub fn insert(&mut self, id: i64, v: &[f32]) {
        self.insert_deferred(id, v);
        if self.wants_recenter() {
            self.recenter();
        }
    }

    /// Adds or replaces one vector, leaving the centering for later: with a
    /// big index, centering again stores every vector anew, so the caller
    /// can do it away from the window by building the index again.
    pub fn insert_deferred(&mut self, id: i64, v: &[f32]) {
        assert_eq!(v.len(), self.dim);
        if self.sum.len() != self.dim {
            self.sum = vec![0.0; self.dim];
        }
        if self.mean.len() != self.dim {
            self.mean = vec![0.0; self.dim];
        }
        let (codes, scale, norm) = self.encode(v);
        if let Some(&i) = self.pos.get(&id) {
            // The old vector leaves the running sum.
            if self.norm[i] > 0.0 {
                let old = self.raw(i);
                for (s, x) in self.sum.iter_mut().zip(&old) {
                    *s -= f64::from(*x);
                }
                self.count -= 1;
            }
            self.codes[i * self.dim..(i + 1) * self.dim].copy_from_slice(&codes);
            self.scale[i] = scale;
            self.norm[i] = norm;
        } else {
            self.pos.insert(id, self.ids.len());
            self.ids.push(id);
            self.codes.extend_from_slice(&codes);
            self.scale.push(scale);
            self.norm.push(norm);
        }
        if !is_empty(v) {
            for (s, x) in self.sum.iter_mut().zip(v) {
                *s += f64::from(*x);
            }
            self.count += 1;
        }
    }

    /// The index has doubled since it was last centered.
    pub fn wants_recenter(&self) -> bool {
        self.count >= RECENTER_FROM && self.count >= self.centered_at * 2
    }

    /// Takes the current average of every vector in as the new centre, and
    /// stores each vector again around it.
    pub fn recenter(&mut self) {
        let n = self.count.max(1) as f64;
        let mean: Vec<f32> = self.sum.iter().map(|s| (s / n) as f32).collect();
        let raws: Vec<Vec<f32>> = (0..self.len()).map(|i| self.raw(i)).collect();
        self.mean = mean;
        self.centered_at = self.count;
        for (i, v) in raws.iter().enumerate() {
            let (codes, scale, norm) = self.encode(v);
            self.codes[i * self.dim..(i + 1) * self.dim].copy_from_slice(&codes);
            self.scale[i] = scale;
            self.norm[i] = norm;
        }
    }

    /// Centered similarity of the stored vector at `i` to a centered unit
    /// query.
    fn centered_score(&self, i: usize, q: &[f32]) -> f32 {
        let codes = &self.codes[i * self.dim..(i + 1) * self.dim];
        codes
            .iter()
            .zip(q)
            .map(|(c, x)| f32::from(*c) * x)
            .sum::<f32>()
            * self.scale[i]
    }

    /// The `k` samples that sound closest to `query` (an audio vector),
    /// most similar first, leaving out `exclude` (usually the sample
    /// itself). Similarities are centered, from about -1 to 1.
    pub fn nearest(&self, query: &[f32], k: usize, exclude: Option<i64>) -> Vec<(i64, f32)> {
        let Some((q, _)) = self.center(query) else {
            return Vec::new();
        };
        self.top(k, exclude, |i| self.centered_score(i, &q))
    }

    /// The `k` samples closest to `query` by plain similarity, for a text
    /// vector, which lives in another part of the space than the sounds.
    pub fn nearest_raw(&self, query: &[f32], k: usize, exclude: Option<i64>) -> Vec<(i64, f32)> {
        let base = dot(&self.mean, query);
        self.top(k, exclude, |i| self.raw_score(i, query, base))
    }

    /// Ranks only IDs allowed by the active library filters.
    pub fn nearest_matching(
        &self,
        query: &[f32],
        k: usize,
        allowed: impl Fn(i64) -> bool,
        raw: bool,
    ) -> Vec<(i64, f32)> {
        if raw {
            let base = dot(&self.mean, query);
            self.top_matching(k, allowed, |i| self.raw_score(i, query, base))
        } else {
            let Some((q, _)) = self.center(query) else {
                return Vec::new();
            };
            self.top_matching(k, allowed, |i| self.centered_score(i, &q))
        }
    }

    /// Plain similarity of the vector at `i` to `query`, given `base`, the
    /// average's similarity to it.
    fn raw_score(&self, i: usize, query: &[f32], base: f32) -> f32 {
        self.norm[i] * self.centered_score(i, query) + base
    }

    fn top(&self, k: usize, exclude: Option<i64>, score: impl Fn(usize) -> f32) -> Vec<(i64, f32)> {
        self.top_matching(k, |id| Some(id) != exclude, score)
    }

    fn top_matching(
        &self,
        k: usize,
        allowed: impl Fn(i64) -> bool,
        score: impl Fn(usize) -> f32,
    ) -> Vec<(i64, f32)> {
        let mut all: Vec<(i64, f32)> = (0..self.len())
            .filter(|&i| self.norm[i] > 0.0 && allowed(self.ids[i]))
            .map(|i| (self.ids[i], score(i)))
            .collect();
        let k = k.min(all.len());
        if k == 0 {
            return Vec::new();
        }
        all.select_nth_unstable_by(k - 1, |a, b| b.1.total_cmp(&a.1));
        all.truncate(k);
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        all
    }

    /// The centered unit vector at `id`, unpacked, or `None` when the
    /// sample has no vector or an empty one.
    fn unit(&self, id: i64) -> Option<Vec<f32>> {
        let &i = self.pos.get(&id)?;
        if self.norm[i] == 0.0 {
            return None;
        }
        Some(
            self.codes[i * self.dim..(i + 1) * self.dim]
                .iter()
                .map(|c| f32::from(*c) * self.scale[i])
                .collect(),
        )
    }

    /// Pairs of different samples that sound almost the same (centered
    /// similarity at or above `threshold`), for finding duplicates that were
    /// re-exported or renamed. Each pair appears once.
    pub fn near_duplicates(&self, threshold: f32, max_pairs: usize) -> Vec<(i64, i64, f32)> {
        let mut out = Vec::new();
        for i in 0..self.len() {
            let Some(a) = self.unit(self.ids[i]) else {
                continue;
            };
            for j in i + 1..self.len() {
                if self.norm[j] == 0.0 {
                    continue;
                }
                let s = self.centered_score(j, &a);
                if s >= threshold {
                    out.push((self.ids[i], self.ids[j], s));
                    if out.len() >= max_pairs {
                        return out;
                    }
                }
            }
        }
        out
    }
}

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// A guess for one sample.
#[derive(Debug, Clone, PartialEq)]
pub struct Guess {
    pub id: i64,
    pub label: String,
    /// Share of the neighbours' vote, 0 to 1.
    pub confidence: f32,
}

/// Settings for [`classify`].
#[derive(Debug, Clone, Copy)]
pub struct ClassifyOptions {
    /// How many labelled neighbours vote.
    pub k: usize,
    /// At most this many examples per label are used, so a huge folder of
    /// kicks doesn't drown everything else (and the work stays quick).
    pub max_per_label: usize,
    /// Labels with fewer examples than this are left out.
    pub min_per_label: usize,
    /// Guesses below this are dropped.
    pub min_confidence: f32,
}

impl Default for ClassifyOptions {
    fn default() -> Self {
        Self {
            k: 15,
            max_per_label: 400,
            min_per_label: 3,
            min_confidence: 0.45,
        }
    }
}

/// Guesses a label for every sample in `targets` from the labelled samples in
/// `known` (id, label), using neighbours in `index`. Samples without a vector
/// are skipped.
pub fn classify(
    index: &VectorIndex,
    known: &[(i64, String)],
    targets: &[i64],
    opts: ClassifyOptions,
) -> Vec<Guess> {
    // Pick up to max_per_label examples per label, spread evenly through the
    // list so they don't all come from one folder.
    let mut by_label: HashMap<&str, Vec<i64>> = HashMap::new();
    for (id, label) in known {
        if index.unit(*id).is_some() {
            by_label.entry(label.as_str()).or_default().push(*id);
        }
    }
    let mut ex_ids = Vec::new();
    let mut ex_labels: Vec<&str> = Vec::new();
    for (label, ids) in &by_label {
        if ids.len() < opts.min_per_label {
            continue;
        }
        let step = (ids.len() as f32 / opts.max_per_label as f32).max(1.0);
        let mut x = 0.0;
        while (x as usize) < ids.len() {
            ex_ids.push(ids[x as usize]);
            ex_labels.push(label);
            x += step;
        }
    }
    if ex_ids.is_empty() {
        return Vec::new();
    }
    let examples: Vec<Vec<f32>> = ex_ids
        .iter()
        .map(|id| index.unit(*id).expect("checked above"))
        .collect();
    // Bigger labels get more neighbours by chance; weigh each vote by how rare
    // its label is among the examples.
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for l in &ex_labels {
        *counts.entry(l).or_default() += 1;
    }
    let total = ex_labels.len() as f32;
    let classes = counts.len() as f32;

    let mut out = Vec::new();
    let mut sims: Vec<(f32, usize)> = Vec::with_capacity(examples.len());
    for &id in targets {
        // Files that couldn't be read have an empty vector, and none here.
        let Some(v) = index.unit(id) else { continue };
        sims.clear();
        for (i, e) in examples.iter().enumerate() {
            if ex_ids[i] != id {
                sims.push((dot(&v, e), i));
            }
        }
        let k = opts.k.min(sims.len());
        if k == 0 {
            continue;
        }
        sims.select_nth_unstable_by(k - 1, |a, b| b.0.total_cmp(&a.0));
        let mut votes: HashMap<&str, f32> = HashMap::new();
        let mut sum = 0.0;
        for &(s, i) in &sims[..k] {
            let label = ex_labels[i];
            let prior = counts[label] as f32 / total;
            // Closer neighbours count more.
            let w = ((s - 1.0) * 6.0).exp() / (prior * classes);
            *votes.entry(label).or_default() += w;
            sum += w;
        }
        let Some((label, w)) = votes.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
            continue;
        };
        let confidence = if sum > 0.0 { w / sum } else { 0.0 };
        if confidence >= opts.min_confidence {
            out.push(Guess {
                id,
                label: label.to_string(),
                confidence,
            });
        }
    }
    out
}

/// Ranks samples against text vectors for labels (zero-shot), for when the
/// library has no labelled examples of a label yet. `labels` pairs each label
/// with the unit vector of a phrase describing it.
pub fn zero_shot(
    index: &VectorIndex,
    labels: &[(String, Vec<f32>)],
    targets: &[i64],
) -> Vec<Guess> {
    let mut out = Vec::new();
    let bases: Vec<f32> = labels.iter().map(|(_, t)| dot(&index.mean, t)).collect();
    for &id in targets {
        let Some(&i) = index.pos.get(&id) else {
            continue;
        };
        if index.norm[i] == 0.0 {
            continue;
        }
        let scores: Vec<f32> = labels
            .iter()
            .zip(&bases)
            .map(|((_, t), b)| index.raw_score(i, t, *b) * 100.0)
            .collect();
        let max = scores.iter().copied().fold(f32::MIN, f32::max);
        let exps: Vec<f32> = scores.iter().map(|s| (s - max).exp()).collect();
        let sum: f32 = exps.iter().sum();
        if let Some((i, e)) = exps.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)) {
            out.push(Guess {
                id,
                label: labels[i].0.clone(),
                confidence: e / sum,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(v: &[f32]) -> Vec<f32> {
        let n = dot(v, v).sqrt();
        v.iter().map(|x| x / n).collect()
    }

    fn index() -> VectorIndex {
        // Two clusters: "kicks" near x, "hats" near y.
        let vecs = [
            (1, [1.0, 0.1, 0.0]),
            (2, [0.95, 0.15, 0.05]),
            (3, [0.9, 0.0, 0.1]),
            (4, [0.97, 0.05, 0.0]),
            (5, [0.1, 1.0, 0.0]),
            (6, [0.0, 0.9, 0.1]),
            (7, [0.15, 0.95, 0.05]),
            (8, [0.05, 0.97, 0.0]),
        ];
        let mut ix = VectorIndex::new(3, vec![], vec![]);
        for (id, v) in vecs {
            ix.insert(id, &unit(&v));
        }
        ix
    }

    #[test]
    fn nearest_matching_ranks_eligible_samples_instead_of_filtering_global_top() {
        let index = VectorIndex::new(2, vec![1, 2, 3], vec![1.0, 0.0, 0.8, 0.2, 0.0, 1.0]);
        let q = [1.0, 0.0];
        for raw in [false, true] {
            let unrestricted = index.nearest_matching(&q, 1, |_| true, raw);
            assert_ne!(unrestricted[0].0, 3);
            let filtered = index.nearest_matching(&q, 1, |id| id == 3, raw);
            assert_eq!(filtered[0].0, 3);
        }
    }

    #[test]
    fn nearest_and_duplicates() {
        let ix = index();
        let n = ix.nearest(&ix.vector(1).unwrap(), 3, Some(1));
        assert_eq!(n.len(), 3);
        assert!(n.iter().all(|(id, _)| *id <= 4));
        assert!(n[0].1 >= n[1].1 && n[1].1 >= n[2].1);
        let dups = ix.near_duplicates(0.9, 10);
        assert!(!dups.is_empty());
        assert!(dups.iter().all(|(a, b, _)| (*a <= 4) == (*b <= 4)));
    }

    /// Vectors crowded in one direction, as CLAP's are: plain similarity
    /// says everything matches, centered similarity tells them apart.
    #[test]
    fn centering_spreads_crowded_vectors() {
        let mut ix = VectorIndex::new(4, vec![], vec![]);
        let crowd = |x: f32, y: f32| unit(&[10.0, x, y, 0.1]);
        let vecs = [
            (1, crowd(1.0, 0.0)),
            (2, crowd(0.9, 0.1)),
            (3, crowd(1.0, 0.1)),
            (4, crowd(0.0, 1.0)),
            (5, crowd(0.1, 0.9)),
            (6, crowd(0.1, 1.0)),
            (7, crowd(0.5, 0.5)),
            (8, crowd(0.95, 0.0)),
            (9, crowd(0.0, 0.95)),
        ];
        for (id, v) in &vecs {
            ix.insert(*id, v);
        }
        // Plain similarity of opposite ends is still very high.
        assert!(dot(&vecs[0].1, &vecs[3].1) > 0.98);
        let n = ix.nearest(&vecs[0].1, 8, Some(1));
        let score = |id| n.iter().find(|(i, _)| *i == id).unwrap().1;
        assert!(score(3) > 0.8, "{n:?}");
        assert!(score(4) < 0.0, "{n:?}");
        // A vector read back is close to the one put in.
        let back = ix.vector(4).unwrap();
        assert!(dot(&back, &vecs[3].1) > 0.999);
    }

    #[test]
    fn empty_vectors_are_kept_but_never_match() {
        let mut ix = index();
        ix.insert(99, &[0.0, 0.0, 0.0]);
        assert!(ix.contains(99));
        let n = ix.nearest(&ix.vector(1).unwrap(), 20, None);
        assert!(n.iter().all(|(id, _)| *id != 99));
        assert_eq!(ix.vector(99).unwrap(), vec![0.0; 3]);
    }

    #[test]
    fn neighbours_vote() {
        let ix = index();
        let known = vec![
            (1, "kick".to_string()),
            (2, "kick".to_string()),
            (3, "kick".to_string()),
            (5, "hat".to_string()),
            (6, "hat".to_string()),
            (7, "hat".to_string()),
        ];
        let opts = ClassifyOptions {
            k: 3,
            ..Default::default()
        };
        let g = classify(&ix, &known, &[4, 8], opts);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].label, "kick");
        assert_eq!(g[1].label, "hat");
        assert!(g[0].confidence > 0.9);
        // A label with too few examples is ignored.
        let few = vec![(1, "kick".to_string())];
        assert!(classify(&ix, &few, &[4], opts).is_empty());
    }

    #[test]
    fn zero_shot_picks_the_closest_phrase() {
        let ix = index();
        let labels = vec![
            ("kick".to_string(), unit(&[1.0, 0.0, 0.0])),
            ("hat".to_string(), unit(&[0.0, 1.0, 0.0])),
        ];
        let g = zero_shot(&ix, &labels, &[4, 8]);
        assert_eq!((g[0].label.as_str(), g[1].label.as_str()), ("kick", "hat"));
    }

    #[test]
    fn deferred_inserts_wait_for_the_caller_to_center() {
        let mut index = VectorIndex::new(2, vec![], vec![]);
        for i in 0..20 {
            index.insert_deferred(i, &[1.0 + i as f32, 0.5]);
        }
        assert!(index.wants_recenter());
        assert_eq!(index.len(), 20);
        // Building again from the same vectors centers it.
        let ids = index.ids.clone();
        let data: Vec<f32> = ids.iter().flat_map(|&i| index.vector(i).unwrap()).collect();
        let rebuilt = VectorIndex::new(2, ids, data);
        assert!(!rebuilt.wants_recenter());
    }
}
