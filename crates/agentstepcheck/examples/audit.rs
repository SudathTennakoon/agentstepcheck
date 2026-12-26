//! Both refunds have approval. The second fixture exceeds the total for order A.
use agentstepcheck::{Comparison, Flow, Rule, Trace};

fn main() -> Result<(), agentstepcheck::Error> {
    let order = Flow::new("get_order", "/order_id", "refund", "/order_id");
    let amount = Flow::new("get_order", "/amount_cents", "refund", "/amount_cents")
        .by("/order_id", "/order_id");
    let rules = [
        Rule::ArgumentFrom(order),
        Rule::CompareResult(amount, Comparison::Le),
        Rule::Approved("refund"),
        Rule::UniqueByFields("refund", &["/order_id", "/reason"]),
        Rule::NoLoops {
            repetitions: 3,
            max_period: 4,
        },
    ];

    for (recording, expected) in [
        (include_str!("../tests/fixtures/refunds-pass.json"), true),
        (include_str!("../tests/fixtures/refunds-fail.json"), false),
    ] {
        let report = Trace::from_json(recording)?.evaluate(&rules)?;
        println!("{report}\n");
        assert_eq!(report.passed(), expected);
    }
    Ok(())
}
