# tool-call-batcher

Queue multiple pending tool calls and flush them as a batch.

When an LLM agent produces several tool calls in a single turn, this small Rust
crate lets you collect them into a queue, inspect or cancel individual calls,
and flush them in a controlled way — either in enqueue order or by priority.
It also knows how to render the queued calls as Anthropic-style `tool_use`
content blocks, so the batch can be dropped straight into an API request.

## Features

- Enqueue tool calls with an arbitrary JSON argument payload (`serde_json::Value`).
- Optional per-call priority, with priority-ordered flushing.
- Stable, monotonically increasing call ids for cancellation and tracking.
- Cancel a queued call by id, or filter queued calls by tool name.
- Peek at the queue without draining it.
- Render queued calls as Anthropic `tool_use` content blocks.

## Installation

Add the crate to your `Cargo.toml`:

```toml
[dependencies]
tool-call-batcher = "0.1"
serde_json = "1"
```

## Usage

```rust
use tool_call_batcher::CallBatcher;
use serde_json::json;

let mut b = CallBatcher::new();
b.enqueue("search", json!({ "q": "rust" }));
b.enqueue("fetch",  json!({ "url": "http://example.com" }));

// Drain everything in enqueue order.
let batch = b.flush();
assert_eq!(batch.len(), 2);
assert!(b.is_empty());
```

### Prioritised flushing

```rust
use tool_call_batcher::CallBatcher;
use serde_json::json;

let mut b = CallBatcher::new();
b.enqueue_with_priority("low",  json!({}), 1);
b.enqueue_with_priority("high", json!({}), 10);

// Highest priority first.
let calls = b.flush_by_priority();
assert_eq!(calls[0].tool, "high");
```

### Inspecting and cancelling

```rust
use tool_call_batcher::CallBatcher;
use serde_json::json;

let mut b = CallBatcher::new();
let id = b.enqueue("search", json!({ "q": "rust" }));
b.enqueue("search", json!({ "q": "cargo" }));
b.enqueue("fetch",  json!({ "url": "http://example.com" }));

// Look without draining.
assert_eq!(b.peek().len(), 3);

// Filter by tool name.
assert_eq!(b.calls_for("search").len(), 2);

// Cancel a specific call by id.
assert!(b.cancel(id));
assert_eq!(b.len(), 2);
```

### Anthropic tool_use blocks

```rust
use tool_call_batcher::CallBatcher;
use serde_json::json;

let mut b = CallBatcher::new();
b.enqueue("search", json!({ "q": "rust" }));

let blocks = b.to_tool_use_blocks();
assert_eq!(blocks[0]["type"], "tool_use");
assert_eq!(blocks[0]["name"], "search");
```

## API overview

`CallBatcher` is the entry point. Each queued entry is a `PendingCall` with
public fields `id`, `tool`, `args`, and `priority`.

| Method | Description |
| --- | --- |
| `new()` | Create an empty batcher. |
| `enqueue(tool, args)` | Queue a call with default priority `0`; returns its id. |
| `enqueue_with_priority(tool, args, priority)` | Queue a call with an explicit priority. |
| `flush()` | Remove and return all calls in enqueue order. |
| `flush_by_priority()` | Remove and return all calls sorted by priority (descending). |
| `peek()` | Borrow the queued calls without removing them. |
| `cancel(id)` | Remove a call by id; returns whether anything was removed. |
| `calls_for(tool)` | Borrow all queued calls for a given tool name. |
| `len()` / `is_empty()` | Queue size helpers. |
| `clear()` | Drop all queued calls. |
| `to_tool_use_blocks()` | Render queued calls as Anthropic `tool_use` JSON blocks. |

## Development

```bash
cargo build
cargo test
```

## Tech stack

- Rust (edition 2021)
- [`serde_json`](https://crates.io/crates/serde_json) for argument payloads and tool-use blocks

## License

MIT
