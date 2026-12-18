//! Runs Bluetooth work on a Tokio thread; the window talks to it through two channels.

use std::time::Duration;

use ipixel_bluetooth::{Bluetooth, DisplayAddress};
use ipixel_client::{DisplayClient, UploadProgress};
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
    Done(String),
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
    while let Some(request) = requests.recv().await {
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
                let progress_events = events.clone();
                let outcome = connected
                    .upload(kind, &data, target, move |progress| {
                        let _ = progress_events.try_send(Event::UploadProgress(progress));
                    })
                    .await;
                match outcome {
                    Ok(()) => report(Event::Done(done_message(kind, target))).await,
                    Err(error) => report(Event::Failed(error.to_string())).await,
                }
            }
        }
    }
    if let Some(connected) = client {
        let _ = connected.disconnect().await;
    }
}

fn done_message(kind: UploadKind, target: UploadTarget) -> String {
    let what = match kind {
        UploadKind::Image => "Image",
        UploadKind::Animation => "Animation",
        UploadKind::Text => "Texte",
    };
    match target {
        UploadTarget::Preview => format!("{what} affiché(e)"),
        UploadTarget::Stored(slot) => {
            format!("{what} enregistré(e) dans l'emplacement {}", slot.number())
        }
    }
}
