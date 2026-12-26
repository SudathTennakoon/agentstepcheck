//! Enforce a total refund cap across all attempts, in addition to approvals.
use agentstepcheck::{CustomOutcome, CustomRule, Event, Rule, RuleSet, Trace};

struct RefundCap(u64);

impl CustomRule for RefundCap {
    fn name(&self) -> &'static str {
        "custom.refund_cap"
    }

    fn evaluate(&self, trace: &Trace) -> CustomOutcome {
        let mut remaining = self.0;
        let mut unknown = None;
        for (index, event) in trace.events().iter().enumerate() {
            let Event::ToolCall(call) = event else {
                continue;
            };
            if call.tool != "refund" {
                continue;
            }
            let Some(amount) = call.args["amount_cents"].as_u64() else {
                unknown.get_or_insert(index);
                continue;
            };
            let Some(balance) = remaining.checked_sub(amount) else {
                return CustomOutcome::failed("total attempted refunds exceed the cap").at(index);
            };
            remaining = balance;
        }
        match unknown {
            Some(index) => {
                CustomOutcome::insufficient("expected nonnegative integer cents").at(index)
            }
            None => CustomOutcome::passed("attempted refunds are within the cap"),
        }
    }
}

fn main() -> Result<(), agentstepcheck::Error> {
    let checks = RuleSet::new()
        .with_rule(Rule::Approved("refund"))
        .with_custom(&RefundCap(9_000));
    let baseline = Trace::from_json(include_str!("../tests/fixtures/refunds-pass.json"))?;
    checks.assert_matches(&baseline);
    let candidate = Trace::from_json(include_str!("../tests/fixtures/refunds-fail.json"))?;
    let report = checks.evaluate(&candidate)?;
    assert_eq!(report.summary.failed, 1);
    println!("{report}");
    Ok(())
}
