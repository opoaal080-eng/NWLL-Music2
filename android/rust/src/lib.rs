use nightwell_core::{top_k, NWSearchRank};

mod bridge;

// Lowest bit denotes ownership. All other bits hold the Java relevance score.
fn rank(keys: &[i32], limit: i32) -> Vec<i32> {
    if limit <= 0 {
        return Vec::new();
    }
    let mut rows: Vec<_> = keys
        .iter()
        .enumerate()
        .filter(|(_, key)| **key >= 2)
        .map(|(index, &key)| NWSearchRank {
            score: (key >> 1) as i64,
            provider: 0,
            owned: (key & 1) as u64,
            offset: index as u64,
        })
        .collect();
    let n = top_k(&mut rows, limit as usize);
    rows[..n].iter().map(|r| r.offset as i32).collect()
}

// SplitMix64 for repeatable playback tests. One random seed per queue.
struct ShuffleRng(u64);
impl ShuffleRng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
}

fn shuffle(artists: &[i32], current: i32, seed: i64) -> Vec<i32> {
    let n = artists.len();
    let mut order: Vec<_> = (0..n as i32).collect();
    if n < 2 {
        return order;
    }
    let mut rng = ShuffleRng(seed as u64);
    order.swap(0, (current.max(0) as usize).min(n - 1));
    for i in (2..n).rev() {
        order.swap(i, 1 + (rng.next() % i as u64) as usize);
    }
    // Same lookahead and recent-artist penalties as QueueShufflePlanner.
    for i in 1..n {
        let recent = &order[i.saturating_sub(5)..i];
        let last = artists[order[i - 1] as usize];
        let mut best = i;
        let mut high = i64::MIN;
        for (j, &idx) in order.iter().enumerate().skip(i).take(24) {
            let artist = artists[idx as usize];
            let mut score = (rng.next() % 2_000_000) as i64;
            if artist != 0 {
                if artist == last {
                    score -= 4_000_000;
                }
                if recent.iter().any(|&p| artists[p as usize] == artist) {
                    score -= 1_600_000;
                }
            }
            if score > high {
                high = score;
                best = j;
            }
        }
        order.swap(i, best);
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranking_filters_and_resolves_ties_before_truncation() {
        assert_eq!(rank(&[0, 1, 6, 7, 7, 12, 3], 3), [5, 3, 4]);
        assert!(rank(&[10], -1).is_empty());
        assert!(rank(&[], 3).is_empty());
    }
    #[test]
    fn preserves_every_index_and_clamps_position() {
        for n in [0, 1, 2, 24, 25, 300] {
            for current in [-20, 0, 14, i32::MAX] {
                let ids: Vec<_> = (0..n).map(|i| i % 8).collect();
                let mut result = shuffle(&ids, current, -1);
                if n > 0 {
                    assert_eq!(result[0], current.clamp(0, n - 1));
                }
                result.sort_unstable();
                assert_eq!(result, (0..n).collect::<Vec<_>>());
            }
        }
    }
}
