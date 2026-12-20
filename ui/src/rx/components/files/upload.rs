//! A sequential, bounded transfer. The app supplies its transport, including
//! authentication, destination and any idempotency token required for retry.
use super::{Ctx, FileError, FileHandle, Input, Ui};
use alloc::vec::Vec;
use core::future::Future;

/// The next part of a file, sent after the preceding part was acknowledged.
/// An empty file sends one zero-byte chunk.
pub struct UploadChunk {
    /// File being sent.
    pub file: FileHandle,
    /// Index within this batch (names need not be unique).
    pub index: usize,
    /// Start of this chunk.
    pub offset: u64,
    /// Bytes at offset, up to 256 KiB.
    pub bytes: Vec<u8>,
}

impl UploadChunk {
    /// Whether the transport should finish the file.
    pub fn is_last(&self) -> bool {
        self.offset + self.bytes.len() as u64 == self.file.size()
    }
}

/// Transfer status. Progress advances after transport acknowledgement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UploadState {
    /// No files submitted.
    #[default]
    Idle,
    /// Reading or sending a chunk.
    Running,
    /// Aborted, with no more chunks scheduled.
    Cancelled,
    /// The transport or read failed. The current chunk may be retried.
    Failed(FileError),
    /// Every file was acknowledged.
    Complete,
}

#[derive(Clone, Default)]
struct Batch {
    version: u64,
    files: Vec<FileHandle>,
    index: usize,
    offset: u64,
    sent: u64,
    total: u64,
    state: UploadState,
}
#[derive(Clone, PartialEq)]
struct Work {
    version: u64,
    index: usize,
    offset: u64,
    file: FileHandle,
}

impl Batch {
    fn work(&self) -> Option<Work> {
        (self.state == UploadState::Running).then(|| Work {
            version: self.version,
            index: self.index,
            offset: self.offset,
            file: self.files[self.index].clone(),
        })
    }
    fn acknowledge(&mut self, result: Result<u64, FileError>) {
        match result {
            Err(error) => self.state = UploadState::Failed(error),
            Ok(bytes) => {
                self.sent += bytes;
                self.offset += bytes;
                if self.offset == self.files[self.index].size() {
                    self.offset = 0;
                    self.index += 1;
                    if self.index == self.files.len() {
                        self.state = UploadState::Complete;
                        self.files.clear();
                    }
                }
            }
        }
    }
}

/// A reactive batch. Resource scope cancellation drops both a pending read
/// and the application's send future on cancel, replacement or unmount.
#[derive(Clone, Copy)]
pub struct Upload<'b>(Input<'b, Batch>);

impl<'b> Upload<'b> {
    /// Send one chunk at a time. An acknowledgement permits the next read.
    pub fn new<F: Future<Output = Result<(), FileError>> + 'b>(
        cx: &mut Ui<'b>,
        send: impl Fn(UploadChunk) -> F + 'b,
    ) -> Self {
        let batch = cx.input(Batch::default());
        let send = &*cx.alloc(send);
        let transfer = cx.resource(
            move |cx| cx[batch].work(),
            move |work| async move {
                let work = work?;
                let result = async {
                    let bytes = work.file.read_range(work.offset, 256 * 1024).await?;
                    let len = bytes.len() as u64;
                    send(UploadChunk {
                        file: work.file.clone(),
                        index: work.index,
                        offset: work.offset,
                        bytes,
                    })
                    .await?;
                    Ok(len)
                }
                .await;
                Some((work, result))
            },
        );
        cx.effect(
            move |cx| cx[transfer.value].clone().flatten(),
            move |cx, reply| {
                if let Some((work, result)) = reply
                    && cx[batch].work().as_ref() == Some(&work)
                {
                    cx[batch].acknowledge(result);
                }
            },
        );
        Self(batch)
    }
    /// Start or replace a batch. An empty selection clears the transfer.
    pub fn start(self, cx: &mut Ui<'b>, files: Vec<FileHandle>) {
        let total = files
            .iter()
            .try_fold(0u64, |sum, f| sum.checked_add(f.size()));
        let version = cx[self.0].version.wrapping_add(1);
        let state = if files.is_empty() {
            UploadState::Idle
        } else if total.is_none() {
            UploadState::Failed(FileError::Rejected)
        } else {
            UploadState::Running
        };
        cx[self.0] = Batch {
            version,
            files,
            total: total.unwrap_or(0),
            state,
            ..Batch::default()
        };
    }
    /// Stop and release all outstanding handles.
    pub fn cancel(self, cx: &mut Ui<'b>) {
        let batch = &mut cx[self.0];
        if matches!(batch.state, UploadState::Running | UploadState::Failed(_)) {
            batch.state = UploadState::Cancelled;
            batch.files.clear();
        }
    }
    /// Re-send an unacknowledged chunk. Use an idempotent transport.
    pub fn retry(self, cx: &mut Ui<'b>) {
        let batch = &mut cx[self.0];
        if matches!(
            batch.state,
            UploadState::Failed(FileError::Read | FileError::Transfer)
        ) {
            batch.version = batch.version.wrapping_add(1);
            batch.state = UploadState::Running;
        }
    }
    /// The current state for a live region.
    pub fn state(self, cx: &Ctx<'b>) -> UploadState {
        cx[self.0].state
    }
    /// The current file for UI feedback.
    pub fn current<'a>(self, cx: &'a Ctx<'b>) -> Option<&'a FileHandle> {
        let batch = &cx[self.0];
        batch.files.get(batch.index)
    }
    /// 0 to 100, directly suitable for Progress.
    pub fn percent(self, cx: &Ctx<'b>) -> f32 {
        let batch = &cx[self.0];
        if batch.state == UploadState::Complete {
            100.0
        } else {
            (batch.sent as f64 * 100.0 / batch.total.max(1) as f64) as f32
        }
    }
}
