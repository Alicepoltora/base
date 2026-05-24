//! Flashblocks state management.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use alloy_consensus::Header;
use arc_swap::{ArcSwapOption, Guard};
use base_common_chains::Upgrades;
use base_common_consensus::BaseBlock;
use base_common_flashblocks::Flashblock;
use reth_chainspec::{ChainSpecProvider, EthChainSpec};
use reth_primitives_traits::RecoveredBlock;
use reth_provider::{BlockReaderIdExt, StateProviderFactory};
use tokio::sync::{
    Mutex,
    broadcast::{self, Sender},
    mpsc,
};

use crate::{
    FlashblocksAPI, FlashblocksReceiver, PendingBlocks,
    metrics::Metrics,
    processor::{StateProcessor, StateUpdate},
};

// Buffer 4s of flashblocks for flashblock_sender
const BUFFER_SIZE: usize = 20;

// Unified bounded processing queue. Producers apply backpressure on saturation
// instead of dropping sequence-sensitive state updates.
const FLASHBLOCK_QUEUE_CAPACITY: usize = 1024;

// Emit a warning at this cadence while preserving the state update and continuing to wait for queue
// capacity.
const QUEUE_BACKPRESSURE_WARNING_INTERVAL: Duration = Duration::from_secs(5);

const CANONICAL_QUEUE_UPDATE_KIND: &str = "canonical";
const FLASHBLOCK_QUEUE_UPDATE_KIND: &str = "flashblock";

/// Manages the pending flashblock state and processes incoming updates.
#[derive(Debug)]
pub struct FlashblocksState {
    pending_blocks: Arc<ArcSwapOption<PendingBlocks>>,
    queue: mpsc::Sender<StateUpdate>,
    rx: Arc<Mutex<mpsc::Receiver<StateUpdate>>>,
    flashblock_sender: Sender<Arc<PendingBlocks>>,
    max_pending_blocks_depth: u64,
}

impl FlashblocksState {
    /// Returns the bounded state-update queue capacity.
    pub const fn queue_capacity() -> usize {
        FLASHBLOCK_QUEUE_CAPACITY
    }

    /// Creates a new flashblocks state manager.
    ///
    /// The state is created without a client. Call [`start`](Self::start) with a client
    /// to spawn the state processor after the node is launched.
    pub fn new(max_pending_blocks_depth: u64) -> Self {
        let (queue, rx) = mpsc::channel::<StateUpdate>(FLASHBLOCK_QUEUE_CAPACITY);
        let pending_blocks: Arc<ArcSwapOption<PendingBlocks>> = Arc::new(ArcSwapOption::new(None));
        let (flashblock_sender, _) = broadcast::channel(BUFFER_SIZE);

        Self {
            pending_blocks,
            queue,
            rx: Arc::new(Mutex::new(rx)),
            flashblock_sender,
            max_pending_blocks_depth,
        }
    }

    /// Starts the flashblocks state processor with the given client.
    ///
    /// This spawns a background task that processes canonical blocks and flashblocks.
    /// Should be called after the node is launched and the provider is available.
    pub fn start<Client>(&self, client: Client)
    where
        Client: StateProviderFactory
            + ChainSpecProvider<ChainSpec: EthChainSpec<Header = Header> + Upgrades>
            + BlockReaderIdExt<Header = Header>
            + Clone
            + 'static,
    {
        let state_processor = StateProcessor::new(
            client,
            Arc::clone(&self.pending_blocks),
            self.max_pending_blocks_depth,
            Arc::clone(&self.rx),
            self.flashblock_sender.clone(),
        );

        tokio::spawn(async move {
            state_processor.start().await;
        });
    }

    /// Handles a canonical block by waiting for queue capacity instead of dropping it.
    ///
    /// This can backpressure the canonical subscription task when processing falls behind. That
    /// coupling is intentional: canonical updates are lossless, sequence-sensitive inputs to
    /// pending-state reconciliation.
    pub async fn on_canonical_block_received(&self, block: RecoveredBlock<BaseBlock>) {
        let block_number = block.number;
        let mut update = StateUpdate::Canonical(block);
        let mut backpressure_start = None;

        loop {
            match self.queue.send_timeout(update, QUEUE_BACKPRESSURE_WARNING_INTERVAL).await {
                Ok(_) => {
                    Self::record_backpressure_duration(
                        CANONICAL_QUEUE_UPDATE_KIND,
                        backpressure_start,
                    );
                    info!(message = "added canonical block to processing queue", block_number);
                    break;
                }
                Err(mpsc::error::SendTimeoutError::Timeout(returned_update)) => {
                    Self::start_backpressure_timer(
                        CANONICAL_QUEUE_UPDATE_KIND,
                        &mut backpressure_start,
                    );
                    warn!(
                        message = "waiting for state processing queue capacity",
                        block_number,
                        capacity = FLASHBLOCK_QUEUE_CAPACITY,
                    );
                    update = returned_update;
                }
                Err(mpsc::error::SendTimeoutError::Closed(_)) => {
                    Self::record_backpressure_duration(
                        CANONICAL_QUEUE_UPDATE_KIND,
                        backpressure_start,
                    );
                    error!(
                        message =
                            "could not add canonical block to processing queue: receiver closed",
                        block_number,
                    );
                    break;
                }
            }
        }
    }

    fn start_backpressure_timer(kind: &'static str, backpressure_start: &mut Option<Instant>) {
        if backpressure_start.is_none() {
            Metrics::state_queue_backpressure_total(kind).increment(1);
            *backpressure_start = Some(Instant::now());
        }
    }

    fn record_backpressure_duration(kind: &'static str, backpressure_start: Option<Instant>) {
        if let Some(start) = backpressure_start {
            Metrics::state_queue_backpressure_duration(kind).record(start.elapsed());
        }
    }
}

impl FlashblocksReceiver for FlashblocksState {
    async fn on_flashblock_received(&self, flashblock: Flashblock) {
        let flashblock_index = flashblock.index;
        let block_number = flashblock.metadata.block_number;
        let mut update = StateUpdate::Flashblock(flashblock);
        let mut backpressure_start = None;

        loop {
            match self.queue.send_timeout(update, QUEUE_BACKPRESSURE_WARNING_INTERVAL).await {
                Ok(_) => {
                    Self::record_backpressure_duration(
                        FLASHBLOCK_QUEUE_UPDATE_KIND,
                        backpressure_start,
                    );
                    debug!(
                        message = "added flashblock to processing queue",
                        block_number, flashblock_index,
                    );
                    break;
                }
                Err(mpsc::error::SendTimeoutError::Timeout(returned_update)) => {
                    Self::start_backpressure_timer(
                        FLASHBLOCK_QUEUE_UPDATE_KIND,
                        &mut backpressure_start,
                    );
                    warn!(
                        message = "waiting for state processing queue capacity",
                        block_number,
                        flashblock_index,
                        capacity = FLASHBLOCK_QUEUE_CAPACITY,
                    );
                    update = returned_update;
                }
                Err(mpsc::error::SendTimeoutError::Closed(_)) => {
                    Self::record_backpressure_duration(
                        FLASHBLOCK_QUEUE_UPDATE_KIND,
                        backpressure_start,
                    );
                    error!(
                        message = "could not add flashblock to processing queue: receiver closed",
                        block_number, flashblock_index,
                    );
                    break;
                }
            }
        }
    }
}

impl Default for FlashblocksState {
    fn default() -> Self {
        Self::new(10)
    }
}

impl FlashblocksAPI for FlashblocksState {
    fn get_pending_blocks(&self) -> Guard<Option<Arc<PendingBlocks>>> {
        self.pending_blocks.load()
    }

    fn subscribe_to_flashblocks(&self) -> broadcast::Receiver<Arc<PendingBlocks>> {
        self.flashblock_sender.subscribe()
    }
}

impl FlashblocksState {
    /// Sets the pending blocks directly for testing purposes.
    ///
    /// This bypasses the normal flashblock processing pipeline and allows
    /// tests to inject a pre-built `PendingBlocks` state.
    pub fn set_pending_blocks_for_testing(&self, pending_blocks: Option<PendingBlocks>) {
        self.pending_blocks.store(pending_blocks.map(Arc::new));
    }
}
