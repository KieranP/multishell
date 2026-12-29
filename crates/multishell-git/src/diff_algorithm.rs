//! How a diff is told which algorithm to match lines by.

use multishell_core::model::settings::DiffAlgorithm;

pub(crate) fn algorithm_option(algorithm: DiffAlgorithm) -> String {
    format!("--diff-algorithm={}", algorithm.git_name())
}
