//! Run with cargo bench -p agentstepcheck --bench traces.
use std::{hint::black_box, time::Instant};

use agentstepcheck::{
    Comparison, Event, Flow, Limits, Redaction, RegressionPolicy, Rule, ToolCall, Trace, Usage,
};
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
    let iterations = (100_000 / size).max(1);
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
    let mut sizes = vec![100, 1_000, 10_000, 100_000];
    if std::env::var_os("ASC_STRESS").is_some() {
        sizes.push(1_000_000);
    }
    for size in sizes {
        let candidate = recording(size);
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
        let flow = Flow::new("tool_0", "/order", "tool_1", "/order").by("/order", "/order");
        let all = [
            Rule::Called("tool_0"),
            Rule::NeverCalled("delete"),
            Rule::CallCount("tool_1", 1),
            Rule::MaxCalls(size),
            Rule::MinCalls(1),
            Rule::Before("tool_0", "tool_1"),
            Rule::After("tool_1", "tool_0"),
            Rule::Argument("tool_0", "/order", json!(0)),
            Rule::Success("tool_0"),
            Rule::NoFailedCalls,
            Rule::MaxTokens(size as u64 + 100),
            Rule::MaxCostMicros(100),
            Rule::MaxDurationMs(1000),
            Rule::NoDuplicateCalls,
            Rule::UniqueBy("tool_0", "/order"),
            Rule::ArgumentFrom(flow),
            Rule::ResultFrom(flow),
            Rule::CompareArgument(flow, Comparison::Lt),
            Rule::CompareResult(flow, Comparison::Le),
            Rule::Approved("tool_1"),
            Rule::UniqueByFields("tool_0", &["/order"]),
            Rule::NoLoops {
                repetitions: 3,
                max_period: 16,
            },
        ];
        let strict = Limits {
            strict: true,
            ..Default::default()
        };
        measure("strict", size, || {
            Trace::from_json_with(black_box(&data), strict).unwrap()
        });
        let decimals = data.replace(
            r#""order":"#,
            r#""amount":9007199254740991.0,"ratio":0.12345678901234567,"order":"#,
        );
        drop(data);
        measure("decimal", size, || {
            Trace::from_json(black_box(&decimals)).unwrap()
        });
        measure("dec-strict", size, || {
            Trace::from_json_with(black_box(&decimals), strict).unwrap()
        });
        drop(decimals);
        measure("all22", size, || {
            candidate
                .evaluate_with(black_box(&all), Redaction::HideFields(&["/order"]))
                .unwrap()
        });
        let report = candidate.evaluate(&all).unwrap();
        measure("json", size, || report.to_json().unwrap());
        measure("junit", size, || report.to_junit_xml());
        let repeated = Trace::new(
            (0..size)
                .map(|i| Event::ToolCall(ToolCall::new(i.to_string(), "get", json!({}))))
                .collect(),
        )
        .unwrap();
        measure("loop", size, || {
            repeated
                .check(&Rule::NoLoops {
                    repetitions: size,
                    max_period: 16,
                })
                .unwrap()
        });
        drop(repeated);
        let baseline = candidate.clone();
        measure("compare", size, || {
            baseline.compare(black_box(&candidate), &policy).unwrap()
        });
    }
}
