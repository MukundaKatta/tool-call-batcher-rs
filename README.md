# tool-call-batcher

[![CI](https://github.com/MukundaKatta/tool-call-batcher-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/MukundaKatta/tool-call-batcher-rs/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Queue pending tool calls and flush them as a batch.

When an LLM agent produces several tool calls in a single turn, you often want
to collect them first, inspect or reprioritize them, optionally cancel some, and
then dispatch the survivors together. `tool-call-batcher` is a tiny,
dependency-light building block for exactly that: an ordered queue of pending
calls with stable id assignment, priority-based flushing, and a helper to
serialize the queue into Anthropic-style `tool_use` content blocks.

## Features

- Enqueue calls with auto-assigned, never-reused ids.
- Flush in enqueue order, or by priority (highest first, with a **stable** tie
  break so equal priorities keep their original order).
- Peek, iterate, filter by tool name, and cancel individual calls by id.
- One-step serialization to Anthropic `tool_use` blocks (borrowing or draining).
- No async, no runtime, no surprises — just `serde_json` for the JSON args.

## Installation

Add the crate to your `Cargo.toml`:

```toml
[dependencies]
tool-call-batcher = "0.1"
serde_json = "1"
```

Or with cargo:

```sh
cargo add tool-call-batcher serde_json
```

## Usage

```rust
use tool_call_batcher::CallBatcher;
use serde_json::json;

let mut batcher = CallBatcher::new();

// Queue up the calls the agent wants to make this turn.
batcher.enqueue("search", json!({ "q": "rust agents" }));
let fetch_id = batcher.enqueue("fetch", json!({ "url": "https://example.com" }));

// Changed our mind about one of them.
batcher.cancel(fetch_id);

// Inspect before dispatching.
assert_eq!(batcher.len(), 1);
for call in batcher.iter() {
    println!("{} -> {}", call.tool, call.args);
}

// Flush the survivors as a batch.
let batch = batcher.flush();
assert_eq!(batch.len(), 1);
assert!(batcher.is_empty());
```

### Priority dispatch

```rust
use tool_call_batcher::CallBatcher;
use serde_json::json;

let mut batcher = CallBatcher::new();
batcher.enqueue_with_priority("background", json!({}), 0);
batcher.enqueue_with_priority("urgent",     json!({}), 10);

let ordered = batcher.flush_by_priority();
assert_eq!(ordered[0].tool, "urgent");
```

### Serializing to Anthropic `tool_use` blocks

```rust
use tool_call_batcher::CallBatcher;
use serde_json::json;

let mut batcher = CallBatcher::new();
batcher.enqueue("search", json!({ "q": "rust" }));

// Drain the queue straight into request-ready content blocks.
let blocks = batcher.flush_to_tool_use_blocks();
assert_eq!(blocks[0]["type"], "tool_use");
assert_eq!(blocks[0]["name"], "search");
assert_eq!(blocks[0]["input"]["q"], "rust");
```

## API overview

### `PendingCall`

A single queued call. Fields: `id: usize`, `tool: String`, `args: serde_json::Value`,
`priority: i32`.

### `CallBatcher`

| Method | Description |
| --- | --- |
| `new()` | Create an empty batcher. |
| `with_capacity(n)` | Create an empty batcher preallocated for `n` calls. |
| `enqueue(tool, args) -> usize` | Queue a call at priority `0`; returns its id. |
| `enqueue_with_priority(tool, args, priority) -> usize` | Queue a call with an explicit priority. |
| `flush() -> Vec<PendingCall>` | Remove and return all calls in enqueue order. |
| `flush_by_priority() -> Vec<PendingCall>` | Remove and return all calls, highest priority first (stable). |
| `peek() -> &[PendingCall]` | Borrow the queued calls without removing them. |
| `iter()` | Iterate over the queued calls without removing them. |
| `calls_for(tool) -> Vec<&PendingCall>` | References to every queued call for `tool`. |
| `cancel(id) -> bool` | Remove a call by id; `true` if one was removed. |
| `len()` / `is_empty()` | Queue size / emptiness. |
| `clear()` | Drop all calls (ids stay unique afterward). |
| `to_tool_use_blocks() -> Vec<Value>` | Anthropic `tool_use` blocks, queue left intact. |
| `flush_to_tool_use_blocks() -> Vec<Value>` | Same, but drains the queue. |

`&CallBatcher` and `CallBatcher` both implement `IntoIterator`, so you can write
`for call in &batcher { ... }` (borrowing) or `for call in batcher { ... }`
(consuming).

## Testing

```sh
cargo test
```

## License

Licensed under the [MIT License](LICENSE).
