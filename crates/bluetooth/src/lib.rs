//! Finds iPixel Color displays through BlueZ and talks to them over GATT.
//!
//! The display exposes service `0x00FA`; commands are written to characteristic `0xFA02`
//! (write without response) and answers arrive as notifications on the other characteristic
//! of that service.

mod bluez;

use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::Connection;
use zbus::fdo::ObjectManagerProxy;
use zbus::zvariant::{OwnedObjectPath, Value};

use bluez::{AdapterProxy, DeviceProxy, GattCharacteristicProxy};

const BLUEZ_SERVICE: &str = "org.bluez";
const ADAPTER_INTERFACE: &str = "org.bluez.Adapter1";
const DEVICE_INTERFACE: &str = "org.bluez.Device1";
const CHARACTERISTIC_INTERFACE: &str = "org.bluez.GattCharacteristic1";

/// Every display advertises this name prefix.
const DISPLAY_NAME_MARKER: &str = "LED_BLE";
/// Manufacturer id of the displays' advertisement, as BlueZ reports it (bytes `54 52`).
const DISPLAY_MANUFACTURER_ID: u16 = 0x5254;
/// Second byte of that manufacturer data on every display (`r`).
const DISPLAY_MANUFACTURER_MARKER: u8 = 0x72;

const SERVICE_UUID: &str = "000000fa-0000-1000-8000-00805f9b34fb";
const WRITE_CHARACTERISTIC_UUID: &str = "0000fa02-0000-1000-8000-00805f9b34fb";
/// ATT header bytes subtracted from the MTU to get the largest write payload.
const ATT_WRITE_HEADER_LENGTH: u16 = 3;
/// The app never writes more than this (MTU 512 - 3).
const MAXIMUM_WRITE_PAYLOAD_LENGTH: u16 = 509;
/// Write payload used when BlueZ does not report an MTU (default LE MTU 23).
const DEFAULT_WRITE_PAYLOAD_LENGTH: u16 = 20;

const SERVICES_RESOLVED_TIMEOUT: Duration = Duration::from_secs(15);
const RECONNECT_SCAN_DURATION: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub enum BluetoothError {
    #[error("D-Bus: {0}")]
    Bus(#[from] zbus::Error),
    #[error("D-Bus: {0}")]
    Freedesktop(#[from] zbus::fdo::Error),
    #[error("no Bluetooth adapter found")]
    NoAdapter,
    #[error("the Bluetooth adapter is off")]
    AdapterOff,
    #[error("display {0} not found: scan first, and close the phone app")]
    DisplayNotFound(DisplayAddress),
    #[error("the display did not expose its services in time")]
    ServicesTimeout,
    #[error("the display has no characteristic {0}")]
    MissingCharacteristic(&'static str),
}

pub type BluetoothResult<T> = Result<T, BluetoothError>;

/// Bluetooth address of a display, as `AA:BB:CC:DD:EE:FF`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DisplayAddress(String);

impl DisplayAddress {
    pub fn new(address: impl Into<String>) -> Self {
        Self(address.into().to_uppercase())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DisplayAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A display seen during a scan.
#[derive(Debug, Clone)]
pub struct DiscoveredDisplay {
    pub address: DisplayAddress,
    pub name: String,
    /// Manufacturer data bytes after the company id, when advertised.
    pub manufacturer_data: Option<Vec<u8>>,
    device_path: OwnedObjectPath,
}

/// Access to the system's Bluetooth adapter.
pub struct Bluetooth {
    connection: Connection,
    adapter: AdapterProxy<'static>,
}

impl Bluetooth {
    /// Connects to BlueZ and picks the first adapter.
    pub async fn open() -> BluetoothResult<Self> {
        let connection = Connection::system().await?;
        let adapter_path = first_adapter_path(&connection).await?;
        let adapter = AdapterProxy::builder(&connection)
            .path(adapter_path)?
            .build()
            .await?;
        if !adapter.powered().await? {
            return Err(BluetoothError::AdapterOff);
        }
        Ok(Self {
            connection,
            adapter,
        })
    }

    /// Scans for `duration` and returns every display BlueZ knows of afterwards.
    pub async fn scan(&self, duration: Duration) -> BluetoothResult<Vec<DiscoveredDisplay>> {
        let mut filter = HashMap::new();
        filter.insert("Transport", Value::from("le"));
        filter.insert("DuplicateData", Value::from(false));
        self.adapter.set_discovery_filter(filter).await?;
        let already_discovering = self.adapter.discovering().await?;
        if !already_discovering {
            self.adapter.start_discovery().await?;
        }
        tokio::time::sleep(duration).await;
        if !already_discovering {
            self.adapter.stop_discovery().await?;
        }
        self.known_displays().await
    }

    /// Displays BlueZ currently knows of, without scanning.
    pub async fn known_displays(&self) -> BluetoothResult<Vec<DiscoveredDisplay>> {
        let object_manager = object_manager(&self.connection).await?;
        let managed_objects = object_manager.get_managed_objects().await?;
        let mut displays = Vec::new();
        for (device_path, interfaces) in managed_objects {
            if !interfaces
                .keys()
                .any(|interface| interface.as_str() == DEVICE_INTERFACE)
            {
                continue;
            }
            let device = DeviceProxy::builder(&self.connection)
                .path(device_path.clone())?
                .build()
                .await?;
            let name = device.name().await.unwrap_or_default();
            let manufacturer_data = display_manufacturer_data(&device).await;
            if !name.contains(DISPLAY_NAME_MARKER) && manufacturer_data.is_none() {
                continue;
            }
            displays.push(DiscoveredDisplay {
                address: DisplayAddress::new(device.address().await?),
                name,
                manufacturer_data,
                device_path,
            });
        }
        displays.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(displays)
    }

    /// Connects to a display found by [`Bluetooth::scan`] or [`Bluetooth::known_displays`].
    /// Scans first when BlueZ has forgotten the display (it drops unpaired devices).
    pub async fn connect(&self, address: &DisplayAddress) -> BluetoothResult<DisplayLink> {
        let find = |displays: Vec<DiscoveredDisplay>| {
            displays
                .into_iter()
                .find(|display| &display.address == address)
        };
        let display = match find(self.known_displays().await?) {
            Some(display) => display,
            None => find(self.scan(RECONNECT_SCAN_DURATION).await?)
                .ok_or_else(|| BluetoothError::DisplayNotFound(address.clone()))?,
        };
        DisplayLink::open(&self.connection, display).await
    }
}

/// An open GATT connection to one display.
pub struct DisplayLink {
    display: DiscoveredDisplay,
    device: DeviceProxy<'static>,
    write_characteristic: GattCharacteristicProxy<'static>,
    notify_characteristic: Option<GattCharacteristicProxy<'static>>,
    write_payload_length: usize,
    write_without_response: bool,
}

impl DisplayLink {
    async fn open(connection: &Connection, display: DiscoveredDisplay) -> BluetoothResult<Self> {
        let device = DeviceProxy::builder(connection)
            .path(display.device_path.clone())?
            .build()
            .await?;
        if !device.connected().await? {
            device.connect().await?;
        }
        wait_for_services(&device).await?;

        let (write_path, notify_path) = find_characteristics(connection, &display).await?;
        let write_characteristic = GattCharacteristicProxy::builder(connection)
            .path(write_path)?
            .build()
            .await?;
        let notify_characteristic = match notify_path {
            Some(path) => Some(
                GattCharacteristicProxy::builder(connection)
                    .path(path)?
                    .build()
                    .await?,
            ),
            None => None,
        };
        let flags = write_characteristic.flags().await?;
        // Like the app: writes with response (paced by the confirmations) when supported.
        let write_without_response = !flags.iter().any(|flag| flag == "write");
        let write_payload_length = match write_characteristic.maximum_transmission_unit().await {
            Ok(mtu) if mtu > ATT_WRITE_HEADER_LENGTH => {
                (mtu - ATT_WRITE_HEADER_LENGTH).min(MAXIMUM_WRITE_PAYLOAD_LENGTH)
            }
            _ => DEFAULT_WRITE_PAYLOAD_LENGTH,
        };
        let address = display.address.as_str();
        tracing::debug!(
            address,
            write_payload_length,
            write_without_response,
            "connected"
        );
        Ok(Self {
            display,
            device,
            write_characteristic,
            notify_characteristic,
            write_payload_length: usize::from(write_payload_length),
            write_without_response,
        })
    }

    pub fn display(&self) -> &DiscoveredDisplay {
        &self.display
    }

    /// Largest payload a single write can carry on this connection.
    pub fn write_payload_length(&self) -> usize {
        self.write_payload_length
    }

    /// Writes one GATT value. Callers split longer messages themselves.
    pub async fn write(&self, bytes: &[u8]) -> BluetoothResult<()> {
        let mut options = HashMap::new();
        let write_type = if self.write_without_response {
            "command"
        } else {
            "request"
        };
        options.insert("type", Value::from(write_type));
        self.write_characteristic
            .write_value(bytes, options)
            .await?;
        Ok(())
    }

    /// Starts notifications and forwards every value the display sends.
    pub async fn notifications(&self) -> BluetoothResult<mpsc::UnboundedReceiver<Vec<u8>>> {
        let (sender, receiver) = mpsc::unbounded_channel();
        let Some(characteristic) = self.notify_characteristic.clone() else {
            return Ok(receiver);
        };
        let mut changes = characteristic.receive_value_changed().await;
        characteristic.start_notify().await?;
        tokio::spawn(async move {
            while let Some(change) = changes.next().await {
                let Ok(value) = change.get().await else {
                    continue;
                };
                if sender.send(value).is_err() {
                    break;
                }
            }
        });
        Ok(receiver)
    }

    pub async fn disconnect(&self) -> BluetoothResult<()> {
        self.device.disconnect().await?;
        Ok(())
    }
}

async fn object_manager(connection: &Connection) -> BluetoothResult<ObjectManagerProxy<'static>> {
    Ok(ObjectManagerProxy::builder(connection)
        .destination(BLUEZ_SERVICE)?
        .path("/")?
        .build()
        .await?)
}

async fn first_adapter_path(connection: &Connection) -> BluetoothResult<OwnedObjectPath> {
    let managed_objects = object_manager(connection)
        .await?
        .get_managed_objects()
        .await?;
    let mut adapter_paths: Vec<OwnedObjectPath> = managed_objects
        .into_iter()
        .filter(|(_, interfaces)| {
            interfaces
                .keys()
                .any(|interface| interface.as_str() == ADAPTER_INTERFACE)
        })
        .map(|(path, _)| path)
        .collect();
    adapter_paths.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    adapter_paths
        .into_iter()
        .next()
        .ok_or(BluetoothError::NoAdapter)
}

async fn display_manufacturer_data(device: &DeviceProxy<'_>) -> Option<Vec<u8>> {
    let manufacturer_data = device.manufacturer_data().await.ok()?;
    let value = manufacturer_data.get(&DISPLAY_MANUFACTURER_ID)?;
    let bytes: Vec<u8> = value.try_clone().ok()?.try_into().ok()?;
    (bytes.get(1) == Some(&DISPLAY_MANUFACTURER_MARKER)).then_some(bytes)
}

async fn wait_for_services(device: &DeviceProxy<'_>) -> BluetoothResult<()> {
    if device.services_resolved().await? {
        return Ok(());
    }
    let mut changes = device.receive_services_resolved_changed().await;
    let waiting = async {
        while let Some(change) = changes.next().await {
            if change.get().await.unwrap_or(false) {
                return;
            }
        }
    };
    tokio::time::timeout(SERVICES_RESOLVED_TIMEOUT, waiting)
        .await
        .map_err(|_| BluetoothError::ServicesTimeout)
}

/// Returns the write characteristic and, when present, the notifying one of service 0x00FA.
async fn find_characteristics(
    connection: &Connection,
    display: &DiscoveredDisplay,
) -> BluetoothResult<(OwnedObjectPath, Option<OwnedObjectPath>)> {
    let managed_objects = object_manager(connection)
        .await?
        .get_managed_objects()
        .await?;
    let device_prefix = format!("{}/", display.device_path.as_str());
    let mut service_paths = Vec::new();
    let mut characteristics = Vec::new();
    for (path, interfaces) in &managed_objects {
        if !path.as_str().starts_with(&device_prefix) {
            continue;
        }
        for (interface, properties) in interfaces {
            let uuid = properties
                .get("UUID")
                .and_then(|value| value.downcast_ref::<String>().ok())
                .unwrap_or_default();
            match interface.as_str() {
                "org.bluez.GattService1" if uuid == SERVICE_UUID => {
                    service_paths.push(path.as_str().to_owned());
                }
                CHARACTERISTIC_INTERFACE => {
                    let flags: Vec<String> = properties
                        .get("Flags")
                        .and_then(|value| value.try_clone().ok())
                        .and_then(|value| value.try_into().ok())
                        .unwrap_or_default();
                    characteristics.push((path.clone(), uuid, flags));
                }
                _ => {}
            }
        }
    }
    let in_display_service = |path: &OwnedObjectPath| {
        service_paths
            .iter()
            .any(|service_path| path.as_str().starts_with(&format!("{service_path}/")))
    };
    let write_path = characteristics
        .iter()
        .find(|(path, uuid, _)| uuid == WRITE_CHARACTERISTIC_UUID && in_display_service(path))
        .map(|(path, _, _)| path.clone())
        .ok_or(BluetoothError::MissingCharacteristic(
            WRITE_CHARACTERISTIC_UUID,
        ))?;
    let notify_path = characteristics
        .iter()
        .find(|(path, _, flags)| {
            in_display_service(path) && flags.iter().any(|flag| flag == "notify")
        })
        .map(|(path, _, _)| path.clone());
    Ok((write_path, notify_path))
}
