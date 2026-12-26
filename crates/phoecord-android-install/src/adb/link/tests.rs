//! `Link` against a made-up phone that speaks ADB's messages over two channels.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;

use super::*;
use crate::adb::TICK;

struct Pipe {
    from: Receiver<Vec<u8>>,
    to: Sender<Vec<u8>>,
    rest: VecDeque<u8>,
}

impl Wire for Pipe {
    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.rest.is_empty() {
            match self.from.recv_timeout(TICK) {
                Ok(bytes) => self.rest.extend(bytes),
                Err(RecvTimeoutError::Timeout) => return Err(io::ErrorKind::TimedOut.into()),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(io::ErrorKind::NotConnected.into());
                }
            }
        }
        self.rest.read(buffer)
    }

    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.to
            .send(bytes.to_vec())
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}

/// The phone's end, which reuses `Link` for the messages themselves.
fn phone(play: impl FnOnce(&mut Link<Pipe>) + Send + 'static) -> Pipe {
    let (to_phone, from_computer) = channel();
    let (to_computer, from_phone) = channel();
    thread::spawn(move || {
        play(&mut Link {
            wire: Pipe {
                from: from_computer,
                to: to_computer,
                rest: VecDeque::new(),
            },
            piece: 0,
            streams: 0,
            pending: None,
        });
    });
    Pipe {
        from: from_phone,
        to: to_phone,
        rest: VecDeque::new(),
    }
}

fn next(link: &mut Link<Pipe>) -> Message {
    link.receive(SOON, None).unwrap()
}

fn key() -> Key {
    let dir = tempfile::tempdir().unwrap();
    Key::open_or_make(&dir.path().join("key")).unwrap()
}

fn greet(link: &mut Link<Pipe>, piece: u32) {
    let hello = next(link);
    assert_eq!((hello.command, hello.first), (CNXN, VERSION));
    link.send(CNXN, VERSION, piece, b"device::ro.product.name=x;\0")
        .unwrap();
}

#[test]
fn a_new_computer_is_allowed_by_the_user() {
    let pipe = phone(|link| {
        // The rest of a transfer nobody read.
        link.wire.send(b"rest of something WRTE").unwrap();
        next(link);
        for _ in 0..2 {
            link.send(AUTH, TOKEN, 0, &[9; 20]).unwrap();
        }
        let signed = next(link);
        assert_eq!((signed.command, signed.first), (AUTH, SIGNATURE));
        assert_eq!(signed.data.len(), 256);
        let public = next(link);
        assert_eq!((public.command, public.first), (AUTH, PUBLIC_KEY));
        thread::sleep(TICK * 2);
        link.send(CNXN, VERSION, 4096, b"device::\0").unwrap();
    });
    let link = Link::connect(pipe, &key(), &Cancel::default())
        .ok()
        .unwrap();
    assert_eq!(link.piece, 4096);
}

#[test]
fn waiting_for_the_user_can_be_cancelled() {
    let pipe = phone(|link| {
        for _ in 0..2 {
            next(link);
            link.send(AUTH, TOKEN, 0, &[9; 20]).unwrap();
        }
        next(link);
        thread::sleep(TICK * 20);
    });
    let cancel = std::sync::Arc::new(Cancel::default());
    let other = cancel.clone();
    let key = key();
    thread::spawn(move || {
        thread::sleep(TICK * 2);
        other.cancel();
    });
    let result = Link::connect(pipe, &key, &cancel);
    assert_eq!(result.err(), Some(Problem::Cancelled));
}

#[test]
fn a_phone_that_is_unplugged_is_gone() {
    let pipe = phone(|link| {
        next(link);
    });
    let result = Link::connect(pipe, &key(), &Cancel::default());
    assert!(matches!(result.err(), Some(Problem::Gone(_))));
}

#[test]
fn input_goes_in_pieces_and_output_comes_back() {
    let pipe = phone(|link| {
        greet(link, 4);
        let open = next(link);
        assert_eq!(open.command, OPEN);
        assert_eq!(open.data, b"exec:cmd package install-create -r -S 10\0");
        link.send(OKAY, 77, open.first, &[]).unwrap();
        let mut got = Vec::new();
        while got.len() < 10 {
            let piece = next(link);
            assert_eq!((piece.command, piece.second), (WRTE, 77));
            assert!(piece.data.len() <= 4);
            got.extend(piece.data);
            // Of a stream that is long closed.
            link.send(WRTE, 70, 99, b"stray").unwrap();
            link.send(OKAY, 77, open.first, &[]).unwrap();
        }
        assert_eq!(got, b"0123456789");
        link.send(WRTE, 77, open.first, b"Success").unwrap();
        assert_eq!(next(link).command, OKAY);
        link.send(CLSE, 77, open.first, &[]).unwrap();
        assert_eq!(next(link).command, CLSE);

        // A service it does not have.
        let open = next(link);
        link.send(CLSE, 0, open.first, &[]).unwrap();
    });
    let cancel = Cancel::default();
    let mut link = Link::connect(pipe, &key(), &cancel).ok().unwrap();
    let mut output = Vec::new();
    link.run(
        &Command::Create(10),
        &mut &b"0123456789"[..],
        &mut output,
        &cancel,
    )
    .unwrap();
    assert_eq!(output, b"Success");
    let refused = link.run(&Command::About, &mut io::empty(), &mut output, &cancel);
    assert!(refused.is_err());
}

#[test]
fn a_command_that_ends_early_still_says_why() {
    let pipe = phone(|link| {
        greet(link, 4);
        let ours = next(link).first;
        link.send(OKAY, 5, ours, &[]).unwrap();
        next(link);
        link.send(WRTE, 5, ours, b"Failure [X]").unwrap();
        link.send(CLSE, 5, ours, &[]).unwrap();
        next(link);
        next(link);
    });
    let cancel = Cancel::default();
    let mut link = Link::connect(pipe, &key(), &cancel).ok().unwrap();
    let mut output = Vec::new();
    link.run(
        &Command::Create(100),
        &mut &[0; 100][..],
        &mut output,
        &cancel,
    )
    .unwrap();
    assert_eq!(output, b"Failure [X]");
}

#[test]
fn an_impossible_length_is_refused() {
    let mut header = [0; HEADER];
    for (i, word) in [WRTE, 1, 1, MAX_PAYLOAD as u32 + 1, 0, !WRTE]
        .iter()
        .enumerate()
    {
        header[i * 4..][..4].copy_from_slice(&word.to_le_bytes());
    }
    assert!(parse(&header).is_none());
    header[12..16].copy_from_slice(&(MAX_PAYLOAD as u32).to_le_bytes());
    assert!(parse(&header).is_some());
    header[20] ^= 1;
    assert!(parse(&header).is_none());
}
