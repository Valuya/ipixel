//! Runs Bluetooth work on a Tokio thread; the window talks to it through two channels.

use std::collections::VecDeque;
use std::time::Duration;

use ipixel_bluetooth::{Bluetooth, DisplayAddress};
use ipixel_client::{ClientResult, DisplayClient, UploadControl, UploadOutcome, UploadProgress};
use ipixel_protocol::command::Command;
use ipixel_protocol::panel::Panel;
use ipixel_protocol::text::GlyphFormat;
use ipixel_protocol::upload::{UploadKind, UploadTarget};
use tokio::sync::mpsc;

const SCAN_DURATION: Duration = Duration::from_secs(5);

/// What the window asks for.
pub enum Request {
    Scan,
    Connect(DisplayAddress),
    Disconnect,
    Send(Command),
    Upload {
        kind: UploadKind,
        data: Vec<u8>,
        target: UploadTarget,
    },
    /// Shows an animation now: its first frame at once (about a quarter of a second), then
    /// the whole GIF (seconds), which replaces the still frame once complete.
    ShowAnimation {
        first_frame: Vec<u8>,
        animation: Vec<u8>,
    },
}

#[derive(Debug, Clone)]
pub struct DisplaySummary {
    pub address: DisplayAddress,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct ConnectedDisplay {
    pub summary: DisplaySummary,
    pub panel: Panel,
    pub glyph_format: GlyphFormat,
    pub firmware_version: Option<u32>,
}

/// What the worker reports back.
pub enum Event {
    Scanning,
    Scanned(Vec<DisplaySummary>),
    Connecting(DisplaySummary),
    Connected(ConnectedDisplay),
    Disconnected,
    UploadProgress(UploadProgress),
    Uploaded {
        kind: UploadKind,
        target: UploadTarget,
    },
    /// The display shows a still preview while the whole animation is sent.
    StillPreviewShown,
    /// The animation runs on the display.
    AnimationShown,
    /// A newer change replaced the upload in progress.
    UploadStopped,
    Failed(String),
}

#[derive(Clone)]
pub struct SessionHandle {
    requests: mpsc::UnboundedSender<Request>,
}

impl SessionHandle {
    pub fn request(&self, request: Request) {
        if self.requests.send(request).is_err() {
            tracing::error!("the Bluetooth worker stopped");
        }
    }
}

/// Starts the worker thread.
pub fn start() -> (SessionHandle, async_channel::Receiver<Event>) {
    let (request_sender, request_receiver) = mpsc::unbounded_channel();
    let (event_sender, event_receiver) = async_channel::unbounded();
    std::thread::Builder::new()
        .name("bluetooth".to_owned())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = event_sender.send_blocking(Event::Failed(error.to_string()));
                    return;
                }
            };
            runtime.block_on(run(request_receiver, event_sender));
        })
        .expect("spawning the Bluetooth thread");
    (
        SessionHandle {
            requests: request_sender,
        },
        event_receiver,
    )
}

async fn run(mut requests: mpsc::UnboundedReceiver<Request>, events: async_channel::Sender<Event>) {
    let report = |event: Event| {
        let events = events.clone();
        async move {
            let _ = events.send(event).await;
        }
    };
    let bluetooth = match Bluetooth::open().await {
        Ok(bluetooth) => bluetooth,
        Err(error) => {
            report(Event::Failed(error.to_string())).await;
            return;
        }
    };
    let mut client: Option<DisplayClient> = None;
    let mut backlog: VecDeque<Request> = VecDeque::new();
    loop {
        let request = match backlog.pop_front() {
            Some(request) => request,
            None => match requests.recv().await {
                Some(request) => request,
                None => break,
            },
        };
        while let Ok(newer) = requests.try_recv() {
            backlog.push_back(newer);
        }
        let kind = superseded_kind(&request);
        if kind.is_some()
            && backlog
                .iter()
                .any(|waiting| superseded_kind(waiting) == kind)
        {
            // A newer one of the same kind is waiting: this one would be overwritten at once.
            continue;
        }
        match request {
            Request::Scan => {
                report(Event::Scanning).await;
                match bluetooth.scan(SCAN_DURATION).await {
                    Ok(displays) => {
                        let summaries = displays
                            .into_iter()
                            .map(|display| DisplaySummary {
                                address: display.address,
                                name: display.name,
                            })
                            .collect();
                        report(Event::Scanned(summaries)).await;
                    }
                    Err(error) => report(Event::Failed(error.to_string())).await,
                }
            }
            Request::Connect(address) => {
                if let Some(previous) = client.take() {
                    let _ = previous.disconnect().await;
                }
                report(Event::Connecting(DisplaySummary {
                    address: address.clone(),
                    name: address.to_string(),
                }))
                .await;
                match DisplayClient::connect(&bluetooth, &address).await {
                    Ok(connected) => {
                        report(Event::Connected(ConnectedDisplay {
                            summary: DisplaySummary {
                                address,
                                name: connected.display().name.clone(),
                            },
                            panel: connected.panel(),
                            glyph_format: connected.glyph_format(),
                            firmware_version: connected
                                .hardware_info()
                                .map(|info| info.microcontroller_version),
                        }))
                        .await;
                        client = Some(connected);
                    }
                    Err(error) => {
                        report(Event::Failed(error.to_string())).await;
                        report(Event::Disconnected).await;
                    }
                }
            }
            Request::Disconnect => {
                if let Some(previous) = client.take() {
                    let _ = previous.disconnect().await;
                }
                report(Event::Disconnected).await;
            }
            Request::Send(command) => {
                let Some(connected) = &client else {
                    report(Event::Failed("not connected".to_owned())).await;
                    continue;
                };
                if let Err(error) = connected.send(&command).await {
                    report(Event::Failed(error.to_string())).await;
                }
            }
            Request::Upload { kind, data, target } => {
                let Some(connected) = &client else {
                    report(Event::Failed("not connected".to_owned())).await;
                    continue;
                };
                let outcome = upload_unless_superseded(
                    connected,
                    LiveUpload {
                        kind,
                        data: &data,
                        target,
                    },
                    &mut requests,
                    &mut backlog,
                    &events,
                )
                .await;
                match outcome {
                    Ok(UploadOutcome::Completed) => report(Event::Uploaded { kind, target }).await,
                    Ok(UploadOutcome::Stopped) => report(Event::UploadStopped).await,
                    Err(error) => report(Event::Failed(error.to_string())).await,
                }
            }
            Request::ShowAnimation {
                first_frame,
                animation,
            } => {
                let Some(connected) = &client else {
                    report(Event::Failed("not connected".to_owned())).await;
                    continue;
                };
                let still = LiveUpload {
                    kind: UploadKind::Image,
                    data: &first_frame,
                    target: UploadTarget::Preview,
                };
                let whole = LiveUpload {
                    kind: UploadKind::Animation,
                    data: &animation,
                    target: UploadTarget::Preview,
                };
                let mut outcome = upload_unless_superseded(
                    connected,
                    still,
                    &mut requests,
                    &mut backlog,
                    &events,
                )
                .await;
                if let Ok(UploadOutcome::Completed) = outcome {
                    report(Event::StillPreviewShown).await;
                    outcome = upload_unless_superseded(
                        connected,
                        whole,
                        &mut requests,
                        &mut backlog,
                        &events,
                    )
                    .await;
                }
                match outcome {
                    Ok(UploadOutcome::Completed) => report(Event::AnimationShown).await,
                    Ok(UploadOutcome::Stopped) => report(Event::UploadStopped).await,
                    Err(error) => report(Event::Failed(error.to_string())).await,
                }
            }
        }
    }
    if let Some(connected) = client {
        let _ = connected.disconnect().await;
    }
}

/// Requests that a newer one of the same kind makes pointless.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Superseded {
    LivePreview,
    EqualizerFrame,
}

struct LiveUpload<'data> {
    kind: UploadKind,
    data: &'data [u8],
    target: UploadTarget,
}

/// Uploads, reporting progress; a live preview stops between chunks as soon as a newer
/// one arrives (it goes to the backlog, to run next).
async fn upload_unless_superseded(
    client: &DisplayClient,
    upload: LiveUpload<'_>,
    requests: &mut mpsc::UnboundedReceiver<Request>,
    backlog: &mut VecDeque<Request>,
    events: &async_channel::Sender<Event>,
) -> ClientResult<UploadOutcome> {
    let stoppable = upload.target == UploadTarget::Preview;
    client
        .upload(upload.kind, upload.data, upload.target, |progress| {
            let _ = events.try_send(Event::UploadProgress(progress));
            while let Ok(newer) = requests.try_recv() {
                backlog.push_back(newer);
            }
            let replaced = backlog
                .iter()
                .any(|waiting| superseded_kind(waiting) == Some(Superseded::LivePreview));
            if stoppable && replaced {
                UploadControl::Stop
            } else {
                UploadControl::Continue
            }
        })
        .await
}

fn superseded_kind(request: &Request) -> Option<Superseded> {
    match request {
        Request::ShowAnimation { .. } => Some(Superseded::LivePreview),
        Request::Upload {
            target: UploadTarget::Preview,
            ..
        } => Some(Superseded::LivePreview),
        Request::Send(Command::Equalizer { .. }) => Some(Superseded::EqualizerFrame),
        _ => None,
    }
}
