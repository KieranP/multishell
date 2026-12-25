const COUNT_VARIABLE: &str = "RANDOM_SEEDS";

/// `usual`, or as many from 0 up as `RANDOM_SEEDS` asks for, to look for a
/// failure the usual ones never reach.
pub fn random_seeds(usual: &[u64]) -> Vec<u64> {
    match std::env::var(COUNT_VARIABLE) {
        Ok(count) => (0..count.parse().expect("RANDOM_SEEDS is a count")).collect(),
        Err(_) => usual.to_vec(),
    }
}
