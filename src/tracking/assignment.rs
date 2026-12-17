//! Bounded assignment between previous tracks and current regions.
//!
//! Hungarian algorithm (Kuhn-Munkres with potentials) on the cost matrix padded
//! to a square with a gate cost. A real-real pair is only reported when its cost
//! is strictly below the gate, so leaving a row or column unmatched is always
//! allowed. The solver is `O(n^3)` in `n = rows + cols`, which is why the
//! caller's caps are real limits and not decoration.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct AssignmentResult {
    pub matches: Vec<(usize, usize)>,
    pub unmatched_rows: Vec<usize>,
    pub unmatched_cols: Vec<usize>,
    /// Real-real pairs whose cost reached the gate and were therefore refused.
    pub gated_out: usize,
    pub rows_used: usize,
    pub cols_used: usize,
    pub rows_truncated: usize,
    pub cols_truncated: usize,
    pub cost_total: f64,
}

/// Solve a rectangular assignment. `cost[i][j]` is the cost of matching row `i`
/// to column `j`; pairs at or above `gate` are treated as forbidden.
pub fn solve(cost: &[Vec<f64>], gate: f64, max_dim: usize) -> AssignmentResult {
    let rows_full = cost.len();
    let cols_full = cost.first().map(|r| r.len()).unwrap_or(0);
    let rows = rows_full.min(max_dim);
    let cols = cols_full.min(max_dim);
    if rows == 0 || cols == 0 {
        return AssignmentResult {
            matches: Vec::new(),
            unmatched_rows: (0..rows).collect(),
            unmatched_cols: (0..cols).collect(),
            gated_out: 0,
            rows_used: rows,
            cols_used: cols,
            rows_truncated: rows_full.saturating_sub(rows),
            cols_truncated: cols_full.saturating_sub(cols),
            cost_total: 0.0,
        };
    }
    let n = rows + cols;
    let mut a = vec![vec![0.0f64; n]; n];
    for i in 0..n {
        for j in 0..n {
            a[i][j] = if i < rows && j < cols {
                cost[i][j]
            } else if i < rows || j < cols {
                gate
            } else {
                0.0
            };
        }
    }

    const INF: f64 = f64::INFINITY;
    let mut u = vec![0.0f64; n + 1];
    let mut v = vec![0.0f64; n + 1];
    let mut p = vec![0usize; n + 1];
    let mut way = vec![0usize; n + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0usize;
        let mut minv = vec![INF; n + 1];
        let mut used = vec![false; n + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = INF;
            let mut j1 = 0usize;
            for j in 1..=n {
                if !used[j] {
                    let cur = a[i0 - 1][j - 1] - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=n {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }

    let mut matches = Vec::new();
    let mut gated_out = 0usize;
    let mut row_taken = vec![false; rows];
    let mut col_taken = vec![false; cols];
    for j in 1..=n {
        if p[j] == 0 {
            continue;
        }
        let i = p[j] - 1;
        if i < rows && j - 1 < cols {
            if cost[i][j - 1] < gate {
                matches.push((i, j - 1));
                row_taken[i] = true;
                col_taken[j - 1] = true;
            } else {
                gated_out += 1;
            }
        }
    }
    matches.sort_unstable();
    let unmatched_rows: Vec<usize> = (0..rows).filter(|i| !row_taken[*i]).collect();
    let unmatched_cols: Vec<usize> = (0..cols).filter(|j| !col_taken[*j]).collect();
    let cost_total = matches.iter().map(|(i, j)| cost[*i][*j]).sum();

    AssignmentResult {
        matches,
        unmatched_rows,
        unmatched_cols,
        gated_out,
        rows_used: rows,
        cols_used: cols,
        rows_truncated: rows_full.saturating_sub(rows),
        cols_truncated: cols_full.saturating_sub(cols),
        cost_total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_cost_matrix_matches_diagonal() {
        let cost = vec![
            vec![0.1, 0.9, 0.9],
            vec![0.9, 0.1, 0.9],
            vec![0.9, 0.9, 0.1],
        ];
        let r = solve(&cost, 0.5, 100);
        assert_eq!(r.matches, vec![(0, 0), (1, 1), (2, 2)]);
        assert!(r.unmatched_rows.is_empty());
    }

    #[test]
    fn crossing_costs_are_resolved_optimally() {
        // Greedy row-order would take (0,1) then be stuck.
        let cost = vec![vec![0.4, 0.1], vec![0.2, 0.9]];
        let r = solve(&cost, 0.5, 100);
        assert_eq!(r.matches, vec![(0, 1), (1, 0)]);
        assert!((r.cost_total - 0.3).abs() < 1e-12);
    }

    #[test]
    fn gate_leaves_pairs_unmatched() {
        let cost = vec![vec![0.9, 0.95], vec![0.99, 0.99]];
        let r = solve(&cost, 0.85, 100);
        assert!(r.matches.is_empty());
        assert_eq!(r.unmatched_rows.len(), 2);
        assert_eq!(r.unmatched_cols.len(), 2);
        assert_eq!(r.gated_out, 2);
    }

    #[test]
    fn unequal_sizes_are_handled() {
        let cost = vec![vec![0.1, 0.2, 0.3]];
        let r = solve(&cost, 0.5, 100);
        assert_eq!(r.matches, vec![(0, 0)]);
        assert_eq!(r.unmatched_cols, vec![1, 2]);
    }

    #[test]
    fn truncation_is_reported() {
        let cost = vec![vec![0.1, 0.2]; 5];
        let r = solve(&cost, 0.5, 2);
        assert_eq!(r.rows_used, 2);
        assert_eq!(r.rows_truncated, 3);
    }

    #[test]
    fn empty_input_is_safe() {
        let r = solve(&[], 0.5, 10);
        assert!(r.matches.is_empty());
    }
}
