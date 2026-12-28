# Measuring AgentStepCheck

Run `cargo bench --locked -p agentstepcheck --bench traces` in a quiet release environment. Set `ASC_STRESS=1` to include one million calls if memory permits. The benchmark warms each operation once. Its fixtures use 16 tool names, integer order IDs and explicit success. The full policy includes decisive early failures and missing evidence. The loop benchmark uses repeated identical calls with repetitions equal to trace size.

## Local development sample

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
