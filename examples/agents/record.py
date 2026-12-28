"""Convert observed completions to a trace without replaying any tools."""
import json


def recording(observations):
    events = []
    for index, (tool, arguments, success) in enumerate(observations, 1):
        call = {"type": "tool_call", "id": str(index), "tool": tool, "args": arguments}
        if success is not None:
            call["success"] = success
        events.append(call)
    return {"version": "1.0", "events": events}


if __name__ == "__main__":
    print(json.dumps(recording([
        ("read_file", {"file": "lib.rs"}, True),
        ("edit_file", {"file": "lib.rs"}, True),
        ("run_tests", {}, False),
    ]), allow_nan=False))
