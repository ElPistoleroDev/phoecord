//! A phone's ADB interface on USB.

use std::io::{self, ErrorKind, Write};
use std::time::Duration;

use nusb::descriptors::TransferType;
use nusb::io::EndpointWrite;
use nusb::transfer::{Buffer, Bulk, Direction, In, Out};
use nusb::{DeviceInfo, Endpoint, InterfaceInfo, MaybeFuture};

use super::TICK;
use super::link::Wire;
use crate::phone::{Found, PhoneId};
use crate::{Problem, answers};

#[cfg(windows)]
mod winusb;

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

/// Whether Windows says with this code that another program holds the interface: WinUSB lets in
/// one at a time, and refuses the next with "access denied".
#[cfg(any(windows, test))]
fn is_held(code: u32) -> bool {
    const ERROR_ACCESS_DENIED: u32 = 5;
    const ERROR_SHARING_VIOLATION: u32 = 32;
    [ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION].contains(&code)
}

fn problem(error: &nusb::Error) -> Problem {
    #[cfg(windows)]
    if error.os_error().is_some_and(is_held) {
        return Problem::Busy;
    }
    match error.kind() {
        nusb::ErrorKind::Busy => Problem::Busy,
        nusb::ErrorKind::PermissionDenied | nusb::ErrorKind::Unsupported => {
            Problem::NoAccess(error.to_string())
        }
        _ => Problem::Gone(error.to_string()),
    }
}

/// Opens the phone. `way` becomes a line for a bug report: how it was opened, or what was in the
/// way. It never has the serial number.
pub fn open(
    wanted_port: &str,
    wanted_serial: &str,
    way: &mut String,
) -> Result<Box<dyn Wire>, Problem> {
    let info = devices()?
        .find(|device| port(device) == wanted_port && serial(device) == wanted_serial)
        .ok_or_else(|| Problem::Gone("it is not connected".into()))?;
    let number = info
        .interfaces()
        .find(is_adb)
        .map(InterfaceInfo::interface_number)
        .unwrap_or_default();
    *way = "USB, by nusb".into();
    let device = info.open().wait().map_err(|e| problem(&e))?;
    let interface = match device.claim_interface(number).wait() {
        Ok(interface) => interface,
        // nusb looks for the interface only below Windows' own driver for composite devices, and
        // Samsung has another there.
        #[cfg(windows)]
        Err(e) if e.kind() == nusb::ErrorKind::Unsupported => {
            let driver = info.driver().unwrap_or("no driver");
            *way = format!("USB, by WinUSB below {driver} (nusb: {e})");
            let pipes = winusb::open(info.instance_id(), number, way)?;
            return Ok(Box::new(Pipes::new(pipes)));
        }
        Err(e) => return Err(problem(&e)),
    };
    let bulk = |direction| {
        interface.descriptor().and_then(|descriptor| {
            descriptor
                .endpoints()
                .find(|e| e.transfer_type() == TransferType::Bulk && e.direction() == direction)
                .map(|e| e.address())
        })
    };
    let (Some(from), Some(to)) = (bulk(Direction::In), bulk(Direction::Out)) else {
        return Err(no_pipes());
    };
    let from = interface
        .endpoint::<Bulk, In>(from)
        .map_err(|e| problem(&e))?;
    let to = interface
        .endpoint::<Bulk, Out>(to)
        .map_err(|e| problem(&e))?;
    Ok(Box::new(Pipes::new(Nusb {
        from,
        to: to
            .writer(TRANSFER)
            .with_num_transfers(4)
            .with_write_timeout(WRITE_TIMEOUT),
    })))
}

fn no_pipes() -> Problem {
    Problem::Gone("its USB has no pipes for ADB".into())
}

/// The two bulk pipes of the interface. At most one transfer from the phone is on its way.
trait Bulks {
    /// The size of a packet from the phone.
    fn packet(&self) -> usize;
    /// Begins a transfer of up to `length` bytes, whole packets, from the phone.
    fn begin(&mut self, length: usize) -> io::Result<()>;
    /// What the transfer brought. `None` when it is not over after `patience`; it goes on then.
    fn finish(&mut self, patience: Duration) -> Option<io::Result<Vec<u8>>>;
    /// Sends all of `bytes` as one transfer, with an empty packet after a full last one, or the
    /// phone would wait for more.
    fn send(&mut self, bytes: &[u8]) -> io::Result<()>;
}

/// Never asks the phone for more than the packets the reader needs. A phone sends no empty packet
/// after a message that ends with a full one, so a longer transfer would wait for a message that
/// comes only after our answer to this one.
struct Pipes<B> {
    bulks: B,
    begun: bool,
    /// What came, and how much of it was taken.
    came: Vec<u8>,
    taken: usize,
}

impl<B: Bulks> Pipes<B> {
    fn new(bulks: B) -> Self {
        Self {
            bulks,
            begun: false,
            came: Vec::new(),
            taken: 0,
        }
    }
}

impl<B: Bulks> Wire for Pipes<B> {
    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.taken == self.came.len() {
            if !self.begun {
                let length = buffer.len().clamp(1, TRANSFER);
                self.bulks
                    .begin(length.next_multiple_of(self.bulks.packet()))?;
                self.begun = true;
            }
            let Some(result) = self.bulks.finish(TICK) else {
                return Err(ErrorKind::TimedOut.into());
            };
            self.begun = false;
            self.came = result?;
            self.taken = 0;
            if self.came.is_empty() {
                // An empty packet is not the end of anything.
                return Err(ErrorKind::Interrupted.into());
            }
        }
        let rest = &self.came[self.taken..];
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        self.taken += count;
        Ok(count)
    }

    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.bulks.send(bytes).map_err(|error| match error.kind() {
            // Not to be tried again: some of it may be on its way.
            ErrorKind::TimedOut => io::Error::other("the phone takes no data"),
            _ => error,
        })
    }
}

struct Nusb {
    from: Endpoint<Bulk, In>,
    to: EndpointWrite<Bulk>,
}

impl Bulks for Nusb {
    fn packet(&self) -> usize {
        self.from.max_packet_size()
    }

    fn begin(&mut self, length: usize) -> io::Result<()> {
        self.from.submit(Buffer::new(length));
        Ok(())
    }

    fn finish(&mut self, patience: Duration) -> Option<io::Result<Vec<u8>>> {
        let done = self.from.wait_next_complete(patience)?;
        Some(match done.status {
            Ok(()) => Ok(done.buffer.into_vec()),
            Err(e) => Err(e.into()),
        })
    }

    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.to.write_all(bytes)?;
        self.to.flush_end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A phone whose packets hold four bytes. A transfer ends when it is full or with a packet
    /// that is not.
    #[derive(Default)]
    struct Fake {
        packets: VecDeque<Vec<u8>>,
        asked: Vec<usize>,
        length: usize,
        came: Vec<u8>,
    }

    impl Fake {
        fn sends(&mut self, bytes: &[u8]) {
            self.packets.extend(bytes.chunks(4).map(<[u8]>::to_vec));
        }
    }

    impl Bulks for Fake {
        fn packet(&self) -> usize {
            4
        }

        fn begin(&mut self, length: usize) -> io::Result<()> {
            assert!(length > 0 && length.is_multiple_of(4));
            self.asked.push(length);
            self.length = length;
            Ok(())
        }

        fn finish(&mut self, _: Duration) -> Option<io::Result<Vec<u8>>> {
            loop {
                let packet = self.packets.pop_front()?;
                self.came.extend(&packet);
                if packet.len() < 4 || self.came.len() == self.length {
                    return Some(Ok(std::mem::take(&mut self.came)));
                }
            }
        }

        fn send(&mut self, _: &[u8]) -> io::Result<()> {
            Err(ErrorKind::TimedOut.into())
        }
    }

    fn receive(pipes: &mut Pipes<Fake>, length: usize) -> io::Result<Vec<u8>> {
        let mut buffer = vec![0; length];
        let count = pipes.receive(&mut buffer)?;
        buffer.truncate(count);
        Ok(buffer)
    }

    #[test]
    fn a_message_of_whole_packets_does_not_wait_for_the_next_one() {
        let mut pipes = Pipes::new(Fake::default());
        pipes.bulks.sends(b"12345678");
        assert_eq!(receive(&mut pipes, 8).unwrap(), b"12345678");
        assert_eq!(pipes.bulks.asked, [8]);
    }

    #[test]
    fn the_rest_of_a_packet_is_kept() {
        let mut pipes = Pipes::new(Fake::default());
        pipes.bulks.sends(b"123");
        assert_eq!(receive(&mut pipes, 1).unwrap(), b"1");
        assert_eq!(receive(&mut pipes, 9).unwrap(), b"23");
        assert_eq!(pipes.bulks.asked, [4]);
    }

    #[test]
    fn a_transfer_goes_on_after_a_wait() {
        let mut pipes = Pipes::new(Fake::default());
        pipes.bulks.sends(b"1234");
        let error = receive(&mut pipes, 7).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::TimedOut);
        pipes.bulks.sends(b"567");
        assert_eq!(receive(&mut pipes, 7).unwrap(), b"1234567");
        assert_eq!(pipes.bulks.asked, [8]);
    }

    #[test]
    fn an_empty_packet_is_not_the_end() {
        let mut pipes = Pipes::new(Fake::default());
        pipes.bulks.packets.push_back(Vec::new());
        pipes.bulks.sends(b"1");
        let error = receive(&mut pipes, 4).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Interrupted);
        assert_eq!(receive(&mut pipes, 4).unwrap(), b"1");
    }

    #[test]
    fn a_long_message_comes_in_pieces() {
        let mut pipes = Pipes::new(Fake::default());
        pipes.bulks.sends(&vec![7; TRANSFER + 4]);
        assert_eq!(receive(&mut pipes, TRANSFER + 4).unwrap().len(), TRANSFER);
        assert_eq!(receive(&mut pipes, 4).unwrap(), [7; 4]);
    }

    #[test]
    fn a_phone_that_takes_nothing_is_not_asked_again() {
        let error = Pipes::new(Fake::default()).send(b"1").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Other);
    }

    #[test]
    fn only_a_refusal_means_another_program() {
        assert!(is_held(5) && is_held(32));
        assert!(!is_held(2) && !is_held(31));
    }
}
