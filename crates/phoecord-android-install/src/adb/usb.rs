//! A phone's ADB interface on USB.

use std::io::{self, ErrorKind, Read, Write};
use std::time::Duration;

use nusb::descriptors::TransferType;
use nusb::io::{EndpointRead, EndpointWrite};
use nusb::transfer::{Bulk, Direction, In, Out};
use nusb::{DeviceInfo, InterfaceInfo, MaybeFuture};

use super::TICK;
use super::link::Wire;
use crate::phone::{Found, PhoneId};
use crate::{Problem, answers};

/// How the interface of every phone with USB debugging on describes itself.
const ADB: (u8, u8, u8) = (0xFF, 0x42, 0x01);
const TRANSFER: usize = 256 * 1024;
/// A phone that takes nothing for this long is not there any more.
const WRITE_TIMEOUT: Duration = Duration::from_secs(20);

fn is_adb(interface: &&InterfaceInfo) -> bool {
    ADB == (
        interface.class(),
        interface.subclass(),
        interface.protocol(),
    )
}

/// The port, which stays the same as long as the phone is plugged in.
fn port(device: &DeviceInfo) -> String {
    let chain: Vec<String> = device.port_chain().iter().map(u8::to_string).collect();
    format!("{}/{}", device.bus_id(), chain.join("."))
}

fn serial(device: &DeviceInfo) -> &str {
    device
        .serial_number()
        .and_then(answers::serial)
        .unwrap_or_default()
}

fn devices() -> Result<impl Iterator<Item = DeviceInfo>, Problem> {
    let devices = nusb::list_devices().wait().map_err(|e| problem(&e))?;
    Ok(devices.filter(|device| device.interfaces().any(|i| is_adb(&i))))
}

pub fn list() -> Result<Vec<Found>, Problem> {
    let found = devices()?.map(|device| Found {
        id: PhoneId::Usb {
            port: port(&device),
            serial: serial(&device).to_owned(),
        },
        name: answers::clean(device.product_string().unwrap_or_default(), 60),
        unauthorized: false,
    });
    Ok(found.collect())
}

fn problem(error: &nusb::Error) -> Problem {
    match error.kind() {
        nusb::ErrorKind::Busy => Problem::Busy,
        nusb::ErrorKind::PermissionDenied | nusb::ErrorKind::Unsupported => {
            Problem::NoAccess(error.to_string())
        }
        _ => Problem::Gone(error.to_string()),
    }
}

pub fn open(wanted_port: &str, wanted_serial: &str) -> Result<Pipes, Problem> {
    let info = devices()?
        .find(|device| port(device) == wanted_port && serial(device) == wanted_serial)
        .ok_or_else(|| Problem::Gone("it is not connected".into()))?;
    let number = info
        .interfaces()
        .find(is_adb)
        .map(InterfaceInfo::interface_number)
        .unwrap_or_default();
    let device = info.open().wait().map_err(|e| problem(&e))?;
    let interface = device
        .claim_interface(number)
        .wait()
        .map_err(|e| problem(&e))?;
    let bulk = |direction| {
        interface.descriptor().and_then(|descriptor| {
            descriptor
                .endpoints()
                .find(|e| e.transfer_type() == TransferType::Bulk && e.direction() == direction)
                .map(|e| e.address())
        })
    };
    let (Some(from), Some(to)) = (bulk(Direction::In), bulk(Direction::Out)) else {
        return Err(Problem::Gone("its USB has no pipes for ADB".into()));
    };
    let from = interface
        .endpoint::<Bulk, In>(from)
        .map_err(|e| problem(&e))?;
    let to = interface
        .endpoint::<Bulk, Out>(to)
        .map_err(|e| problem(&e))?;
    Ok(Pipes {
        from: from
            .reader(TRANSFER)
            .with_num_transfers(4)
            .with_read_timeout(TICK),
        to: to
            .writer(TRANSFER)
            .with_num_transfers(4)
            .with_write_timeout(WRITE_TIMEOUT),
    })
}

pub struct Pipes {
    from: EndpointRead<Bulk>,
    to: EndpointWrite<Bulk>,
}

impl Wire for Pipes {
    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.from.read(buffer)
    }

    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        // With an empty packet after a full last one, or the phone would wait for more.
        self.to
            .write_all(bytes)
            .and_then(|()| self.to.flush_end())
            .map_err(|error| match error.kind() {
                // Not to be tried again: some of it may be on its way.
                ErrorKind::TimedOut => io::Error::other("the phone takes no data"),
                _ => error,
            })
    }
}
