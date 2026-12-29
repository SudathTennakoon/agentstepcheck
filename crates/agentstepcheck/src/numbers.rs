//! Validate evidence before it can affect equality, hashing or redaction.
use serde_json::Value;

/// Beyond this point a binary64 value cannot distinguish every adjacent integer.
/// An overflowing JSON integer can also arrive as a float through Serde.
pub(crate) const MAX_SAFE_FLOAT_INTEGER: u64 = (1 << 53) - 1;

/// Keep exact i64/u64 values, including both endpoints. A fractional part or
/// exponent selects the float representation, even if its value is integral.
pub(crate) fn ambiguous(value: &Value) -> bool {
    // Rust callers can supply deeper values than the JSON decoder accepts.
    // Keep ordinary traces allocation-free and cap the native call stack.
    let mut pending = Vec::new();
    let mut next = Some(value);
    while let Some(node) = next {
        if visit(node, 0, &mut pending) {
            return true;
        }
        next = pending.pop();
    }
    false
}

fn visit<'a>(value: &'a Value, depth: u8, pending: &mut Vec<&'a Value>) -> bool {
    if depth == 32 {
        pending.push(value);
        return false;
    }
    match value {
        Value::Number(n) => {
            !n.is_i64()
                && !n.is_u64()
                && n.as_f64()
                    .is_none_or(|x| x.abs() > MAX_SAFE_FLOAT_INTEGER as f64)
        }
        Value::Array(values) => values.iter().any(|v| visit(v, depth + 1, pending)),
        Value::Object(fields) => fields.values().any(|v| visit(v, depth + 1, pending)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_decoded_value_uses_bounded_stack() {
        let mut v = Value::from(1e20);
        for _ in 0..10_000 {
            v = Value::Array(vec![v]);
        }
        let rejected = ambiguous(&v);
        // Dismantle the fixture iteratively as Value's own drop is recursive.
        while let Value::Array(mut a) = v {
            v = a.pop().unwrap();
        }
        assert!(rejected);
    }
}
