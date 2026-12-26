//! Phones through the ADB server that already runs on this computer
//! (`packages/modules/adb/SERVICES.TXT` in Android's source). A request is its length in four hex
//! digits and its text; the answer begins with `OKAY`, or `FAIL` and a reason.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use super::{TICK, cancelled, wait};
use crate::answers;
use crate::command::Command;
use crate::phone::{Cancel, Found, Phone, PhoneId};

/// On the same computer.
const CONNECT: Duration = Duration::from_millis(500);
const SOON: Duration = Duration::from_secs(10);

fn connect(server: SocketAddr) -> io::Result<TcpStream> {
    let stream = TcpStream::connect_timeout(&server, CONNECT)?;
    stream.set_read_timeout(Some(TICK))?;
    stream.set_write_timeout(Some(TICK))?;
    stream.set_nodelay(true)?;
    Ok(stream)
}

fn fill(stream: &mut TcpStream, mut buffer: &mut [u8], cancel: Option<&Cancel>) -> io::Result<()> {
    while !buffer.is_empty() {
        let count = wait(SOON, cancel, || stream.read(buffer))?;
        if count == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        buffer = &mut buffer[count..];
    }
    Ok(())
}

fn send(
    stream: &mut TcpStream,
    mut bytes: &[u8],
    patience: Duration,
    cancel: Option<&Cancel>,
) -> io::Result<()> {
    while !bytes.is_empty() {
        let count = wait(patience, cancel, || stream.write(bytes))?;
        if count == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        bytes = &bytes[count..];
    }
    Ok(())
}

/// Four hex digits, then as many bytes.
fn text(stream: &mut TcpStream, cancel: Option<&Cancel>) -> io::Result<String> {
    let mut digits = [0; 4];
    fill(stream, &mut digits, cancel)?;
    let length = std::str::from_utf8(&digits)
        .ok()
        .and_then(|digits| usize::from_str_radix(digits, 16).ok())
        .ok_or_else(|| io::Error::other("not an ADB server"))?;
    let mut bytes = vec![0; length];
    fill(stream, &mut bytes, cancel)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn request(stream: &mut TcpStream, what: &str, cancel: Option<&Cancel>) -> io::Result<()> {
    let message = format!("{:04x}{what}", what.len());
    send(stream, message.as_bytes(), SOON, cancel)?;
    let mut status = [0; 4];
    fill(stream, &mut status, cancel)?;
    match &status {
        b"OKAY" => Ok(()),
        b"FAIL" => Err(io::Error::other(answers::clean(
            &text(stream, cancel)?,
            200,
        ))),
        _ => Err(io::Error::other("not an ADB server")),
    }
}

pub fn list(server: SocketAddr) -> io::Result<Vec<Found>> {
    let mut stream = connect(server)?;
    request(&mut stream, "host:devices-l", None)?;
    Ok(devices(&text(&mut stream, None)?))
}

/// `<serial> <state> [usb:<port>] [product:<x> model:<x> device:<x>] transport_id:<n>`
fn devices(answer: &str) -> Vec<Found> {
    let line = |line: &str| {
        let mut words = line.split_whitespace();
        let serial = answers::serial(words.next()?)?;
        let unauthorized = match words.next()? {
            "device" => false,
            "unauthorized" | "authorizing" => true,
            // Offline, in recovery, or not ours to open.
            _ => return None,
        };
        let model = words.find_map(|word| word.strip_prefix("model:"));
        Some(Found {
            id: PhoneId::Server(serial.to_owned()),
            name: answers::clean(&model.unwrap_or_default().replace('_', " "), 60),
            unauthorized,
        })
    };
    answer.lines().filter_map(line).collect()
}

pub struct Remote {
    server: SocketAddr,
    serial: String,
}

impl Remote {
    pub fn new(server: SocketAddr, serial: &str) -> Self {
        Self {
            server,
            serial: serial.to_owned(),
        }
    }
}

impl Phone for Remote {
    fn run(
        &mut self,
        command: &Command,
        input: &mut dyn Read,
        output: &mut dyn Write,
        cancel: &Cancel,
    ) -> io::Result<()> {
        let mut stream = connect(self.server)?;
        let some = Some(cancel);
        request(
            &mut stream,
            &format!("host:transport:{}", self.serial),
            some,
        )?;
        request(&mut stream, &format!("exec:{command}"), some)?;

        let mut buffer = vec![0; 256 * 1024];
        let mut unsent = None;
        loop {
            if cancel.is_cancelled() {
                return Err(cancelled());
            }
            let count = input.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            // A command that has seen enough closes its end; what it said is still to be read.
            let sent = send(&mut stream, &buffer[..count], command.patience(), some);
            if let Err(error) = sent {
                unsent = Some(error);
                break;
            }
        }
        let mut said = false;
        loop {
            match wait(command.patience(), some, || stream.read(&mut buffer)) {
                Ok(0) => break,
                Ok(count) => {
                    said = true;
                    output.write_all(&buffer[..count])?;
                }
                Err(error) => return Err(unsent.unwrap_or(error)),
            }
        }
        match unsent {
            Some(error) if !said => Err(error),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn reads_the_list() {
        let found = devices(
            "3A021FDH               device usb:1-2 product:shiba model:Pixel_8 device:shiba transport_id:1\n\
             emulator-5554          offline transport_id:2\n\
             R58N                   unauthorized usb:1-3 transport_id:3\n\
             ????????????           no permissions; see [http://x] usb:1-4\n\
             x';reboot              device\n\n",
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, PhoneId::Server("3A021FDH".into()));
        assert_eq!(found[0].name, "Pixel 8");
        assert!(!found[0].unauthorized && found[1].unauthorized);
    }

    type Answer = Box<dyn FnOnce(&mut TcpStream) + Send>;

    /// A server that answers one connection after another as told.
    fn serve(answers: Vec<Answer>) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || {
            for answer in answers {
                answer(&mut listener.accept().unwrap().0);
            }
        });
        address
    }

    fn expect(stream: &mut TcpStream, want: &str) {
        let mut bytes = vec![0; 4 + want.len()];
        stream.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, format!("{:04x}{want}", want.len()).as_bytes());
    }

    #[test]
    fn runs_a_command_with_input_and_output() {
        let server = serve(vec![Box::new(|stream| {
            expect(stream, "host:transport:R58N");
            stream.write_all(b"OKAY").unwrap();
            expect(stream, "exec:cmd package install-create -r -S 5");
            stream.write_all(b"OKAY").unwrap();
            let mut input = [0; 5];
            stream.read_exact(&mut input).unwrap();
            assert_eq!(&input, b"hello");
            // In two parts, with a pause longer than a tick.
            stream.write_all(b"Suc").unwrap();
            thread::sleep(TICK * 2);
            stream.write_all(b"cess").unwrap();
        })]);
        let mut output = Vec::new();
        Remote::new(server, "R58N")
            .run(
                &Command::Create(5),
                &mut &b"hello"[..],
                &mut output,
                &Cancel::default(),
            )
            .unwrap();
        assert_eq!(output, b"Success");
    }

    #[test]
    fn a_refusal_and_a_stranger_are_errors() {
        let server = serve(vec![
            Box::new(|stream| {
                expect(stream, "host:transport:gone");
                stream.write_all(b"FAIL0010device not found").unwrap();
            }),
            Box::new(|stream| {
                let _ = stream.write_all(b"HTTP/1.1 400 Bad Request");
            }),
        ]);
        let error = Remote::new(server, "gone")
            .run(
                &Command::About,
                &mut io::empty(),
                &mut Vec::new(),
                &Cancel::default(),
            )
            .unwrap_err();
        assert_eq!(error.to_string(), "device not found");
        assert!(list(server).is_err());
    }

    #[test]
    fn a_silent_phone_can_be_cancelled() {
        let server = serve(vec![Box::new(|stream| {
            stream.write_all(b"OKAYOKAY").unwrap();
            let _ = stream.read_to_end(&mut Vec::new());
        })]);
        let cancel = std::sync::Arc::new(Cancel::default());
        let other = cancel.clone();
        thread::spawn(move || {
            thread::sleep(TICK);
            assert!(other.cancel());
        });
        let mut phone = Remote::new(server, "x");
        let result = phone.run(&Command::About, &mut io::empty(), &mut Vec::new(), &cancel);
        assert_eq!(result.unwrap_err().to_string(), "cancelled");
    }
}
