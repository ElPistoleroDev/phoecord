//! ADB's own messages, as a phone speaks them over USB
//! (`packages/modules/adb/protocol.txt` in Android's source).
//!
//! A message is six little-endian words (command, two arguments, the length and the byte sum of
//! what follows, the command inverted) and up to `MAX_PAYLOAD` bytes. After the handshake one
//! stream at a time is opened, always to `exec:`; every piece of data in it is acknowledged before
//! the next one.

use std::io::{self, Read, Write};
use std::time::Duration;

use super::key::Key;
use super::{cancelled, wait};
use crate::Problem;
use crate::command::Command;
use crate::phone::{Cancel, Phone};

const HEADER: usize = 24;
const VERSION: u32 = 0x0100_0001;
const MAX_PAYLOAD: usize = 1 << 20;

const CNXN: u32 = u32::from_le_bytes(*b"CNXN");
const AUTH: u32 = u32::from_le_bytes(*b"AUTH");
const OPEN: u32 = u32::from_le_bytes(*b"OPEN");
const OKAY: u32 = u32::from_le_bytes(*b"OKAY");
const CLSE: u32 = u32::from_le_bytes(*b"CLSE");
const WRTE: u32 = u32::from_le_bytes(*b"WRTE");

const TOKEN: u32 = 1;
const SIGNATURE: u32 = 2;
const PUBLIC_KEY: u32 = 3;

/// For the phone's part of a handshake, and for the rest of a message that has begun.
const SOON: Duration = Duration::from_secs(10);
/// For the user to find the phone and allow this computer on it.
const PERSON: Duration = Duration::from_secs(90);
/// How much of an earlier connection's rest is skipped to find the first message.
const MAX_STALE: usize = 4 << 20;

/// The two USB pipes. Both calls give up with `TimedOut` after about a `TICK`; what was not moved
/// by then is not lost.
pub trait Wire {
    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<usize>;
    /// Sends all of `bytes` as one transfer.
    fn send(&mut self, bytes: &[u8]) -> io::Result<()>;
}

impl<W: Wire + ?Sized> Wire for Box<W> {
    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        (**self).receive(buffer)
    }

    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        (**self).send(bytes)
    }
}

struct Message {
    command: u32,
    first: u32,
    second: u32,
    data: Vec<u8>,
}

struct Head {
    command: u32,
    first: u32,
    second: u32,
    length: usize,
}

fn parse(header: &[u8; HEADER]) -> Option<Head> {
    let word = |i: usize| {
        let bytes = &header[i * 4..][..4];
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    };
    let length = usize::try_from(word(3)).ok()?;
    let command = word(0);
    let known = [CNXN, AUTH, OPEN, OKAY, CLSE, WRTE].contains(&command);
    (known && word(5) == !command && length <= MAX_PAYLOAD).then(|| Head {
        command,
        first: word(1),
        second: word(2),
        length,
    })
}

pub struct Link<W> {
    wire: W,
    /// The largest piece the phone takes.
    piece: usize,
    streams: u32,
    /// The header of the message that comes next, when it was read already.
    pending: Option<[u8; HEADER]>,
}

impl<W: Wire> Link<W> {
    /// The handshake. A phone that does not know the key asks its user.
    pub fn connect(wire: W, key: &Key, cancel: &Cancel) -> Result<Self, Problem> {
        let mut link = Self {
            wire,
            piece: 4096,
            streams: 0,
            pending: None,
        };
        let mut asked = false;
        link.handshake(key, cancel, &mut asked).map_err(|error| {
            if cancel.is_cancelled() {
                Problem::Cancelled
            } else if asked && error.kind() == io::ErrorKind::TimedOut {
                Problem::NotAuthorized
            } else {
                Problem::Gone(error.to_string())
            }
        })?;
        Ok(link)
    }

    fn handshake(&mut self, key: &Key, cancel: &Cancel, asked: &mut bool) -> io::Result<()> {
        self.send(CNXN, VERSION, MAX_PAYLOAD as u32, b"host::\0")?;
        self.skip_stale(cancel)?;
        let mut signed = false;
        loop {
            let patience = if *asked { PERSON } else { SOON };
            let message = self.receive(patience, Some(cancel))?;
            match message.command {
                CNXN => {
                    let most = usize::try_from(message.second).unwrap_or(MAX_PAYLOAD);
                    if most == 0 {
                        return Err(io::Error::other("the phone takes no data"));
                    }
                    self.piece = most.min(MAX_PAYLOAD);
                    return Ok(());
                }
                AUTH if message.first == TOKEN && !signed => {
                    if message.data.len() != 20 {
                        return Err(io::Error::other("an odd token from the phone"));
                    }
                    signed = true;
                    self.send(AUTH, SIGNATURE, 0, &key.sign(&message.data)?)?;
                }
                // It does not know the key yet.
                AUTH if message.first == TOKEN && !*asked => {
                    *asked = true;
                    self.send(AUTH, PUBLIC_KEY, 0, &key.public())?;
                }
                // Left over from an earlier connection, or a second token while the user thinks.
                _ => {}
            }
        }
    }

    /// Reads on until a handshake message begins and leaves it to be read: a program that was
    /// stopped in the middle of a transfer leaves the rest of it in the pipe.
    fn skip_stale(&mut self, cancel: &Cancel) -> io::Result<()> {
        let mut header = [0; HEADER];
        self.fill(&mut header, SOON, Some(cancel))?;
        for _ in 0..MAX_STALE {
            if parse(&header).is_some_and(|head| [CNXN, AUTH].contains(&head.command)) {
                self.pending = Some(header);
                return Ok(());
            }
            header.rotate_left(1);
            self.fill(&mut header[HEADER - 1..], SOON, Some(cancel))?;
        }
        Err(io::Error::other("the phone does not speak ADB"))
    }

    fn fill(
        &mut self,
        mut buffer: &mut [u8],
        patience: Duration,
        cancel: Option<&Cancel>,
    ) -> io::Result<()> {
        while !buffer.is_empty() {
            let count = wait(patience, cancel, || self.wire.receive(buffer))?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            buffer = &mut buffer[count..];
        }
        Ok(())
    }

    fn receive(&mut self, patience: Duration, cancel: Option<&Cancel>) -> io::Result<Message> {
        let header = match self.pending.take() {
            Some(header) => header,
            None => {
                let mut header = [0; HEADER];
                // Stopped only between messages, so that the next one is still found.
                self.fill(&mut header[..1], patience, cancel)?;
                self.fill(&mut header[1..], SOON, None)?;
                header
            }
        };
        let head = parse(&header).ok_or_else(|| io::Error::other("not an ADB message"))?;
        let mut data = vec![0; head.length];
        self.fill(&mut data, SOON, None)?;
        Ok(Message {
            command: head.command,
            first: head.first,
            second: head.second,
            data,
        })
    }

    fn send(&mut self, command: u32, first: u32, second: u32, data: &[u8]) -> io::Result<()> {
        let sum = data
            .iter()
            .fold(0, |sum: u32, b| sum.wrapping_add((*b).into()));
        let mut header = [0; HEADER];
        let words = [command, first, second, data.len() as u32, sum, !command];
        for (place, word) in header.chunks_mut(4).zip(words) {
            place.copy_from_slice(&word.to_le_bytes());
        }
        self.wire.send(&header)?;
        if data.is_empty() {
            return Ok(());
        }
        self.wire.send(data)
    }

    fn talk(
        &mut self,
        ids: (u32, u32),
        command: &Command,
        input: &mut dyn Read,
        output: &mut dyn Write,
        cancel: &Cancel,
    ) -> io::Result<()> {
        let (ours, theirs) = ids;
        let mut piece = vec![0; self.piece];
        let mut more = true;
        let mut acknowledged = true;
        loop {
            if more && acknowledged {
                if cancel.is_cancelled() {
                    return Err(cancelled());
                }
                let count = input.read(&mut piece)?;
                more = count > 0;
                if more {
                    self.send(WRTE, ours, theirs, &piece[..count])?;
                    acknowledged = false;
                }
                continue;
            }
            let message = self.receive(command.patience(), Some(cancel))?;
            if message.second != ours {
                // Of an earlier stream that was stopped.
                continue;
            }
            match message.command {
                OKAY => acknowledged = true,
                WRTE => {
                    output.write_all(&message.data)?;
                    self.send(OKAY, ours, theirs, &[])?;
                }
                CLSE => return Ok(()),
                _ => {}
            }
        }
    }
}

impl<W: Wire> Phone for Link<W> {
    fn run(
        &mut self,
        command: &Command,
        input: &mut dyn Read,
        output: &mut dyn Write,
        cancel: &Cancel,
    ) -> io::Result<()> {
        self.streams += 1;
        let ours = self.streams;
        self.send(OPEN, ours, 0, format!("exec:{command}\0").as_bytes())?;
        let theirs = loop {
            let message = self.receive(SOON, Some(cancel))?;
            match message.command {
                OKAY if message.second == ours => break message.first,
                CLSE if message.second == ours => {
                    return Err(io::Error::other("the phone does not run commands"));
                }
                _ => {}
            }
        };
        let result = self.talk((ours, theirs), command, input, output, cancel);
        // Closing is answered, or asked for when we stop early.
        let closed = self.send(CLSE, ours, theirs, &[]);
        result.and(closed)
    }
}

#[cfg(test)]
mod tests;
