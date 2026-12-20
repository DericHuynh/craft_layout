//! File selection and transfer. Only a handle supplied by the host grants
//! read access. Names and MIME types (including a script's drop paths) do
//! not, and an accept filter is a UX hint, never a security check.
use super::{Button, Control, Ctx, Disable, DropZone, Prop, StyleRefinement, Styled, Ui, View};
use crate::rx::{Input, Text};
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::{future::Future, pin::Pin};

mod browser;
pub(crate) use browser::browser_pick;
pub(crate) use browser::{browser_files, finish_file_request, next_file_request};

/// Selection and transfer failures. Translate these at the UI boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FileError {
    /// The user dismissed the chooser or selected no files.
    Cancelled,
    /// The host has no picker, or supplied only a name.
    Unavailable,
    /// A file didn't match the requested MIME types or extensions.
    Rejected,
    /// Multiple files were supplied to a single-file trigger.
    Multiple,
    /// The file could not be read or changed size.
    Read,
    /// The application's transport rejected a chunk.
    Transfer,
}

/// A picker returns all selected handles in order or one explicit error.
pub type FileSelection = Result<Vec<FileHandle>, FileError>;
/// A platform picker, owned by the triggering view.
pub type FileDialog = Pin<Box<dyn Future<Output = FileSelection>>>;

/// Shared selection policy for a native dialog, browser input and drop.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileOptions {
    /// Allow selecting more than one file.
    pub multiple: bool,
    /// Extensions including a dot, MIME types, or MIME families such as image/*.
    pub accept: Vec<String>,
}

impl FileOptions {
    /// All files, one at a time.
    pub fn new() -> Self {
        Self::default()
    }
    /// Select any number at once.
    pub fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }
    /// Restrict selection to one of these types or extensions.
    pub fn accept(mut self, types: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.accept = types.into_iter().map(Into::into).collect();
        self
    }
    /// Test the complete selection. Avoid silently dropping part of a batch.
    pub fn validate(&self, files: Vec<FileHandle>) -> FileSelection {
        if files.is_empty() {
            return Err(FileError::Cancelled);
        }
        if !self.multiple && files.len() > 1 {
            return Err(FileError::Multiple);
        }
        if !self.accept.is_empty()
            && files.iter().any(|file| {
                !self.accept.iter().any(|rule| {
                    let rule = rule.trim();
                    if rule.starts_with('.') {
                        file.name()
                            .len()
                            .checked_sub(rule.len())
                            .and_then(|i| file.name().get(i..))
                            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(rule))
                    } else if let Some(group) = rule.strip_suffix("/*") {
                        group == "*"
                            || file
                                .mime()
                                .split_once('/')
                                .is_some_and(|(kind, _)| kind.eq_ignore_ascii_case(group))
                    } else {
                        !rule.is_empty() && rule.eq_ignore_ascii_case(file.mime())
                    }
                })
            })
        {
            return Err(FileError::Rejected);
        }
        Ok(files)
    }
}

/// A cheap clone of a user-selected file. Debug output omits paths and bytes.
#[derive(Clone)]
pub struct FileHandle(Rc<File>);
struct File {
    name: String,
    mime: String,
    size: u64,
    source: Source,
}
enum Source {
    Memory(Vec<u8>),
    Browser(browser::Lease),
    #[cfg(feature = "std")]
    Native(std::sync::Arc<std::sync::Mutex<std::fs::File>>),
}

impl PartialEq for FileHandle {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for FileHandle {}
impl core::fmt::Debug for FileHandle {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FileHandle")
            .field("size", &self.size())
            .finish_non_exhaustive()
    }
}

impl FileHandle {
    /// An in-memory file for generated data and tests.
    pub fn from_bytes(name: impl Into<String>, mime: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self(Rc::new(File {
            name: name.into(),
            mime: mime.into(),
            size: bytes.len() as u64,
            source: Source::Memory(bytes),
        }))
    }
    /// A desktop host's trusted path. Never construct this from a script's drop names.
    #[cfg(feature = "std")]
    pub fn from_path(
        path: impl Into<std::path::PathBuf>,
        mime: impl Into<String>,
    ) -> Result<Self, FileError> {
        let path = path.into();
        // Capture the selected file once. Reopening its path per chunk could
        // expose a replacement file during a large upload.
        if !path.is_file() {
            return Err(FileError::Read);
        }
        let file = std::fs::File::open(&path).map_err(|_| FileError::Read)?;
        let metadata = file.metadata().map_err(|_| FileError::Read)?;
        if !metadata.is_file() {
            return Err(FileError::Read);
        }
        let name = path
            .file_name()
            .ok_or(FileError::Read)?
            .to_string_lossy()
            .into_owned();
        Ok(Self(Rc::new(File {
            name,
            mime: mime.into(),
            size: metadata.len(),
            source: Source::Native(std::sync::Arc::new(std::sync::Mutex::new(file))),
        })))
    }
    /// The host-provided display name, never a path to open.
    pub fn name(&self) -> &str {
        &self.0.name
    }
    /// MIME type if known, otherwise empty.
    pub fn mime(&self) -> &str {
        &self.0.mime
    }
    /// File length in bytes at selection time.
    pub fn size(&self) -> u64 {
        self.0.size
    }
    /// Read a bounded byte range. Past the end returns an empty vector.
    pub async fn read_range(&self, offset: u64, limit: usize) -> Result<Vec<u8>, FileError> {
        let len = self.size().saturating_sub(offset).min(limit as u64) as usize;
        if len == 0 {
            return Ok(Vec::new());
        }
        let data = match &self.0.source {
            Source::Memory(data) => data[offset as usize..][..len].to_vec(),
            Source::Browser(file) => file.read(offset, len).await?,
            #[cfg(feature = "std")]
            Source::Native(file) => read_native(file.clone(), offset, len).await?,
        };
        if data.len() != len {
            return Err(FileError::Read);
        }
        Ok(data)
    }
    /// Read the entire file. Prefer read_range for large or untrusted input.
    pub async fn read(&self) -> Result<Vec<u8>, FileError> {
        self.read_range(0, self.size().try_into().map_err(|_| FileError::Read)?)
            .await
    }
}

// Keep filesystem I/O off the UI thread. The worker owns no UI state.
#[cfg(feature = "std")]
async fn read_native(
    file: std::sync::Arc<std::sync::Mutex<std::fs::File>>,
    offset: u64,
    len: usize,
) -> Result<Vec<u8>, FileError> {
    use core::task::{Poll, Waker};
    use std::io::{Read, Seek, SeekFrom};
    use std::sync::{Arc, Mutex};
    let shared = Arc::new(Mutex::new((None, None::<Waker>)));
    let worker = shared.clone();
    std::thread::Builder::new()
        .spawn(move || {
            let result = (|| {
                let mut file = file.lock().map_err(|_| FileError::Read)?;
                file.seek(SeekFrom::Start(offset))
                    .map_err(|_| FileError::Read)?;
                let mut data = Vec::new();
                data.try_reserve_exact(len).map_err(|_| FileError::Read)?;
                data.resize(len, 0);
                file.read_exact(&mut data).map_err(|_| FileError::Read)?;
                Ok(data)
            })();
            let wake = {
                let mut slot = worker.lock().unwrap();
                slot.0 = Some(result);
                slot.1.take()
            };
            if let Some(waker) = wake {
                waker.wake();
            }
        })
        .map_err(|_| FileError::Read)?;
    core::future::poll_fn(move |cx| {
        let mut slot = shared.lock().unwrap();
        if let Some(data) = slot.0.take() {
            return Poll::Ready(data);
        }
        slot.1 = Some(cx.waker().clone());
        Poll::Pending
    })
    .await
}

/// A standard Button opening the platform file chooser. With a drop zone,
/// both paths deliver the same validated handles through the same callback.
pub struct FileTrigger<'b> {
    button: Button<'b>,
    options: FileOptions,
    drop_label: Option<Text>,
    selected: Box<dyn Fn(&mut Ui<'b>, FileSelection) + 'b>,
    disabled: Option<Prop<'b, bool>>,
}
impl<'b> FileTrigger<'b> {
    /// A named picker. Cancellation is reported as FileError::Cancelled.
    pub fn new(label: impl Into<Text>, selected: impl Fn(&mut Ui<'b>, FileSelection) + 'b) -> Self {
        Self {
            button: Button::new(label),
            options: FileOptions::new(),
            drop_label: None,
            selected: Box::new(selected),
            disabled: None,
        }
    }
    /// Use the primary button treatment.
    pub fn primary(mut self) -> Self {
        self.button = self.button.primary();
        self
    }
    /// Draw the theme's icon next to the label.
    pub fn icon(mut self, icon: impl crate::components::IconKey) -> Self {
        self.button = self.button.icon(icon);
        self
    }
    /// Apply the same limits to the chooser and to drops.
    pub fn options(mut self, options: FileOptions) -> Self {
        self.options = options;
        self
    }
    /// Put the picker inside a named DropZone.
    pub fn drop_zone(mut self, label: impl Into<Text>) -> Self {
        self.drop_label = Some(label.into());
        self
    }
}
impl Styled for FileTrigger<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement {
        self.button.style_mut()
    }
}
impl Control for FileTrigger<'_> {
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId> {
        self.button.id_slot()
    }
}
impl<'b> Disable<'b> for FileTrigger<'b> {
    fn disabled_slot(&mut self) -> &mut Option<Prop<'b, bool>> {
        &mut self.disabled
    }
}
impl<'b> crate::rx::CapabilityTarget<'b> for FileTrigger<'b> {
    fn capabilities_mut(&mut self) -> &mut crate::rx::Capabilities<'b> {
        crate::rx::CapabilityTarget::capabilities_mut(&mut self.button)
    }
}
impl<'b> crate::rx::Focusable<'b> for FileTrigger<'b> {}
impl<'b> crate::rx::Pressable<'b> for FileTrigger<'b> {}

impl<'b> crate::rx::Component<'b> for FileTrigger<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        use crate::rx::collection::dnd::DropOperation;
        let FileTrigger {
            button,
            options,
            selected,
            disabled,
            drop_label,
        } = self;
        let disabled = cx.disabled_flag(disabled);
        let busy = cx.input(false);
        let blocked = move |cx: &Ctx<'b>| disabled.holds(cx) || cx[busy];
        let selected = &**cx.alloc(selected);
        let options = &*cx.alloc(options);
        let trigger = cx.node_ref();
        let button = button
            .node_ref(trigger)
            .disabled(blocked)
            .on_click(move |cx| {
                if blocked(cx) {
                    return;
                }
                cx[busy] = true;
                let dialog = crate::platform::platform().pick_files(options.clone());
                cx.task(dialog, move |cx, result| {
                    cx[busy] = false;
                    if !disabled.holds(cx) {
                        selected(cx, result.and_then(|files| options.validate(files)));
                        // Disabling the control while the picker was open may
                        // have cleared focus. Respect any focus the app moved.
                        cx.on_settled(move |cx| {
                            if !blocked(cx)
                                && crate::graph::with(|g| g.focus.focused.is_none())
                                    == Some(true)
                                && let Some(node) = cx[trigger]
                            {
                                node.focus();
                            }
                        });
                    }
                });
            });
        let Some(label) = drop_label else {
            return View::from(button);
        };
        DropZone::new(label)
            .disabled(blocked)
            .drop_operation(|_, offer| {
                if offer.has_files {
                    DropOperation::Copy
                } else {
                    DropOperation::Cancel
                }
            })
            .on_drop(move |cx, drop| {
                if blocked(cx) || drop.items.files.is_empty() {
                    return;
                }
                selected(
                    cx,
                    if drop.items.handles.is_empty() {
                        Err(FileError::Unavailable)
                    } else {
                        options.validate(drop.items.handles.clone())
                    },
                );
            })
            .child(button)
            .into()
    }
}

mod upload;
pub use upload::{Upload, UploadChunk, UploadState};
