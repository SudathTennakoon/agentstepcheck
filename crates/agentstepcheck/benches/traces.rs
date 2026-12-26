//! Run with cargo bench -p agentstepcheck --bench traces.
use std::{hint::black_box, time::Instant};

use agentstepcheck::{Event, RegressionPolicy, Rule, ToolCall, Trace, Usage};
use serde_json::json;

fn recording(size: usize) -> Trace {
    let events = (0..size)
        .map(|i| {
            let mut call = ToolCall::new(
                i.to_string(),
                format!("tool_{}", i % 16),
                json!({"order": i}),
            );
            call.success = Some(true);
            Event::ToolCall(call)
        })
        .collect();
    Trace::new(events).unwrap().with_usage(Usage {
        input_tokens: Some(size as u64),
        output_tokens: Some(100),
        ..Default::default()
    })
}

fn measure<T>(name: &str, size: usize, mut run: impl FnMut() -> T) {
    let iterations = 100_000 / size;
    black_box(run());
    let start = Instant::now();
    for _ in 0..iterations {
        black_box(run());
    }
    let mean = start.elapsed() / iterations as u32;
    println!("{name:10} {size:6} calls {iterations:4} iterations {mean:?}/iteration");
}

fn main() {
    let policy = RegressionPolicy {
        max_tokens_increase: Some(0),
        ..Default::default()
    };
    for size in [100, 1_000, 10_000] {
        let baseline = recording(size);
        let candidate = baseline.clone();
        let data = candidate.to_json().unwrap();
        let rules = [
            Rule::MaxCalls(size),
            Rule::NoFailedCalls,
            Rule::NoDuplicateCalls,
            Rule::MaxTokens(size as u64 + 100),
        ];
        measure("parse", size, || {
            Trace::from_json(black_box(&data)).unwrap()
        });
        measure("evaluate", size, || {
            candidate.evaluate(black_box(&rules)).unwrap()
        });
        measure("compare", size, || {
            baseline.compare(black_box(&candidate), &policy).unwrap()
        });
    }
}
