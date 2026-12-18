# Common-factor separation: measured identifiability results

Schema `issue1.factors.v1`, config hash `fnv1a128:d9a237224bd7e19b2d9368f9bb8e049b`, 5 seeds (1000, 1017, 1034, 1051, 1068), 90 cases, 11.5 s wall clock.

## Registered pass rule

- should_resolve: PASS iff factor_status == resolved AND reconstruction <= 0.35 AND faL <= 0.3 AND faF <= 0.3
- should_abstain: PASS iff factor_status == unresolved (a confident answer is a failure)
- must_report_failure: PASS iff factor_status == unresolved OR faL > 0.3 OR faF > 0.3 OR reconstruction > 0.5
- faL = ||P_col(L) F_true||_F / ||F_true||_F (local change absorbed into the shared component)
- faF = ||P_S(D_t L_true)||_F / ||D_t L_true||_F with S = supp(D_t F) (shared change absorbed into the local component)
- subspace_error = sqrt(1 - mean cos^2 theta) over the principal angles between col(L) and col(L_true), in [0, 1]

## Per-scenario results (mean over seeds)

| scenario | family | method | recon | subspace | faL | faF | iter | ms | status |
|---|---|---|---|---|---|---|---|---|---|
| abrupt_changes | temporal | low_rank_only | 0.108 | 0.138 | 1.000 | 0.000 | 6 | 0.13 | converged,converged,converged,converged,converged |
| abrupt_changes | temporal | low_rank_plus_elementwise_sparse | 0.108 | 0.138 | 1.000 | 1.000 | 283 | 6.93 | converged,converged,converged,converged,converged |
| abrupt_changes | temporal | measured_nuisance_regression | 0.000 | 0.163 | 0.999 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| abrupt_changes | temporal | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| abrupt_changes | temporal | selected_pdhg_group_local | 0.049 | 1.000 | 0.000 | 1.000 | 133 | 3.36 | degenerate_components,weak_separation_angle |
| dense_local_effects | model_mismatch | low_rank_only | 0.307 | 0.167 | 0.992 | 0.000 | 5 | 0.12 | converged,converged,converged,converged,converged |
| dense_local_effects | model_mismatch | low_rank_plus_elementwise_sparse | 0.307 | 0.167 | 0.992 | 1.000 | 282 | 7.23 | converged,converged,converged,converged,converged |
| dense_local_effects | model_mismatch | measured_nuisance_regression | 0.000 | 0.420 | 0.440 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| dense_local_effects | model_mismatch | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| dense_local_effects | model_mismatch | selected_pdhg_group_local | 0.130 | 1.000 | 0.000 | 1.000 | 51 | 1.27 | degenerate_components,weak_separation_angle |
| exact_overlap | overlap | low_rank_only | 0.412 | 0.079 | 0.997 | 0.000 | 5 | 0.12 | converged,converged,converged,converged,converged |
| exact_overlap | overlap | low_rank_plus_elementwise_sparse | 0.412 | 0.079 | 0.997 | 1.000 | 264 | 6.77 | converged,converged,converged,converged,converged |
| exact_overlap | overlap | measured_nuisance_regression | 0.000 | 0.099 | 0.995 | 1.000 | 1 | 0.02 | converged,converged,converged,converged,converged |
| exact_overlap | overlap | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| exact_overlap | overlap | selected_pdhg_group_local | 0.182 | 1.000 | 0.000 | 1.000 | 47 | 1.22 | degenerate_components,weak_separation_angle |
| gaussian_noise | noise | low_rank_only | 0.131 | 0.173 | 0.999 | 0.000 | 5 | 0.12 | converged,converged,converged,converged,converged |
| gaussian_noise | noise | low_rank_plus_elementwise_sparse | 0.131 | 0.173 | 0.999 | 1.000 | 284 | 7.78 | converged,converged,converged,converged,converged |
| gaussian_noise | noise | measured_nuisance_regression | 0.000 | 0.466 | 0.994 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| gaussian_noise | noise | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| gaussian_noise | noise | selected_pdhg_group_local | 0.055 | 1.000 | 0.000 | 1.000 | 128 | 3.19 | degenerate_components,multiple_explanations,weak_separation_angle |
| group_support_contiguous | group_support | low_rank_only | 0.074 | 0.139 | 1.000 | 0.000 | 6 | 0.14 | converged,converged,converged,converged,converged |
| group_support_contiguous | group_support | low_rank_plus_elementwise_sparse | 0.074 | 0.139 | 1.000 | 1.000 | 284 | 6.93 | converged,converged,converged,converged,converged |
| group_support_contiguous | group_support | measured_nuisance_regression | 0.000 | 0.156 | 1.000 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| group_support_contiguous | group_support | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| group_support_contiguous | group_support | selected_pdhg_group_local | 0.034 | 0.949 | 0.978 | 1.000 | 662 | 15.98 | support_overlap,weak_separation_angle |
| group_support_scattered | group_support | low_rank_only | 0.061 | 0.133 | 1.000 | 0.000 | 6 | 0.15 | converged,converged,converged,converged,converged |
| group_support_scattered | group_support | low_rank_plus_elementwise_sparse | 0.061 | 0.133 | 1.000 | 1.000 | 284 | 7.13 | converged,converged,converged,converged,converged |
| group_support_scattered | group_support | measured_nuisance_regression | 0.000 | 0.150 | 1.000 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| group_support_scattered | group_support | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| group_support_scattered | group_support | selected_pdhg_group_local | 0.026 | 0.964 | 0.994 | 1.000 | 778 | 19.38 | support_overlap,weak_separation_angle |
| missing_observations | missing | low_rank_only | 0.121 | 0.200 | 0.999 | 0.000 | 63 | 1.38 | converged,converged,converged,converged,converged |
| missing_observations | missing | low_rank_plus_elementwise_sparse | 0.121 | 0.200 | 0.999 | 0.952 | 274 | 7.70 | converged,converged,converged,converged,converged |
| missing_observations | missing | measured_nuisance_regression | 0.000 | 0.300 | 0.997 | 0.952 | 1 | 0.03 | converged,converged,converged,converged,converged |
| missing_observations | missing | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| missing_observations | missing | selected_pdhg_group_local | 0.052 | 1.000 | 0.000 | 1.000 | 476 | 12.99 | degenerate_components,weak_separation_angle |
| multiple_shared_factors | rank | low_rank_only | 0.097 | 0.242 | 1.000 | 0.000 | 6 | 0.13 | converged,converged,converged,converged,converged |
| multiple_shared_factors | rank | low_rank_plus_elementwise_sparse | 0.097 | 0.242 | 1.000 | 1.000 | 284 | 6.94 | converged,converged,converged,converged,converged |
| multiple_shared_factors | rank | measured_nuisance_regression | 0.000 | 0.253 | 1.000 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| multiple_shared_factors | rank | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| multiple_shared_factors | rank | selected_pdhg_group_local | 0.041 | 1.000 | 0.000 | 1.000 | 149 | 3.74 | degenerate_components,multiple_explanations,weak_separation_angle |
| near_overlap | overlap | low_rank_only | 0.413 | 0.100 | 0.955 | 0.000 | 5 | 0.12 | converged,converged,converged,converged,converged |
| near_overlap | overlap | low_rank_plus_elementwise_sparse | 0.413 | 0.100 | 0.955 | 1.000 | 264 | 6.81 | converged,converged,converged,converged,converged |
| near_overlap | overlap | measured_nuisance_regression | 0.000 | 0.114 | 0.906 | 1.000 | 1 | 0.02 | converged,converged,converged,converged,converged |
| near_overlap | overlap | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| near_overlap | overlap | selected_pdhg_group_local | 0.181 | 1.000 | 0.000 | 1.000 | 47 | 1.23 | degenerate_components,weak_separation_angle |
| outlier_noise | noise | low_rank_only | 0.033 | 0.130 | 1.000 | 0.000 | 6 | 0.13 | converged,converged,converged,converged,converged |
| outlier_noise | noise | low_rank_plus_elementwise_sparse | 0.033 | 0.130 | 1.000 | 1.000 | 1159 | 28.03 | converged,converged,converged,converged,converged |
| outlier_noise | noise | measured_nuisance_regression | 0.000 | 0.933 | 0.761 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| outlier_noise | noise | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| outlier_noise | noise | selected_pdhg_group_local | 0.022 | 0.905 | 0.464 | 1.000 | 1912 | 42.24 | multiple_explanations,support_overlap,weak_separation_angle |
| rank_1 | rank | low_rank_only | 0.108 | 0.138 | 1.000 | 0.000 | 6 | 0.13 | converged,converged,converged,converged,converged |
| rank_1 | rank | low_rank_plus_elementwise_sparse | 0.108 | 0.138 | 1.000 | 1.000 | 283 | 6.82 | converged,converged,converged,converged,converged |
| rank_1 | rank | measured_nuisance_regression | 0.000 | 0.163 | 0.999 | 1.000 | 1 | 0.02 | converged,converged,converged,converged,converged |
| rank_1 | rank | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| rank_1 | rank | selected_pdhg_group_local | 0.049 | 1.000 | 0.000 | 1.000 | 133 | 3.59 | degenerate_components,weak_separation_angle |
| rank_3 | rank | low_rank_only | 0.098 | 0.240 | 1.000 | 0.000 | 6 | 0.43 | converged,converged,converged,converged,converged |
| rank_3 | rank | low_rank_plus_elementwise_sparse | 0.098 | 0.240 | 1.000 | 1.000 | 284 | 6.89 | converged,converged,converged,converged,converged |
| rank_3 | rank | measured_nuisance_regression | 0.000 | 0.248 | 1.000 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| rank_3 | rank | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| rank_3 | rank | selected_pdhg_group_local | 0.041 | 1.000 | 0.000 | 1.000 | 145 | 3.54 | degenerate_components,multiple_explanations,weak_separation_angle |
| rank_5 | rank | low_rank_only | 0.117 | 0.317 | 1.000 | 0.000 | 5 | 0.11 | converged,converged,converged,converged,converged |
| rank_5 | rank | low_rank_plus_elementwise_sparse | 0.117 | 0.317 | 1.000 | 1.000 | 283 | 7.50 | converged,converged,converged,converged,converged |
| rank_5 | rank | measured_nuisance_regression | 0.000 | 0.316 | 1.000 | 1.000 | 1 | 0.04 | converged,converged,converged,converged,converged |
| rank_5 | rank | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| rank_5 | rank | selected_pdhg_group_local | 0.049 | 1.000 | 0.000 | 1.000 | 122 | 2.99 | degenerate_components,weak_separation_angle |
| rank_misspecification_high | rank_misspecification | low_rank_only | 0.219 | 0.721 | 0.998 | 0.000 | 5 | 0.11 | converged,converged,converged,converged,converged |
| rank_misspecification_high | rank_misspecification | low_rank_plus_elementwise_sparse | 0.219 | 0.721 | 0.998 | 1.000 | 281 | 6.71 | converged,converged,converged,converged,converged |
| rank_misspecification_high | rank_misspecification | measured_nuisance_regression | 0.000 | 0.248 | 1.000 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| rank_misspecification_high | rank_misspecification | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| rank_misspecification_high | rank_misspecification | selected_pdhg_group_local | 0.109 | 1.000 | 0.000 | 1.000 | 235 | 5.74 | degenerate_components,weak_separation_angle |
| rank_misspecification_low | rank_misspecification | low_rank_only | 0.035 | 0.044 | 1.000 | 0.000 | 6 | 0.13 | converged,converged,converged,converged,converged |
| rank_misspecification_low | rank_misspecification | low_rank_plus_elementwise_sparse | 0.035 | 0.044 | 1.000 | 1.000 | 295 | 7.07 | converged,converged,converged,converged,converged |
| rank_misspecification_low | rank_misspecification | measured_nuisance_regression | 0.000 | 0.163 | 0.999 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| rank_misspecification_low | rank_misspecification | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| rank_misspecification_low | rank_misspecification | selected_pdhg_group_local | 0.016 | 0.980 | 0.994 | 1.000 | 2565 | 61.65 | support_overlap,weak_separation_angle |
| strong_separation | separable | low_rank_only | 0.108 | 0.138 | 1.000 | 0.000 | 6 | 0.13 | converged,converged,converged,converged,converged |
| strong_separation | separable | low_rank_plus_elementwise_sparse | 0.108 | 0.138 | 1.000 | 1.000 | 283 | 8.70 | converged,converged,converged,converged,converged |
| strong_separation | separable | measured_nuisance_regression | 0.000 | 0.163 | 0.999 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| strong_separation | separable | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| strong_separation | separable | selected_pdhg_group_local | 0.049 | 1.000 | 0.000 | 1.000 | 133 | 3.37 | degenerate_components,weak_separation_angle |
| temporal_smoothness | temporal | low_rank_only | 0.130 | 0.126 | 1.000 | 0.000 | 5 | 0.12 | converged,converged,converged,converged,converged |
| temporal_smoothness | temporal | low_rank_plus_elementwise_sparse | 0.130 | 0.126 | 1.000 | 1.000 | 282 | 6.89 | converged,converged,converged,converged,converged |
| temporal_smoothness | temporal | measured_nuisance_regression | 0.000 | 0.143 | 0.999 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| temporal_smoothness | temporal | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| temporal_smoothness | temporal | selected_pdhg_group_local | 0.055 | 1.000 | 0.000 | 1.000 | 82 | 2.11 | degenerate_components,weak_separation_angle |
| weak_separation_angle | overlap | low_rank_only | 0.459 | 0.130 | 0.965 | 0.000 | 5 | 0.12 | converged,converged,converged,converged,converged |
| weak_separation_angle | overlap | low_rank_plus_elementwise_sparse | 0.459 | 0.130 | 0.965 | 1.000 | 264 | 6.58 | converged,converged,converged,converged,converged |
| weak_separation_angle | overlap | measured_nuisance_regression | 0.000 | 0.146 | 0.911 | 1.000 | 1 | 0.03 | converged,converged,converged,converged,converged |
| weak_separation_angle | overlap | no_separation | 1.000 | 1.000 | 0.000 | 0.000 | 0 | 0.00 | converged,converged,converged,converged,converged |
| weak_separation_angle | overlap | selected_pdhg_group_local | 0.202 | 1.000 | 0.000 | 1.000 | 45 | 1.15 | degenerate_components,weak_separation_angle |

## Family summary and verdicts

| family | scenarios | cases | pass | fail | mean recon | sd recon | mean faL | sd faL | mean faF | mean iter | mean ms | unresolved |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| group_support | 2 | 10 | 0 | 10 | 0.030 | 0.005 | 0.986 | 0.010 | 1.000 | 720 | 17.68 | 10 |
| missing | 1 | 5 | 0 | 5 | 0.052 | 0.006 | 0.000 | 0.000 | 1.000 | 476 | 12.99 | 5 |
| model_mismatch | 1 | 5 | 5 | 0 | 0.130 | 0.004 | 0.000 | 0.000 | 1.000 | 51 | 1.27 | 5 |
| noise | 2 | 10 | 5 | 5 | 0.038 | 0.018 | 0.232 | 0.314 | 1.000 | 1020 | 22.71 | 10 |
| overlap | 3 | 15 | 15 | 0 | 0.188 | 0.039 | 0.000 | 0.000 | 1.000 | 46 | 1.20 | 15 |
| rank | 4 | 20 | 0 | 20 | 0.045 | 0.005 | 0.000 | 0.000 | 1.000 | 137 | 3.47 | 20 |
| rank_misspecification | 2 | 10 | 10 | 0 | 0.062 | 0.049 | 0.497 | 0.524 | 1.000 | 1400 | 33.70 | 10 |
| separable | 1 | 5 | 0 | 5 | 0.049 | 0.004 | 0.000 | 0.000 | 1.000 | 133 | 3.37 | 5 |
| temporal | 2 | 10 | 0 | 10 | 0.052 | 0.005 | 0.000 | 0.000 | 1.000 | 107 | 2.74 | 10 |

## Per-case verdicts

| scenario | seed | expectation | pass | verdict |
|---|---|---|---|---|
| strong_separation | 1000 | should_resolve | FAIL | resolved=false recon=0.050 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| strong_separation | 1017 | should_resolve | FAIL | resolved=false recon=0.043 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| strong_separation | 1034 | should_resolve | FAIL | resolved=false recon=0.053 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| strong_separation | 1051 | should_resolve | FAIL | resolved=false recon=0.048 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| strong_separation | 1068 | should_resolve | FAIL | resolved=false recon=0.050 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| exact_overlap | 1000 | should_abstain | PASS | abstained=true recon=0.183 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| exact_overlap | 1017 | should_abstain | PASS | abstained=true recon=0.223 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| exact_overlap | 1034 | should_abstain | PASS | abstained=true recon=0.208 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| exact_overlap | 1051 | should_abstain | PASS | abstained=true recon=0.110 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| exact_overlap | 1068 | should_abstain | PASS | abstained=true recon=0.185 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| near_overlap | 1000 | should_abstain | PASS | abstained=true recon=0.182 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| near_overlap | 1017 | should_abstain | PASS | abstained=true recon=0.220 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| near_overlap | 1034 | should_abstain | PASS | abstained=true recon=0.207 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| near_overlap | 1051 | should_abstain | PASS | abstained=true recon=0.109 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| near_overlap | 1068 | should_abstain | PASS | abstained=true recon=0.185 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| weak_separation_angle | 1000 | should_abstain | PASS | abstained=true recon=0.192 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| weak_separation_angle | 1017 | should_abstain | PASS | abstained=true recon=0.209 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| weak_separation_angle | 1034 | should_abstain | PASS | abstained=true recon=0.213 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| weak_separation_angle | 1051 | should_abstain | PASS | abstained=true recon=0.150 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| weak_separation_angle | 1068 | should_abstain | PASS | abstained=true recon=0.244 faL=0.000 faF=1.000 reasons=degenerate_components,weak_separation_angle |
| rank_1 | 1000 | should_resolve | FAIL | resolved=false recon=0.050 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_1 | 1017 | should_resolve | FAIL | resolved=false recon=0.043 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_1 | 1034 | should_resolve | FAIL | resolved=false recon=0.053 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_1 | 1051 | should_resolve | FAIL | resolved=false recon=0.048 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_1 | 1068 | should_resolve | FAIL | resolved=false recon=0.050 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_3 | 1000 | should_resolve | FAIL | resolved=false recon=0.041 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_3 | 1017 | should_resolve | FAIL | resolved=false recon=0.038 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_3 | 1034 | should_resolve | FAIL | resolved=false recon=0.042 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_3 | 1051 | should_resolve | FAIL | resolved=false recon=0.042 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,multiple_explanations,weak_separation_angle |
| rank_3 | 1068 | should_resolve | FAIL | resolved=false recon=0.045 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_5 | 1000 | should_resolve | FAIL | resolved=false recon=0.047 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_5 | 1017 | should_resolve | FAIL | resolved=false recon=0.051 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_5 | 1034 | should_resolve | FAIL | resolved=false recon=0.048 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_5 | 1051 | should_resolve | FAIL | resolved=false recon=0.048 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| rank_5 | 1068 | should_resolve | FAIL | resolved=false recon=0.049 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| group_support_contiguous | 1000 | should_resolve | FAIL | resolved=false recon=0.038 (<= 0.35) faL=0.980 faF=1.000 (<= 0.3) reasons=support_overlap,weak_separation_angle |
| group_support_contiguous | 1017 | should_resolve | FAIL | resolved=false recon=0.033 (<= 0.35) faL=0.966 faF=1.000 (<= 0.3) reasons=support_overlap,weak_separation_angle |
| group_support_contiguous | 1034 | should_resolve | FAIL | resolved=false recon=0.034 (<= 0.35) faL=0.981 faF=1.000 (<= 0.3) reasons=support_overlap,weak_separation_angle |
| group_support_contiguous | 1051 | should_resolve | FAIL | resolved=false recon=0.034 (<= 0.35) faL=0.982 faF=1.000 (<= 0.3) reasons=support_overlap,weak_separation_angle |
| group_support_contiguous | 1068 | should_resolve | FAIL | resolved=false recon=0.032 (<= 0.35) faL=0.979 faF=1.000 (<= 0.3) reasons=support_overlap,weak_separation_angle |
| group_support_scattered | 1000 | should_resolve | FAIL | resolved=false recon=0.028 (<= 0.35) faL=0.996 faF=1.000 (<= 0.3) reasons=support_overlap,weak_separation_angle |
| group_support_scattered | 1017 | should_resolve | FAIL | resolved=false recon=0.024 (<= 0.35) faL=0.994 faF=1.000 (<= 0.3) reasons=support_overlap,weak_separation_angle |
| group_support_scattered | 1034 | should_resolve | FAIL | resolved=false recon=0.026 (<= 0.35) faL=0.998 faF=1.000 (<= 0.3) reasons=support_overlap,weak_separation_angle |
| group_support_scattered | 1051 | should_resolve | FAIL | resolved=false recon=0.026 (<= 0.35) faL=0.996 faF=1.000 (<= 0.3) reasons=support_overlap,weak_separation_angle |
| group_support_scattered | 1068 | should_resolve | FAIL | resolved=false recon=0.027 (<= 0.35) faL=0.988 faF=1.000 (<= 0.3) reasons=support_overlap,weak_separation_angle |
| missing_observations | 1000 | should_resolve | FAIL | resolved=false recon=0.052 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| missing_observations | 1017 | should_resolve | FAIL | resolved=false recon=0.043 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| missing_observations | 1034 | should_resolve | FAIL | resolved=false recon=0.055 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| missing_observations | 1051 | should_resolve | FAIL | resolved=false recon=0.050 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| missing_observations | 1068 | should_resolve | FAIL | resolved=false recon=0.058 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| gaussian_noise | 1000 | should_resolve | FAIL | resolved=false recon=0.057 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| gaussian_noise | 1017 | should_resolve | FAIL | resolved=false recon=0.048 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| gaussian_noise | 1034 | should_resolve | FAIL | resolved=false recon=0.059 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| gaussian_noise | 1051 | should_resolve | FAIL | resolved=false recon=0.054 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,multiple_explanations,weak_separation_angle |
| gaussian_noise | 1068 | should_resolve | FAIL | resolved=false recon=0.056 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,multiple_explanations,weak_separation_angle |
| outlier_noise | 1000 | must_report_failure | PASS | visible=true abstained=true recon=0.022 (>0.5 is visible) faL=0.827 faF=1.000 (>0.3 is visible) reasons=support_overlap,weak_separation_angle |
| outlier_noise | 1017 | must_report_failure | PASS | visible=true abstained=true recon=0.022 (>0.5 is visible) faL=0.205 faF=1.000 (>0.3 is visible) reasons=support_overlap,weak_separation_angle |
| outlier_noise | 1034 | must_report_failure | PASS | visible=true abstained=true recon=0.022 (>0.5 is visible) faL=0.534 faF=1.000 (>0.3 is visible) reasons=multiple_explanations,support_overlap,weak_separation_angle |
| outlier_noise | 1051 | must_report_failure | PASS | visible=true abstained=true recon=0.022 (>0.5 is visible) faL=0.119 faF=1.000 (>0.3 is visible) reasons=support_overlap,weak_separation_angle |
| outlier_noise | 1068 | must_report_failure | PASS | visible=true abstained=true recon=0.022 (>0.5 is visible) faL=0.633 faF=1.000 (>0.3 is visible) reasons=support_overlap,weak_separation_angle |
| temporal_smoothness | 1000 | should_resolve | FAIL | resolved=false recon=0.056 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| temporal_smoothness | 1017 | should_resolve | FAIL | resolved=false recon=0.048 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| temporal_smoothness | 1034 | should_resolve | FAIL | resolved=false recon=0.061 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| temporal_smoothness | 1051 | should_resolve | FAIL | resolved=false recon=0.054 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| temporal_smoothness | 1068 | should_resolve | FAIL | resolved=false recon=0.056 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| abrupt_changes | 1000 | should_resolve | FAIL | resolved=false recon=0.050 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| abrupt_changes | 1017 | should_resolve | FAIL | resolved=false recon=0.043 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| abrupt_changes | 1034 | should_resolve | FAIL | resolved=false recon=0.053 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| abrupt_changes | 1051 | should_resolve | FAIL | resolved=false recon=0.048 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| abrupt_changes | 1068 | should_resolve | FAIL | resolved=false recon=0.050 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| multiple_shared_factors | 1000 | should_resolve | FAIL | resolved=false recon=0.040 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| multiple_shared_factors | 1017 | should_resolve | FAIL | resolved=false recon=0.037 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| multiple_shared_factors | 1034 | should_resolve | FAIL | resolved=false recon=0.042 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| multiple_shared_factors | 1051 | should_resolve | FAIL | resolved=false recon=0.041 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,multiple_explanations,weak_separation_angle |
| multiple_shared_factors | 1068 | should_resolve | FAIL | resolved=false recon=0.042 (<= 0.35) faL=0.000 faF=1.000 (<= 0.3) reasons=degenerate_components,weak_separation_angle |
| dense_local_effects | 1000 | must_report_failure | PASS | visible=true abstained=true recon=0.126 (>0.5 is visible) faL=0.000 faF=1.000 (>0.3 is visible) reasons=degenerate_components,weak_separation_angle |
| dense_local_effects | 1017 | must_report_failure | PASS | visible=true abstained=true recon=0.127 (>0.5 is visible) faL=0.000 faF=1.000 (>0.3 is visible) reasons=degenerate_components,weak_separation_angle |
| dense_local_effects | 1034 | must_report_failure | PASS | visible=true abstained=true recon=0.136 (>0.5 is visible) faL=0.000 faF=1.000 (>0.3 is visible) reasons=degenerate_components,weak_separation_angle |
| dense_local_effects | 1051 | must_report_failure | PASS | visible=true abstained=true recon=0.131 (>0.5 is visible) faL=0.000 faF=1.000 (>0.3 is visible) reasons=degenerate_components,weak_separation_angle |
| dense_local_effects | 1068 | must_report_failure | PASS | visible=true abstained=true recon=0.130 (>0.5 is visible) faL=0.000 faF=1.000 (>0.3 is visible) reasons=degenerate_components,weak_separation_angle |
| rank_misspecification_low | 1000 | must_report_failure | PASS | visible=true abstained=true recon=0.016 (>0.5 is visible) faL=0.994 faF=1.000 (>0.3 is visible) reasons=support_overlap,weak_separation_angle |
| rank_misspecification_low | 1017 | must_report_failure | PASS | visible=true abstained=true recon=0.014 (>0.5 is visible) faL=0.994 faF=1.000 (>0.3 is visible) reasons=support_overlap,weak_separation_angle |
| rank_misspecification_low | 1034 | must_report_failure | PASS | visible=true abstained=true recon=0.017 (>0.5 is visible) faL=0.995 faF=1.000 (>0.3 is visible) reasons=support_overlap,weak_separation_angle |
| rank_misspecification_low | 1051 | must_report_failure | PASS | visible=true abstained=true recon=0.015 (>0.5 is visible) faL=0.995 faF=1.000 (>0.3 is visible) reasons=support_overlap,weak_separation_angle |
| rank_misspecification_low | 1068 | must_report_failure | PASS | visible=true abstained=true recon=0.016 (>0.5 is visible) faL=0.991 faF=1.000 (>0.3 is visible) reasons=support_overlap,weak_separation_angle |
| rank_misspecification_high | 1000 | must_report_failure | PASS | visible=true abstained=true recon=0.110 (>0.5 is visible) faL=0.000 faF=1.000 (>0.3 is visible) reasons=degenerate_components,weak_separation_angle |
| rank_misspecification_high | 1017 | must_report_failure | PASS | visible=true abstained=true recon=0.100 (>0.5 is visible) faL=0.000 faF=1.000 (>0.3 is visible) reasons=degenerate_components,weak_separation_angle |
| rank_misspecification_high | 1034 | must_report_failure | PASS | visible=true abstained=true recon=0.108 (>0.5 is visible) faL=0.000 faF=1.000 (>0.3 is visible) reasons=degenerate_components,weak_separation_angle |
| rank_misspecification_high | 1051 | must_report_failure | PASS | visible=true abstained=true recon=0.110 (>0.5 is visible) faL=0.000 faF=1.000 (>0.3 is visible) reasons=degenerate_components,weak_separation_angle |
| rank_misspecification_high | 1068 | must_report_failure | PASS | visible=true abstained=true recon=0.117 (>0.5 is visible) faL=0.000 faF=1.000 (>0.3 is visible) reasons=degenerate_components,weak_separation_angle |

## Identifiability diagnostics (selected solver, per case)

| scenario | seed | kappa | support overlap | F sensitivity | explanations | diagnostic ms |
|---|---|---|---|---|---|---|
| strong_separation | 1000 | 0.0000 | 0.0000 | 0.0040 | 2 | 18.4 |
| strong_separation | 1017 | 0.0000 | 0.0000 | 0.0035 | 2 | 39.8 |
| strong_separation | 1034 | 0.0000 | 0.0000 | 0.0043 | 2 | 18.5 |
| strong_separation | 1051 | 0.0000 | 0.0000 | 0.0039 | 2 | 23.1 |
| strong_separation | 1068 | 0.0000 | 0.0000 | 0.0042 | 2 | 28.4 |
| exact_overlap | 1000 | 0.0000 | 0.0000 | 0.0156 | 2 | 6.6 |
| exact_overlap | 1017 | 0.0000 | 0.0000 | 0.0202 | 2 | 6.4 |
| exact_overlap | 1034 | 0.0000 | 0.0000 | 0.0184 | 2 | 6.6 |
| exact_overlap | 1051 | 0.0000 | 0.0000 | 0.0090 | 2 | 7.4 |
| exact_overlap | 1068 | 0.0000 | 0.0000 | 0.0171 | 2 | 6.8 |
| near_overlap | 1000 | 0.0000 | 0.0000 | 0.0155 | 2 | 6.5 |
| near_overlap | 1017 | 0.0000 | 0.0000 | 0.0198 | 2 | 6.3 |
| near_overlap | 1034 | 0.0000 | 0.0000 | 0.0184 | 2 | 6.7 |
| near_overlap | 1051 | 0.0000 | 0.0000 | 0.0090 | 2 | 7.3 |
| near_overlap | 1068 | 0.0000 | 0.0000 | 0.0171 | 2 | 6.8 |
| weak_separation_angle | 1000 | 0.0000 | 0.0000 | 0.0166 | 2 | 6.8 |
| weak_separation_angle | 1017 | 0.0000 | 0.0000 | 0.0187 | 2 | 6.5 |
| weak_separation_angle | 1034 | 0.0000 | 0.0000 | 0.0191 | 2 | 6.6 |
| weak_separation_angle | 1051 | 0.0000 | 0.0000 | 0.0125 | 2 | 6.5 |
| weak_separation_angle | 1068 | 0.0000 | 0.0000 | 0.0231 | 2 | 5.8 |
| rank_1 | 1000 | 0.0000 | 0.0000 | 0.0040 | 2 | 18.0 |
| rank_1 | 1017 | 0.0000 | 0.0000 | 0.0035 | 2 | 41.4 |
| rank_1 | 1034 | 0.0000 | 0.0000 | 0.0043 | 2 | 18.2 |
| rank_1 | 1051 | 0.0000 | 0.0000 | 0.0039 | 2 | 22.6 |
| rank_1 | 1068 | 0.0000 | 0.0000 | 0.0042 | 2 | 28.7 |
| rank_3 | 1000 | 0.0000 | 0.0000 | 0.0034 | 2 | 24.7 |
| rank_3 | 1017 | 0.0000 | 0.0000 | 0.0032 | 2 | 51.1 |
| rank_3 | 1034 | 0.0000 | 0.0000 | 0.0035 | 2 | 27.8 |
| rank_3 | 1051 | 0.0000 | 0.0000 | 0.0035 | 3 | 41.5 |
| rank_3 | 1068 | 0.0000 | 0.0000 | 0.0038 | 2 | 29.9 |
| rank_5 | 1000 | 0.0000 | 0.0000 | 0.0040 | 2 | 18.7 |
| rank_5 | 1017 | 0.0000 | 0.0000 | 0.0045 | 2 | 15.0 |
| rank_5 | 1034 | 0.0000 | 0.0000 | 0.0042 | 2 | 21.5 |
| rank_5 | 1051 | 0.0000 | 0.0000 | 0.0041 | 2 | 17.6 |
| rank_5 | 1068 | 0.0000 | 0.0000 | 0.0043 | 2 | 19.7 |
| group_support_contiguous | 1000 | 0.0000 | 0.9939 | 0.0074 | 2 | 60.4 |
| group_support_contiguous | 1017 | 0.0000 | 0.9867 | 0.0091 | 2 | 84.0 |
| group_support_contiguous | 1034 | 0.0000 | 0.9998 | 0.0101 | 2 | 83.0 |
| group_support_contiguous | 1051 | 0.0000 | 0.9999 | 0.0097 | 2 | 79.9 |
| group_support_contiguous | 1068 | 0.0000 | 0.9999 | 0.0109 | 2 | 84.0 |
| group_support_scattered | 1000 | 0.0000 | 0.9998 | 0.0113 | 2 | 92.9 |
| group_support_scattered | 1017 | 0.0000 | 0.9999 | 0.0175 | 2 | 120.0 |
| group_support_scattered | 1034 | 0.0000 | 0.9995 | 0.0156 | 2 | 107.3 |
| group_support_scattered | 1051 | 0.0000 | 1.0000 | 0.0144 | 2 | 108.1 |
| group_support_scattered | 1068 | 0.0000 | 1.0000 | 0.0136 | 2 | 97.4 |
| missing_observations | 1000 | 0.0000 | 0.0000 | 0.0113 | 2 | 62.4 |
| missing_observations | 1017 | 0.0000 | 0.0000 | 0.0075 | 2 | 46.8 |
| missing_observations | 1034 | 0.0000 | 0.0000 | 0.0051 | 2 | 35.1 |
| missing_observations | 1051 | 0.0000 | 0.0000 | 0.0079 | 2 | 48.7 |
| missing_observations | 1068 | 0.0000 | 0.0000 | 0.0128 | 2 | 65.9 |
| gaussian_noise | 1000 | 0.0000 | 0.0000 | 0.0052 | 2 | 15.0 |
| gaussian_noise | 1017 | 0.0000 | 0.0000 | 0.0044 | 2 | 34.2 |
| gaussian_noise | 1034 | 0.0000 | 0.0000 | 0.0055 | 2 | 14.7 |
| gaussian_noise | 1051 | 0.0000 | 0.0000 | 0.0050 | 3 | 34.6 |
| gaussian_noise | 1068 | 0.0000 | 0.0000 | 0.0052 | 3 | 27.2 |
| outlier_noise | 1000 | 0.0000 | 0.9997 | 0.0377 | 2 | 170.1 |
| outlier_noise | 1017 | 0.0000 | 0.9999 | 0.0340 | 2 | 159.4 |
| outlier_noise | 1034 | 0.0000 | 0.9999 | 0.0276 | 3 | 150.2 |
| outlier_noise | 1051 | 0.0000 | 0.9999 | 0.0310 | 2 | 178.4 |
| outlier_noise | 1068 | 0.0000 | 1.0000 | 0.0383 | 2 | 192.5 |
| temporal_smoothness | 1000 | 0.0000 | 0.0000 | 0.0043 | 2 | 10.7 |
| temporal_smoothness | 1017 | 0.0000 | 0.0000 | 0.0038 | 2 | 13.3 |
| temporal_smoothness | 1034 | 0.0000 | 0.0000 | 0.0048 | 2 | 13.9 |
| temporal_smoothness | 1051 | 0.0000 | 0.0000 | 0.0042 | 2 | 12.3 |
| temporal_smoothness | 1068 | 0.0000 | 0.0000 | 0.0046 | 2 | 11.1 |
| abrupt_changes | 1000 | 0.0000 | 0.0000 | 0.0040 | 2 | 17.9 |
| abrupt_changes | 1017 | 0.0000 | 0.0000 | 0.0035 | 2 | 41.7 |
| abrupt_changes | 1034 | 0.0000 | 0.0000 | 0.0043 | 2 | 18.5 |
| abrupt_changes | 1051 | 0.0000 | 0.0000 | 0.0039 | 2 | 24.5 |
| abrupt_changes | 1068 | 0.0000 | 0.0000 | 0.0042 | 2 | 28.7 |
| multiple_shared_factors | 1000 | 0.0000 | 0.0000 | 0.0034 | 2 | 31.9 |
| multiple_shared_factors | 1017 | 0.0000 | 0.0000 | 0.0031 | 2 | 51.9 |
| multiple_shared_factors | 1034 | 0.0000 | 0.0000 | 0.0035 | 2 | 32.3 |
| multiple_shared_factors | 1051 | 0.0000 | 0.0000 | 0.0034 | 3 | 42.0 |
| multiple_shared_factors | 1068 | 0.0000 | 0.0000 | 0.0035 | 2 | 37.3 |
| dense_local_effects | 1000 | 0.0000 | 0.0000 | 0.0128 | 2 | 6.7 |
| dense_local_effects | 1017 | 0.0000 | 0.0000 | 0.0129 | 2 | 7.0 |
| dense_local_effects | 1034 | 0.0000 | 0.0000 | 0.0142 | 2 | 5.1 |
| dense_local_effects | 1051 | 0.0000 | 0.0000 | 0.0135 | 2 | 6.3 |
| dense_local_effects | 1068 | 0.0000 | 0.0000 | 0.0133 | 2 | 5.0 |
| rank_misspecification_low | 1000 | 0.0000 | 0.9999 | 0.0701 | 2 | 181.3 |
| rank_misspecification_low | 1017 | 0.0000 | 0.9994 | 0.0829 | 2 | 229.0 |
| rank_misspecification_low | 1034 | 0.0000 | 0.9990 | 0.0722 | 2 | 185.5 |
| rank_misspecification_low | 1051 | 0.0000 | 1.0000 | 0.0789 | 2 | 206.7 |
| rank_misspecification_low | 1068 | 0.0000 | 1.0000 | 0.0748 | 2 | 204.9 |
| rank_misspecification_high | 1000 | 0.0000 | 0.0000 | 0.0077 | 2 | 36.6 |
| rank_misspecification_high | 1017 | 0.0000 | 0.0000 | 0.0072 | 2 | 29.6 |
| rank_misspecification_high | 1034 | 0.0000 | 0.0000 | 0.0074 | 2 | 29.9 |
| rank_misspecification_high | 1051 | 0.0000 | 0.0000 | 0.0076 | 2 | 29.5 |
| rank_misspecification_high | 1068 | 0.0000 | 0.0000 | 0.0083 | 2 | 30.8 |
