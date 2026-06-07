/*!
tool-call-batcher: queue pending tool calls and flush them as a batch.

When an agent produces multiple tool calls in one turn, this crate lets
you collect them, inspect them, and flush them in a controlled way.

# Quick start

```rust
use tool_call_batcher::CallBatcher;
use serde_json::json;

let mut b = CallBatcher::new();
b.enqueue("search", json!({"q": "rust"}));
b.enqueue("fetch",  json!({"url": "http://example.com"}));
let batch = b.flush();
assert_eq!(batch.len(), 2);
assert!(b.is_empty());
```

# Priorities

Calls can carry a priority and be flushed highest-first. Equal priorities
keep their enqueue order, so the result is deterministic:

```rust
use tool_call_batcher::CallBatcher;
use serde_json::json;

let mut b = CallBatcher::new();
b.enqueue_with_priority("low",  json!({}), 1);
b.enqueue_with_priority("high", json!({}), 10);
let ordered = b.flush_by_priority();
assert_eq!(ordered[0].tool, "high");
```

# Serializing to Anthropic tool_use blocks

```rust
use tool_call_batcher::CallBatcher;
use serde_json::json;

let mut b = CallBatcher::new();
b.enqueue("search", json!({"q": "rust"}));
let blocks = b.flush_to_tool_use_blocks();
assert_eq!(blocks[0]["type"], "tool_use");
assert_eq!(blocks[0]["name"], "search");
assert!(b.is_empty());
```
*/

use serde_json::Value;

/// A single tool call waiting to be flushed.
#[derive(Debug, Clone)]
pub struct PendingCall {
    /// Monotonically increasing id, unique within the [`CallBatcher`] that
    /// produced it. Use it with [`CallBatcher::cancel`].
    pub id: usize,
    /// Name of the tool to invoke.
    pub tool: String,
    /// Arguments for the tool, as arbitrary JSON.
    pub args: Value,
    /// Dispatch priority. Higher values are flushed first by
    /// [`CallBatcher::flush_by_priority`]. Defaults to `0`.
    pub priority: i32,
}

/// A queue of pending tool calls that can be inspected and flushed as a batch.
///
/// Ids are assigned in increasing order and are never reused, even after a
/// [`flush`](CallBatcher::flush) or [`clear`](CallBatcher::clear), so a cached
/// id remains safe to pass to [`cancel`](CallBatcher::cancel) (it simply
/// returns `false` if the call is already gone).
#[derive(Debug, Default)]
pub struct CallBatcher {
    queue: Vec<PendingCall>,
    next_id: usize,
}

impl CallBatcher {
    /// Create an empty batcher.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create an empty batcher that preallocates room for `capacity` calls.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            queue: Vec::with_capacity(capacity),
            next_id: 0,
        }
    }

    /// Add a call to the queue with the default priority (`0`). Returns its id.
    pub fn enqueue(&mut self, tool: impl Into<String>, args: Value) -> usize {
        self.enqueue_with_priority(tool, args, 0)
    }

    /// Add a call to the queue with an explicit `priority`. Returns its id.
    ///
    /// Higher priorities are flushed first by
    /// [`flush_by_priority`](CallBatcher::flush_by_priority).
    pub fn enqueue_with_priority(
        &mut self,
        tool: impl Into<String>,
        args: Value,
        priority: i32,
    ) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.queue.push(PendingCall {
            id,
            tool: tool.into(),
            args,
            priority,
        });
        id
    }

    /// Remove and return all queued calls (in enqueue order).
    pub fn flush(&mut self) -> Vec<PendingCall> {
        std::mem::take(&mut self.queue)
    }

    /// Remove and return calls sorted by priority (highest first).
    ///
    /// The sort is *stable*: calls with equal priority keep their original
    /// enqueue order, so the result is deterministic.
    pub fn flush_by_priority(&mut self) -> Vec<PendingCall> {
        let mut calls = std::mem::take(&mut self.queue);
        calls.sort_by_key(|c| std::cmp::Reverse(c.priority));
        calls
    }

    /// Peek at the queued calls (in enqueue order) without removing them.
    pub fn peek(&self) -> &[PendingCall] {
        &self.queue
    }

    /// Iterate over the queued calls (in enqueue order) without removing them.
    pub fn iter(&self) -> std::slice::Iter<'_, PendingCall> {
        self.queue.iter()
    }

    /// Remove a specific call by id. Returns `true` if a call was removed.
    pub fn cancel(&mut self, id: usize) -> bool {
        let before = self.queue.len();
        self.queue.retain(|c| c.id != id);
        self.queue.len() < before
    }

    /// Peeked (not removed) references to every queued call for `tool`.
    pub fn calls_for(&self, tool: &str) -> Vec<&PendingCall> {
        self.queue.iter().filter(|c| c.tool == tool).collect()
    }

    /// Number of calls currently queued.
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Returns `true` if no calls are queued.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Remove all queued calls without returning them.
    ///
    /// Does not reset the id counter, so ids stay unique across clears.
    pub fn clear(&mut self) {
        self.queue.clear();
    }

    /// Build Anthropic-style `tool_use` content blocks from the queued calls,
    /// without removing them.
    pub fn to_tool_use_blocks(&self) -> Vec<Value> {
        self.queue
            .iter()
            .map(|c| {
                serde_json::json!({
                    "type": "tool_use",
                    "id": format!("call_{}", c.id),
                    "name": c.tool,
                    "input": c.args,
                })
            })
            .collect()
    }

    /// Drain the queue and return the calls as Anthropic-style `tool_use`
    /// content blocks. Equivalent to calling [`to_tool_use_blocks`] and then
    /// [`flush`], but in a single pass that leaves the batcher empty.
    ///
    /// [`to_tool_use_blocks`]: CallBatcher::to_tool_use_blocks
    /// [`flush`]: CallBatcher::flush
    pub fn flush_to_tool_use_blocks(&mut self) -> Vec<Value> {
        let blocks = self.to_tool_use_blocks();
        self.queue.clear();
        blocks
    }
}

impl<'a> IntoIterator for &'a CallBatcher {
    type Item = &'a PendingCall;
    type IntoIter = std::slice::Iter<'a, PendingCall>;

    fn into_iter(self) -> Self::IntoIter {
        self.queue.iter()
    }
}

impl IntoIterator for CallBatcher {
    type Item = PendingCall;
    type IntoIter = std::vec::IntoIter<PendingCall>;

    /// Consumes the batcher, yielding its queued calls in enqueue order.
    fn into_iter(self) -> Self::IntoIter {
        self.queue.into_iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn enqueue_and_flush() {
        let mut b = CallBatcher::new();
        b.enqueue("search", json!({}));
        b.enqueue("fetch", json!({}));
        let calls = b.flush();
        assert_eq!(calls.len(), 2);
        assert!(b.is_empty());
    }

    #[test]
    fn flush_clears_queue() {
        let mut b = CallBatcher::new();
        b.enqueue("t", json!(null));
        b.flush();
        assert!(b.is_empty());
    }

    #[test]
    fn flush_by_priority() {
        let mut b = CallBatcher::new();
        b.enqueue_with_priority("low", json!({}), 1);
        b.enqueue_with_priority("high", json!({}), 10);
        let calls = b.flush_by_priority();
        assert_eq!(calls[0].tool, "high");
    }

    #[test]
    fn cancel_removes_call() {
        let mut b = CallBatcher::new();
        let id = b.enqueue("x", json!({}));
        assert!(b.cancel(id));
        assert!(b.is_empty());
    }

    #[test]
    fn cancel_nonexistent_returns_false() {
        let mut b = CallBatcher::new();
        assert!(!b.cancel(999));
    }

    #[test]
    fn calls_for_filter() {
        let mut b = CallBatcher::new();
        b.enqueue("search", json!({}));
        b.enqueue("fetch", json!({}));
        b.enqueue("search", json!({}));
        assert_eq!(b.calls_for("search").len(), 2);
    }

    #[test]
    fn ids_are_unique() {
        let mut b = CallBatcher::new();
        let a = b.enqueue("t", json!({}));
        let c = b.enqueue("t", json!({}));
        assert_ne!(a, c);
    }

    #[test]
    fn peek_does_not_remove() {
        let mut b = CallBatcher::new();
        b.enqueue("t", json!({}));
        let _ = b.peek();
        assert_eq!(b.len(), 1);
    }

    #[test]
    fn to_tool_use_blocks() {
        let mut b = CallBatcher::new();
        b.enqueue("search", json!({"q": "rust"}));
        let blocks = b.to_tool_use_blocks();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["type"], "tool_use");
        assert_eq!(blocks[0]["name"], "search");
    }

    #[test]
    fn clear_empties_queue() {
        let mut b = CallBatcher::new();
        b.enqueue("t", json!({}));
        b.clear();
        assert!(b.is_empty());
    }

    #[test]
    fn flush_preserves_order() {
        let mut b = CallBatcher::new();
        b.enqueue("a", json!({}));
        b.enqueue("b", json!({}));
        b.enqueue("c", json!({}));
        let calls = b.flush();
        let tools: Vec<&str> = calls.iter().map(|c| c.tool.as_str()).collect();
        assert_eq!(tools, vec!["a", "b", "c"]);
    }

    #[test]
    fn flush_by_priority_is_stable_for_equal_priorities() {
        // Calls with equal priority must keep enqueue order (stable sort).
        let mut b = CallBatcher::new();
        b.enqueue_with_priority("first", json!({}), 5);
        b.enqueue_with_priority("second", json!({}), 5);
        b.enqueue_with_priority("top", json!({}), 9);
        b.enqueue_with_priority("third", json!({}), 5);
        let tools: Vec<String> = b.flush_by_priority().into_iter().map(|c| c.tool).collect();
        assert_eq!(tools, vec!["top", "first", "second", "third"]);
    }

    #[test]
    fn flush_by_priority_clears_queue() {
        let mut b = CallBatcher::new();
        b.enqueue_with_priority("x", json!({}), 1);
        let _ = b.flush_by_priority();
        assert!(b.is_empty());
    }

    #[test]
    fn ids_stay_unique_after_flush() {
        let mut b = CallBatcher::new();
        let first = b.enqueue("a", json!({}));
        b.flush();
        let second = b.enqueue("b", json!({}));
        assert_ne!(first, second);
    }

    #[test]
    fn ids_stay_unique_after_clear() {
        let mut b = CallBatcher::new();
        let first = b.enqueue("a", json!({}));
        b.clear();
        let second = b.enqueue("b", json!({}));
        assert_ne!(first, second);
    }

    #[test]
    fn with_capacity_starts_empty() {
        let b = CallBatcher::with_capacity(8);
        assert!(b.is_empty());
        assert_eq!(b.len(), 0);
    }

    #[test]
    fn iter_yields_calls_in_order() {
        let mut b = CallBatcher::new();
        b.enqueue("a", json!({}));
        b.enqueue("b", json!({}));
        let tools: Vec<&str> = b.iter().map(|c| c.tool.as_str()).collect();
        assert_eq!(tools, vec!["a", "b"]);
        // Iterating borrows; the queue is untouched.
        assert_eq!(b.len(), 2);
    }

    #[test]
    fn into_iter_by_ref_does_not_consume() {
        let mut b = CallBatcher::new();
        b.enqueue("a", json!({}));
        let count = (&b).into_iter().count();
        assert_eq!(count, 1);
        assert_eq!(b.len(), 1);
    }

    #[test]
    fn into_iter_consumes() {
        let mut b = CallBatcher::new();
        b.enqueue("a", json!({}));
        b.enqueue("b", json!({}));
        let tools: Vec<String> = b.into_iter().map(|c| c.tool).collect();
        assert_eq!(tools, vec!["a", "b"]);
    }

    #[test]
    fn flush_to_tool_use_blocks_drains_queue() {
        let mut b = CallBatcher::new();
        b.enqueue("search", json!({"q": "rust"}));
        b.enqueue("fetch", json!({"url": "u"}));
        let blocks = b.flush_to_tool_use_blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["type"], "tool_use");
        assert_eq!(blocks[0]["name"], "search");
        assert_eq!(blocks[0]["input"]["q"], "rust");
        assert!(b.is_empty());
    }

    #[test]
    fn tool_use_block_id_matches_call_id() {
        let mut b = CallBatcher::new();
        let id = b.enqueue("search", json!({}));
        let blocks = b.to_tool_use_blocks();
        assert_eq!(blocks[0]["id"], format!("call_{}", id));
    }

    #[test]
    fn cancel_only_removes_targeted_call() {
        let mut b = CallBatcher::new();
        let a = b.enqueue("a", json!({}));
        let _b = b.enqueue("b", json!({}));
        assert!(b.cancel(a));
        let tools: Vec<&str> = b.peek().iter().map(|c| c.tool.as_str()).collect();
        assert_eq!(tools, vec!["b"]);
    }
}
