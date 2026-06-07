//! Integration tests that exercise `CallBatcher` through its public API
//! exactly as a downstream crate would.

use serde_json::json;
use tool_call_batcher::CallBatcher;

#[test]
fn full_round_trip_flush() {
    let mut batcher = CallBatcher::new();
    let search_id = batcher.enqueue("search", json!({ "q": "rust agents" }));
    let fetch_id = batcher.enqueue("fetch", json!({ "url": "https://example.com" }));

    assert_ne!(search_id, fetch_id);
    assert_eq!(batcher.len(), 2);
    assert!(!batcher.is_empty());

    let batch = batcher.flush();
    assert_eq!(batch.len(), 2);
    assert_eq!(batch[0].tool, "search");
    assert_eq!(batch[0].args["q"], "rust agents");
    assert_eq!(batch[1].tool, "fetch");
    assert!(batcher.is_empty());
}

#[test]
fn priority_dispatch_orders_high_first_then_enqueue_order() {
    let mut batcher = CallBatcher::new();
    batcher.enqueue_with_priority("a", json!({}), 0);
    batcher.enqueue_with_priority("b", json!({}), 5);
    batcher.enqueue_with_priority("c", json!({}), 5);
    batcher.enqueue_with_priority("d", json!({}), 10);

    let ordered: Vec<String> = batcher
        .flush_by_priority()
        .into_iter()
        .map(|c| c.tool)
        .collect();

    assert_eq!(ordered, vec!["d", "b", "c", "a"]);
    assert!(batcher.is_empty());
}

#[test]
fn cancel_then_flush() {
    let mut batcher = CallBatcher::new();
    let keep = batcher.enqueue("keep", json!({}));
    let drop = batcher.enqueue("drop", json!({}));

    assert!(batcher.cancel(drop));
    assert!(!batcher.cancel(drop)); // already gone

    let remaining = batcher.flush();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, keep);
    assert_eq!(remaining[0].tool, "keep");
}

#[test]
fn calls_for_filters_by_tool_name() {
    let mut batcher = CallBatcher::new();
    batcher.enqueue("search", json!({ "q": "a" }));
    batcher.enqueue("fetch", json!({}));
    batcher.enqueue("search", json!({ "q": "b" }));

    let searches = batcher.calls_for("search");
    assert_eq!(searches.len(), 2, "both search calls should match");
    assert_eq!(searches[0].args["q"], "a");
    assert_eq!(searches[1].args["q"], "b");
    assert_eq!(batcher.calls_for("fetch").len(), 1);
    assert_eq!(batcher.calls_for("missing").len(), 0);
    // Filtering does not consume the queue.
    assert_eq!(batcher.len(), 3);
}

#[test]
fn tool_use_blocks_match_anthropic_shape() {
    let mut batcher = CallBatcher::new();
    let id = batcher.enqueue("search", json!({ "q": "rust" }));

    let blocks = batcher.to_tool_use_blocks();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0]["type"], "tool_use");
    assert_eq!(blocks[0]["id"], format!("call_{}", id));
    assert_eq!(blocks[0]["name"], "search");
    assert_eq!(blocks[0]["input"]["q"], "rust");
    // to_tool_use_blocks borrows; the queue is intact.
    assert_eq!(batcher.len(), 1);

    let drained = batcher.flush_to_tool_use_blocks();
    assert_eq!(drained.len(), 1);
    assert!(batcher.is_empty());
}

#[test]
fn iteration_over_reference_preserves_queue() {
    let mut batcher = CallBatcher::new();
    batcher.enqueue("a", json!({}));
    batcher.enqueue("b", json!({}));

    let names: Vec<&str> = (&batcher).into_iter().map(|c| c.tool.as_str()).collect();
    assert_eq!(names, vec!["a", "b"]);
    assert_eq!(batcher.len(), 2);
}
