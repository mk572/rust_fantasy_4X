//! Score comparison that cannot panic on NaN.

use std::cmp::Ordering;

pub trait Rank {
    fn rank_cmp(&self, other: &Self) -> Ordering;
}

impl Rank for f32 {
    #[track_caller]
    fn rank_cmp(&self, other: &Self) -> Ordering {
        debug_assert!(
            self.is_finite() && other.is_finite(),
            "a score that is not finite: {self} against {other}"
        );
        self.total_cmp(other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_scores_are_ordered_as_numbers() {
        assert_eq!(1.0f32.rank_cmp(&2.0), Ordering::Less);
        assert_eq!(2.0f32.rank_cmp(&2.0), Ordering::Equal);
        assert_eq!((-0.5f32).rank_cmp(&-1.0), Ordering::Greater);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "not finite")]
    fn a_nan_is_found_where_it_is_ranked() {
        let _ = f32::NAN.rank_cmp(&1.0);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "not finite")]
    fn an_infinity_is_found_where_it_is_ranked() {
        let _ = 1.0f32.rank_cmp(&f32::INFINITY);
    }
}
