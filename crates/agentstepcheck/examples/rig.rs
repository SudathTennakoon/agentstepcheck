//! Run a local Rig tool, then evaluate its recording without replaying it.
use std::sync::Arc;

use agentstepcheck::{Rule, Trace};
use rig_core::effect::{EffectId, EffectKind};
use rig_core::serve::{
    Dispatch, DispatchContext, ErasedHandler, RecordBuffer, Recorder, adapters::ToolAdapter,
};
use rig_core::tool::{Tool, ToolContext};
use serde::Deserialize;
use serde_json::{Value, json};

struct Quote;

#[derive(Deserialize)]
struct Order {
    quantity: u32,
}

impl Tool for Quote {
    const NAME: &'static str = "quote";
    type Args = Order;
    type Output = Value;
    type Error = std::convert::Infallible;

    fn description(&self) -> String {
        "Quote an order at 250 cents per item".into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {"quantity": {"type": "integer", "minimum": 0, "maximum": u32::MAX}},
            "required": ["quantity"]
        })
    }

    async fn call(&self, _: &mut ToolContext, order: Order) -> Result<Value, Self::Error> {
        Ok(json!({"total_cents": u64::from(order.quantity) * 250}))
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let handler = ErasedHandler::new(ToolAdapter::new(Quote));
    let buffer = Arc::new(RecordBuffer::new());
    let id = EffectId::from_raw(1);
    let kind = EffectKind::ToolCall {
        name: Quote::NAME.into(),
        args: json!({"quantity": 2}).to_string(),
    };

    // This is the dispatch driver's job. Existing recordings can skip this step.
    buffer.begin(
        id,
        handler.key().clone(),
        kind.clone(),
        DispatchContext::default(),
    );
    let dispatch = Dispatch::new(id, false).recorded_by(buffer.clone());
    futures_executor::block_on(async {
        handler.handle(kind, dispatch).await.into_outcome().await
    })?;

    let trace = Trace::from_rig_buffer(&buffer)?;
    let report = trace.evaluate(&[Rule::CallCount("quote", 1), Rule::NoFailedCalls])?;
    assert!(report.passed(), "{report}");
    trace.assert_argument("quote", "/quantity", 2);
    assert_eq!(
        trace.calls().next().unwrap().result,
        Some(json!({"total_cents": 500}))
    );

    // Only print the synthetic recording. Real exports may contain private data.
    let saved = serde_json::to_string_pretty(&buffer.records())?;
    assert_eq!(Trace::from_rig_json(&saved)?, trace);
    println!("{saved}");
    Ok(())
}
