//! Metrics for flashblocks.

base_metrics::define_metrics! {
    reth_flashblocks
    #[describe("Count of times upstream receiver was closed/errored")]
    upstream_errors: counter,
    #[describe("Count of messages received from the upstream source")]
    upstream_messages: counter,
    #[describe("Time taken to process a message")]
    block_processing_duration: histogram,
    #[describe("Time spent on parallel sender recovery")]
    sender_recovery_duration: histogram,
    #[describe("Number of Flashblocks that arrive in an unexpected order")]
    unexpected_block_order: counter,
    #[describe("Number of flashblocks in a block")]
    flashblocks_in_block: histogram,
    #[describe("Count of times flashblocks are unable to be converted to blocks")]
    block_processing_error: counter,
    #[describe("Number of times pending snapshot was cleared because canonical caught up")]
    pending_clear_catchup: counter,
    #[describe("Number of times pending snapshot was cleared because of reorg")]
    pending_clear_reorg: counter,
    #[describe("Pending snapshot flashblock index (current)")]
    pending_snapshot_fb_index: gauge,
    #[describe("Pending snapshot block number (current)")]
    pending_snapshot_height: gauge,
    #[describe("Total number of WebSocket reconnection attempts")]
    reconnect_attempts: counter,
    #[describe("Count of times flashblocks get_transaction_count is called")]
    rpc_get_transaction_count: counter,
    #[describe("Count of times flashblocks get_transaction_receipt is called")]
    rpc_get_transaction_receipt: counter,
    #[describe("Count of times flashblocks get_transaction_by_hash is called")]
    rpc_get_transaction_by_hash: counter,
    #[describe("Count of times flashblocks get_balance is called")]
    rpc_get_balance: counter,
    #[describe("Count of times flashblocks get_block_by_number is called")]
    rpc_get_block_by_number: counter,
    #[describe("Count of times flashblocks call is called")]
    rpc_call: counter,
    #[describe("Count of times flashblocks estimate_gas is called")]
    rpc_estimate_gas: counter,
    #[describe("Count of times flashblocks simulate_v1 is called")]
    rpc_simulate_v1: counter,
    #[describe("Count of times flashblocks get_logs is called")]
    rpc_get_logs: counter,
    #[describe("Count of times flashblocks get_block_transaction_count_by_number is called")]
    rpc_get_block_transaction_count_by_number: counter,
    #[describe("Number of transactions tracked across all pending blocks HashMaps")]
    pending_blocks_total_transactions: gauge,
    #[describe("Number of unique accounts in pending blocks bundle state")]
    pending_blocks_bundle_state_accounts: gauge,
    #[describe("Approximate number of account and storage-slot change entries in pending blocks bundle state")]
    pending_blocks_bundle_state_change_entries: gauge,
    #[describe("Number of flashblocks retained in pending blocks")]
    pending_blocks_flashblocks_count: gauge,
    #[describe("Number of active flashblock broadcast subscribers")]
    broadcast_receiver_count: gauge,
    #[describe("Number of state updates that waited for processing queue capacity")]
    #[label(update_kind)]
    state_queue_backpressure_total: counter,
    #[describe("Time state updates spent waiting for processing queue capacity")]
    #[label(update_kind)]
    state_queue_backpressure_duration: histogram,
}
