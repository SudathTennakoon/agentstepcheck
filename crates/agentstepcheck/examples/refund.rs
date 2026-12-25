use agentstepcheck::{Rule, Trace};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let trace = Trace::from_json(include_str!("../tests/fixtures/customer-support-pass.json"))?;
    trace.assert_called("get_order");
    trace.assert_before("get_order", "refund");
    trace.assert_unique_by("refund", "/order_id");
    let report = trace.evaluate(&[
        Rule::NeverCalled("delete_customer"),
        Rule::Success("refund"),
        Rule::MaxTokens(5000),
    ])?;
    println!("{report}");
    assert!(report.passed());
    Ok(())
}
