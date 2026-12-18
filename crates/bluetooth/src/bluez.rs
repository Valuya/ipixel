//! Typed proxies for the parts of the BlueZ D-Bus API this crate uses.

use std::collections::HashMap;

use zbus::zvariant::{ObjectPath, OwnedValue, Value};

#[zbus::proxy(interface = "org.bluez.Adapter1", default_service = "org.bluez")]
pub trait Adapter {
    fn start_discovery(&self) -> zbus::Result<()>;

    fn stop_discovery(&self) -> zbus::Result<()>;

    fn set_discovery_filter(&self, filter: HashMap<&str, Value<'_>>) -> zbus::Result<()>;

    fn remove_device(&self, device: &ObjectPath<'_>) -> zbus::Result<()>;

    #[zbus(property)]
    fn powered(&self) -> zbus::Result<bool>;

    #[zbus(property)]
    fn discovering(&self) -> zbus::Result<bool>;
}

#[zbus::proxy(interface = "org.bluez.Device1", default_service = "org.bluez")]
pub trait Device {
    fn connect(&self) -> zbus::Result<()>;

    fn disconnect(&self) -> zbus::Result<()>;

    #[zbus(property)]
    fn address(&self) -> zbus::Result<String>;

    #[zbus(property)]
    fn name(&self) -> zbus::Result<String>;

    #[zbus(property)]
    fn connected(&self) -> zbus::Result<bool>;

    #[zbus(property)]
    fn services_resolved(&self) -> zbus::Result<bool>;

    #[zbus(property, name = "ManufacturerData")]
    fn manufacturer_data(&self) -> zbus::Result<HashMap<u16, OwnedValue>>;
}

#[zbus::proxy(
    interface = "org.bluez.GattCharacteristic1",
    default_service = "org.bluez"
)]
pub trait GattCharacteristic {
    fn write_value(&self, value: &[u8], options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;

    fn start_notify(&self) -> zbus::Result<()>;

    fn stop_notify(&self) -> zbus::Result<()>;

    #[zbus(property, name = "UUID")]
    fn uuid(&self) -> zbus::Result<String>;

    #[zbus(property)]
    fn flags(&self) -> zbus::Result<Vec<String>>;

    #[zbus(property, name = "MTU")]
    fn maximum_transmission_unit(&self) -> zbus::Result<u16>;

    #[zbus(property)]
    fn value(&self) -> zbus::Result<Vec<u8>>;
}
