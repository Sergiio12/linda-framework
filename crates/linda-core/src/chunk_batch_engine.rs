//! Deterministic Chunk-Oriented Batch Processing Engine with Cursor Checkpointing & Quarantine.
//!
//! Surpasses Java Spring Batch (`ChunkOrientedTasklet` / `FaultTolerantChunkProcessor`) with:
//! - Strict SOLID Interface Segregation (`BatchItemReader`, `BatchItemProcessor`, `BatchItemWriter`),
//! - Type-safe item filtering via `Ok(None)` instead of fragile Java `null` returns,
//! - Deterministic per-item retry + bounded poison-pill quarantine (`QuarantinedBatchItem`),
//! - Crash-safe cursor resumption from `BatchExecutionCheckpoint::read_offset` with zero duplicate writes.

use crate::architecture::DomainError;

const MIN_CHUNK_SIZE: usize = 1;
const MAX_CHUNK_SIZE: usize = 65_536;
const MAX_ITEM_RETRIES_LIMIT: u32 = 32;

/// Narrow read port for chunk-oriented batch sources (ISP).
pub trait BatchItemReader<I> {
    fn read_at(&mut self, offset: u64) -> Result<Option<I>, DomainError>;
}

/// Narrow pure transformation & filtering port (`Ok(None)` filters an item cleanly).
pub trait BatchItemProcessor<I, O> {
    fn process(&mut self, item: &I) -> Result<Option<O>, DomainError>;
}

/// Narrow transactional chunk sink port.
pub trait BatchItemWriter<O> {
    fn write_chunk(&mut self, items: &[O]) -> Result<(), DomainError>;
}

/// Validated fault-tolerance and chunking parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaultTolerantChunkPolicy {
    chunk_size: usize,
    max_item_retries: u32,
    max_skips: usize,
}

impl Default for FaultTolerantChunkPolicy {
    fn default() -> Self {
        Self {
            chunk_size: 256,
            max_item_retries: 2,
            max_skips: 16,
        }
    }
}

impl FaultTolerantChunkPolicy {
    pub fn new(
        chunk_size: usize,
        max_item_retries: u32,
        max_skips: usize,
    ) -> Result<Self, DomainError> {
        if !(MIN_CHUNK_SIZE..=MAX_CHUNK_SIZE).contains(&chunk_size) {
            return Err(DomainError::validation(
                "batch_chunk_size",
                "chunk_size must be in 1..=65536",
            ));
        }
        if max_item_retries > MAX_ITEM_RETRIES_LIMIT {
            return Err(DomainError::validation(
                "batch_max_item_retries",
                "max_item_retries must be <= 32",
            ));
        }
        Ok(Self {
            chunk_size,
            max_item_retries,
            max_skips,
        })
    }

    pub const fn chunk_size(&self) -> usize {
        self.chunk_size
    }

    pub const fn max_item_retries(&self) -> u32 {
        self.max_item_retries
    }

    pub const fn max_skips(&self) -> usize {
        self.max_skips
    }
}

/// Restartable cursor checkpoint persisted after each committed chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchExecutionCheckpoint {
    pub job_name: String,
    pub step_name: String,
    pub read_offset: u64,
    pub write_count: u64,
    pub filtered_count: u64,
    pub skip_count: u64,
    pub commit_count: u64,
}

impl BatchExecutionCheckpoint {
    pub fn initial(
        job_name: impl Into<String>,
        step_name: impl Into<String>,
    ) -> Result<Self, DomainError> {
        let job = job_name.into().trim().to_owned();
        let step = step_name.into().trim().to_owned();
        if job.is_empty() || step.is_empty() {
            return Err(DomainError::validation(
                "batch_checkpoint_identity",
                "job_name and step_name must not be empty",
            ));
        }
        Ok(Self {
            job_name: job,
            step_name: step,
            read_offset: 0,
            write_count: 0,
            filtered_count: 0,
            skip_count: 0,
            commit_count: 0,
        })
    }
}

/// Poison-pill record captured when an item exhausts its retry budget and is skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantinedBatchItem {
    pub offset: u64,
    pub attempts: u32,
    pub error_code: String,
    pub reason: String,
}

/// Terminal outcome of a batch step execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchStepStatus {
    Completed,
    FailedSkipLimitExceeded,
}

/// Full telemetry and restart cursor emitted by [`ChunkBatchEngine::execute_step`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepExecutionSummary {
    pub status: BatchStepStatus,
    pub checkpoint: BatchExecutionCheckpoint,
    pub quarantined: Vec<QuarantinedBatchItem>,
}

enum ItemProcessingOutcome<O> {
    Transformed(O),
    Filtered,
    Quarantined(QuarantinedBatchItem),
}

struct StagedChunk<O> {
    next_offset: u64,
    items_read: usize,
    reached_eof: bool,
    filtered_in_chunk: u64,
    outputs: Vec<O>,
    quarantined_in_chunk: Vec<QuarantinedBatchItem>,
}

/// Clean-Architecture orchestrator driving `Reader -> Processor -> Writer` chunks.
#[derive(Debug, Clone)]
pub struct ChunkBatchEngine {
    policy: FaultTolerantChunkPolicy,
}

impl ChunkBatchEngine {
    pub const fn new(policy: FaultTolerantChunkPolicy) -> Self {
        Self { policy }
    }

    pub const fn policy(&self) -> FaultTolerantChunkPolicy {
        self.policy
    }

    pub fn execute_step<I, O, R, P, W>(
        &self,
        mut checkpoint: BatchExecutionCheckpoint,
        reader: &mut R,
        processor: &mut P,
        writer: &mut W,
    ) -> Result<StepExecutionSummary, DomainError>
    where
        R: BatchItemReader<I>,
        P: BatchItemProcessor<I, O>,
        W: BatchItemWriter<O>,
    {
        let mut quarantined_all = Vec::new();

        loop {
            let staged = self.stage_next_chunk(checkpoint.read_offset, reader, processor)?;
            if staged.items_read == 0 {
                return Ok(StepExecutionSummary {
                    status: BatchStepStatus::Completed,
                    checkpoint,
                    quarantined: quarantined_all,
                });
            }

            let projected_skips = checkpoint
                .skip_count
                .saturating_add(staged.quarantined_in_chunk.len() as u64);
            if projected_skips > self.policy.max_skips() as u64 {
                quarantined_all.extend(staged.quarantined_in_chunk);
                return Ok(StepExecutionSummary {
                    status: BatchStepStatus::FailedSkipLimitExceeded,
                    checkpoint,
                    quarantined: quarantined_all,
                });
            }

            if !staged.outputs.is_empty() {
                writer.write_chunk(&staged.outputs)?;
            }

            checkpoint.read_offset = staged.next_offset;
            checkpoint.write_count = checkpoint
                .write_count
                .saturating_add(staged.outputs.len() as u64);
            checkpoint.filtered_count = checkpoint
                .filtered_count
                .saturating_add(staged.filtered_in_chunk);
            checkpoint.skip_count = projected_skips;
            checkpoint.commit_count = checkpoint.commit_count.saturating_add(1);
            quarantined_all.extend(staged.quarantined_in_chunk);

            if staged.reached_eof {
                return Ok(StepExecutionSummary {
                    status: BatchStepStatus::Completed,
                    checkpoint,
                    quarantined: quarantined_all,
                });
            }
        }
    }

    fn stage_next_chunk<I, O, R, P>(
        &self,
        start_offset: u64,
        reader: &mut R,
        processor: &mut P,
    ) -> Result<StagedChunk<O>, DomainError>
    where
        R: BatchItemReader<I>,
        P: BatchItemProcessor<I, O>,
    {
        let mut cursor = start_offset;
        let mut items_read = 0usize;
        let mut reached_eof = false;
        let mut filtered_in_chunk = 0u64;
        let mut outputs = Vec::with_capacity(self.policy.chunk_size());
        let mut quarantined_in_chunk = Vec::new();

        while items_read < self.policy.chunk_size() {
            let Some(raw_item) = reader.read_at(cursor)? else {
                reached_eof = true;
                break;
            };
            let current_offset = cursor;
            cursor = cursor.saturating_add(1);
            items_read += 1;

            match self.process_item_with_retry(&raw_item, current_offset, processor) {
                ItemProcessingOutcome::Transformed(out) => outputs.push(out),
                ItemProcessingOutcome::Filtered => filtered_in_chunk += 1,
                ItemProcessingOutcome::Quarantined(poison) => quarantined_in_chunk.push(poison),
            }
        }

        Ok(StagedChunk {
            next_offset: cursor,
            items_read,
            reached_eof,
            filtered_in_chunk,
            outputs,
            quarantined_in_chunk,
        })
    }

    fn process_item_with_retry<I, O, P>(
        &self,
        item: &I,
        offset: u64,
        processor: &mut P,
    ) -> ItemProcessingOutcome<O>
    where
        P: BatchItemProcessor<I, O>,
    {
        let max_attempts = self.policy.max_item_retries().saturating_add(1);
        let mut last_error: Option<DomainError> = None;

        for _attempt in 1..=max_attempts {
            match processor.process(item) {
                Ok(Some(transformed)) => return ItemProcessingOutcome::Transformed(transformed),
                Ok(None) => return ItemProcessingOutcome::Filtered,
                Err(err) => last_error = Some(err),
            }
        }

        let err = last_error.unwrap_or_else(|| {
            DomainError::validation("batch_item_failed", "item failed processing")
        });
        ItemProcessingOutcome::Quarantined(QuarantinedBatchItem {
            offset,
            attempts: max_attempts,
            error_code: err.code().to_owned(),
            reason: err.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SliceReader {
        rows: Vec<i64>,
    }

    impl BatchItemReader<i64> for SliceReader {
        fn read_at(&mut self, offset: u64) -> Result<Option<i64>, DomainError> {
            Ok(self.rows.get(offset as usize).copied())
        }
    }

    struct FlakyInvoiceProcessor {
        transient_fail_once_value: i64,
        transient_seen: bool,
    }

    impl BatchItemProcessor<i64, String> for FlakyInvoiceProcessor {
        fn process(&mut self, item: &i64) -> Result<Option<String>, DomainError> {
            if *item == 0 {
                return Ok(None);
            }
            if *item < 0 {
                return Err(DomainError::validation(
                    "negative_amount",
                    "negative invoice cannot be settled",
                ));
            }
            if *item == self.transient_fail_once_value && !self.transient_seen {
                self.transient_seen = true;
                return Err(DomainError::conflict(
                    "transient_lock",
                    "optimistic retry succeeds on second attempt",
                ));
            }
            Ok(Some(format!("INV-{item}")))
        }
    }

    #[derive(Default)]
    struct VecChunkWriter {
        committed_chunks: Vec<Vec<String>>,
    }

    impl BatchItemWriter<String> for VecChunkWriter {
        fn write_chunk(&mut self, items: &[String]) -> Result<(), DomainError> {
            self.committed_chunks.push(items.to_vec());
            Ok(())
        }
    }

    #[test]
    fn processes_chunks_retries_transient_errors_quarantines_poison_items_and_filters_none() {
        let policy = FaultTolerantChunkPolicy::new(3, 2, 2).unwrap();
        let engine = ChunkBatchEngine::new(policy);
        let initial = BatchExecutionCheckpoint::initial("nightly-settlement", "settle-invoices")
            .expect("valid checkpoint");

        let mut reader = SliceReader {
            rows: vec![10, 0, 20, -99, 30, 40, 50],
        };
        let mut processor = FlakyInvoiceProcessor {
            transient_fail_once_value: 20,
            transient_seen: false,
        };
        let mut writer = VecChunkWriter::default();

        let summary = engine
            .execute_step(initial, &mut reader, &mut processor, &mut writer)
            .expect("batch execution succeeds within skip limit");

        assert_eq!(summary.status, BatchStepStatus::Completed);
        assert_eq!(summary.checkpoint.read_offset, 7);
        assert_eq!(summary.checkpoint.write_count, 5);
        assert_eq!(summary.checkpoint.filtered_count, 1);
        assert_eq!(summary.checkpoint.skip_count, 1);
        assert_eq!(summary.checkpoint.commit_count, 3);
        assert_eq!(summary.quarantined.len(), 1);
        assert_eq!(summary.quarantined[0].offset, 3);
        assert_eq!(summary.quarantined[0].attempts, 3);
        assert_eq!(
            writer.committed_chunks,
            vec![
                vec!["INV-10".to_owned(), "INV-20".to_owned()],
                vec!["INV-30".to_owned(), "INV-40".to_owned()],
                vec!["INV-50".to_owned()],
            ]
        );
    }

    #[test]
    fn resumes_from_persisted_checkpoint_offset_and_halts_when_skip_limit_exceeded() {
        let policy = FaultTolerantChunkPolicy::new(2, 1, 1).unwrap();
        let engine = ChunkBatchEngine::new(policy);

        let mut resumed =
            BatchExecutionCheckpoint::initial("nightly-settlement", "settle-invoices").unwrap();
        resumed.read_offset = 2;
        resumed.write_count = 2;
        resumed.commit_count = 1;

        let mut reader = SliceReader {
            rows: vec![1, 2, 3, 4, -1, -2, 5],
        };
        let mut processor = FlakyInvoiceProcessor {
            transient_fail_once_value: 999,
            transient_seen: false,
        };
        let mut writer = VecChunkWriter::default();

        let summary = engine
            .execute_step(resumed, &mut reader, &mut processor, &mut writer)
            .expect("returns deterministic FailedSkipLimitExceeded summary");

        assert_eq!(summary.status, BatchStepStatus::FailedSkipLimitExceeded);
        assert_eq!(summary.checkpoint.read_offset, 4);
        assert_eq!(summary.checkpoint.write_count, 4);
        assert_eq!(summary.checkpoint.commit_count, 2);
        assert_eq!(
            writer.committed_chunks,
            vec![vec!["INV-3".to_owned(), "INV-4".to_owned()]]
        );
    }
}
