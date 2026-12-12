mod queue_state;
mod recovery;
mod wire;
mod download_registry;
mod library;
mod offline_files;
mod together;
mod account;
mod transfer_index;
mod runtime;
mod player_logic;
mod analysis;
mod palette;
mod session;
mod nwz;
mod network;
mod text;
mod lyrics;
mod history;
mod neural;
mod neural_weights;
mod rhythm;
#[cfg(any(target_os = "ios", target_os = "macos"))]
mod cache;
mod dsp;
mod logic;
mod audio;
use std::cmp::Ordering;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NWSearchRank {
    pub score: i64,
    pub provider: i64,
    pub owned: u64,
    pub offset: u64,
}

fn compare(a: &NWSearchRank, b: &NWSearchRank) -> Ordering {
    b.score.cmp(&a.score)
        .then_with(|| a.provider.cmp(&b.provider))
        .then_with(|| (b.owned != 0).cmp(&(a.owned != 0)))
        .then_with(|| a.offset.cmp(&b.offset))
}

pub fn top_k(rows: &mut [NWSearchRank], limit: usize) -> usize {
    let count = limit.min(rows.len());
    if count == 0 {
        return 0;
    }
    if count < rows.len() {
        rows.select_nth_unstable_by(count, compare);
    }
    rows[..count].sort_unstable_by(compare);
    count
}

#[no_mangle]
pub extern "C" fn nw_core_abi_version() -> u32 {
    1
}

/// # Safety
/// For a nonzero count and limit, rows must be a valid, aligned, uniquely
/// borrowed mutable array of count NWSearchRank values. No pointer is retained.
#[no_mangle]
pub unsafe extern "C" fn nw_search_top_k(
    rows: *mut NWSearchRank,
    count: usize,
    limit: usize,
) -> usize {
    if rows.is_null() || count == 0 || limit == 0
        || count > (isize::MAX as usize) / std::mem::size_of::<NWSearchRank>()
        || (rows as usize) % std::mem::align_of::<NWSearchRank>() != 0 {
        return 0;
    }
    let rows = unsafe { std::slice::from_raw_parts_mut(rows, count) };
    top_k(rows, limit)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(score: i64, provider: i64, owned: u64, offset: u64) -> NWSearchRank {
        NWSearchRank { score, provider, owned, offset }
    }

    #[test]
    fn exact_order_and_tie_breaks() {
        let mut rows = [
            row(10, i64::MAX, 1, 0), row(10, 0, 0, 1),
            row(10, 0, 1, 2), row(11, i64::MAX, 0, 3),
            row(10, 0, 1, 4), row(9, 0, 1, 5),
        ];
        assert_eq!(top_k(&mut rows, 4), 4);
        assert_eq!(rows[..4].iter().map(|r| r.offset).collect::<Vec<_>>(), vec![3,2,4,1]);
    }

    #[test]
    fn selection_matches_full_reference_sort() {
        let original: Vec<_> = (0..20_000)
            .map(|i| row((i*37%101) as i64, (i*13%17) as i64, i%3, i))
            .collect();
        let mut expected = original.clone();
        expected.sort_by(compare);
        for k in [0,1,7,140,19_999,20_000,20_001] {
            let mut rows = original.clone();
            let count = top_k(&mut rows, k);
            assert_eq!(count, k.min(original.len()));
            assert_eq!(&rows[..count], &expected[..count]);
        }
    }

    #[test]
    fn empty_and_ffi_bounds() {
        assert_eq!(nw_core_abi_version(), 1);
        assert_eq!(top_k(&mut [], 100), 0);
        assert_eq!(unsafe { nw_search_top_k(std::ptr::null_mut(), 10, 3) }, 0);
        let mut rows = [row(3, -1, 0, 0), row(5, 0, 1, 1)];
        assert_eq!(unsafe { nw_search_top_k(rows.as_mut_ptr(), rows.len(), 1) }, 1);
        assert_eq!(rows[0].offset, 1);
    }
}
