# Measuring AgentStepCheck

Run `cargo bench --locked -p agentstepcheck --bench traces` in a quiet release environment. Set `ASC_STRESS=1` to include one million calls if memory permits. The benchmark warms each operation once. Its fixtures use 16 tool names, integer order IDs and explicit success. The full policy includes decisive early failures and missing evidence. The loop benchmark uses repeated identical calls with repetitions equal to trace size.

## 0.7.1 candidate

The `decimal` and `dec-strict` benchmarks add two floating-point fields per call to the integer fixture. The fields contain `9007199254740991.0` and `0.12345678901234567`. Fixture construction is outside the timed section.

The Windows x64 GNU comparison used Rust 1.101.0 and the same harness on the 0.7.0 code at `cc91817` and the candidate. Times are medians in milliseconds for five pairs of release runs at 100,000 calls after other builds finished. The first version run alternated between pairs.

| Operation | 0.7.0 | 0.7.1 |
|---|---:|---:|
| Integer parse | 119.95 | 116.86 |
| Strict integer parse | 191.93 | 188.90 |
| Decimal parse | 163.81 | 159.64 |
| Strict decimal parse | 253.38 | 247.40 |
| All 22 with selective redaction | 138.45 | 139.27 |

In an earlier series overlapping other work, the all-rule median was 30% higher for the candidate. The difference fell below 1% in the isolated repeat. Each 100,000-call sample times one iteration, so small differences are inconclusive.

A separate Node.js 26.15.1 test called the installed Wasm packages' `validate` function on original JSON with 1,000 calls. Four runs each used a warmup and nine alternating batches of 15 validations per version. The median of the per-run medians rose from 2.68 to 2.82 ms for strict decimal validation (about 5%). Ordinary decimal validation was 1.66 ms for both versions. Integer validation went from 1.03 to 1.08 ms and strict integer validation from 1.94 to 1.97 ms. Repeat these local measurements on the target runner before setting CI thresholds.

## 0.7 preview comparison

The Windows x64 GNU comparison used Rust 1.101.0, the same benchmark harness on the 0.6.0 code at `c283279` and the 0.7.0 working tree, and three alternating runs at 100,000 calls. The table shows medians in milliseconds. Each sample has one timed iteration after warmup.

| Operation | 0.6.0 | 0.7.0 |
|---|---:|---:|
| Parse | 106.85 | 116.25 |
| Strict parse | 167.19 | 171.50 |
| Four rules | 65.32 | 64.61 |
| All 22 with selective redaction | 168.90 | 168.23 |
| Compare | 6.05 | 5.81 |

Parsing now traverses numeric evidence before accepting each event. The ordinary parse median was about 9% higher. The strict parse median rose about 3%. Evaluation times varied between samples. These measurements describe this workload and do not predict performance on other machines.

A separate development stress run with one million calls measured 1.44 s for parsing, 2.26 s for strict parsing and 2.52 s for all 22 rules. Peak working set for the benchmark process was about 1.68 GiB, including fixture construction and comparison. The harness releases serialized input and loop fixtures before building the comparison baseline.

## 0.6 local development sample

These measurements came from a Windows x64 GNU build with Rust 1.101.0. They illustrate relative work on synthetic traces. At 100,000 calls the benchmark measures a single iteration after warmup. Timing varies with workload and system activity.

| Calls | Parse | Strict parse | Four rules | All 22 with selective redaction | Compare |
|---:|---:|---:|---:|---:|---:|
| 100 | 0.105 ms | 0.151 ms | 0.014 ms | 0.046 ms | 0.009 ms |
| 1,000 | 0.897 ms | 1.539 ms | 0.163 ms | 0.489 ms | 0.053 ms |
| 10,000 | 11.03 ms | 17.99 ms | 1.93 ms | 6.73 ms | 0.60 ms |
| 100,000 | 121.59 ms | 198.39 ms | 58.63 ms | 146.42 ms | 6.67 ms |

The 0.5.0 baseline at 10,000 calls measured 14.36 ms for parsing, 4.67 ms for four rules and 0.80 ms for comparison. Single runs are insufficient to claim a speedup.

Trace evaluation holds the recording in memory. Strict mode adds a preliminary traversal with a set of keys per open object. Duplicate and flow checks index observed values. Loop detection can compare many prior positions when the allowed period is large. Bound the policy and recording sizes for the workload. Use JSON Lines for directory processing. File paths are still collected and sorted. Measure peak resident memory on the intended runner before setting deployment budgets.

## Directory memory sample

A Windows release CLI processed 512 copies of the passing 22-rule example in a single directory. With stdout discarded and the process peak working set sampled every 2 ms, the second run measured 8.51 MiB for JSON and 6.17 MiB for JSON Lines. Elapsed times were 88 ms and 92 ms respectively. The first run of each measured 9.03 MiB and 6.04 MiB. File system caching affects elapsed time. These observations apply to the CLI process and exclude memory used by a report consumer.
