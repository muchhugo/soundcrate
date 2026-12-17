//! Similar sounds and automatic labels, both from CLAP vectors.
//!
//! Every sample's vector is kept in memory as one flat array. Finding the
//! sounds closest to one is a dot product with each, which takes a few
//! milliseconds even for tens of thousands of samples.
//!
//! Labels for badly named files come from their neighbours: the classifier
//! looks at the closest samples whose instrument (or genre) is known from a
//! clear name or a user correction, and lets them vote. So it learns from the
//! user's own library, and every correction makes the next guesses better.

use std::collections::HashMap;

/// Vectors for many samples, all of the same length and unit length.
#[derive(Debug, Clone, Default)]
pub struct VectorIndex {
    pub dim: usize,
    pub ids: Vec<i64>,
    pub data: Vec<f32>,
    pos: HashMap<i64, usize>,
}

impl VectorIndex {
    pub fn new(dim: usize, ids: Vec<i64>, data: Vec<f32>) -> Self {
        assert_eq!(ids.len() * dim, data.len(), "one vector per id");
        let pos = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        Self {
            dim,
            ids,
            data,
            pos,
        }
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn get(&self, id: i64) -> Option<&[f32]> {
        self.pos
            .get(&id)
            .map(|&i| &self.data[i * self.dim..(i + 1) * self.dim])
    }

    pub fn insert(&mut self, id: i64, v: &[f32]) {
        assert_eq!(v.len(), self.dim);
        if let Some(&i) = self.pos.get(&id) {
            self.data[i * self.dim..(i + 1) * self.dim].copy_from_slice(v);
        } else {
            self.pos.insert(id, self.ids.len());
            self.ids.push(id);
            self.data.extend_from_slice(v);
        }
    }

    /// Similarity of `query` to every stored vector, in index order.
    pub fn scores(&self, query: &[f32]) -> Vec<f32> {
        self.data
            .chunks(self.dim.max(1))
            .map(|v| dot(v, query))
            .collect()
    }

    /// The `k` closest samples to `query`, most similar first, leaving out
    /// `exclude` (usually the sample itself).
    pub fn nearest(&self, query: &[f32], k: usize, exclude: Option<i64>) -> Vec<(i64, f32)> {
        let mut all: Vec<(i64, f32)> = self
            .ids
            .iter()
            .zip(self.scores(query))
            .filter(|(id, _)| Some(**id) != exclude)
            .map(|(id, s)| (*id, s))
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

    /// Pairs of different samples that sound almost the same (similarity at
    /// or above `threshold`), for finding duplicates that were re-exported or
    /// renamed. Each pair appears once.
    pub fn near_duplicates(&self, threshold: f32, max_pairs: usize) -> Vec<(i64, i64, f32)> {
        let mut out = Vec::new();
        for i in 0..self.len() {
            let a = &self.data[i * self.dim..(i + 1) * self.dim];
            for j in i + 1..self.len() {
                let s = dot(a, &self.data[j * self.dim..(j + 1) * self.dim]);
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
        if index.get(*id).is_some() {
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
    let examples: Vec<&[f32]> = ex_ids.iter().map(|id| index.get(*id).unwrap()).collect();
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
        let Some(v) = index.get(id) else { continue };
        // Files that couldn't be read have an empty vector.
        if dot(v, v) < 0.5 {
            continue;
        }
        sims.clear();
        for (i, e) in examples.iter().enumerate() {
            if ex_ids[i] != id {
                sims.push((dot(v, e), i));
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
            // Closer neighbours count more; similarities sit in a narrow band,
            // so sharpen them.
            let w = ((s - 1.0) * 20.0).exp() / (prior * classes);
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
    for &id in targets {
        let Some(v) = index.get(id) else { continue };
        let scores: Vec<f32> = labels.iter().map(|(_, t)| dot(v, t) * 100.0).collect();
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
    fn nearest_and_duplicates() {
        let ix = index();
        let n = ix.nearest(ix.get(1).unwrap(), 3, Some(1));
        assert_eq!(n.len(), 3);
        assert!(n.iter().all(|(id, _)| *id <= 4));
        assert!(n[0].1 >= n[1].1 && n[1].1 >= n[2].1);
        let dups = ix.near_duplicates(0.995, 10);
        assert!(dups.iter().all(|(a, b, _)| (*a <= 4) == (*b <= 4)));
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
}
