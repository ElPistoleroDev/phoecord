//! The ADB interface through Windows' own WinUSB, for phones that `nusb` refuses.
//!
//! `nusb` (0.2.10) looks at the interfaces of a device only when the driver of the whole device is
//! Windows' `usbccgp`. Samsung's driver puts `dg_ssudbus` there. The ADB interface below it has
//! WinUSB all the same, and the class of device interfaces that Google's `adb` looks for, so that
//! it can be opened as `adb` opens it. This can go once nusb does it:
//! <https://github.com/kevinmehall/nusb/pull/193>.

use std::cell::UnsafeCell;
use std::ffi::{OsStr, c_void};
use std::fmt::Write;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Child, CM_Get_DevNode_PropertyW,
    CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CM_Get_Sibling,
    CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_CompatibleIds, DEVPKEY_Device_HardwareIds, DEVPKEY_Device_InstanceId,
    DEVPKEY_Device_Service,
};
use windows_sys::Win32::Devices::Usb::{
    PIPE_TRANSFER_TIMEOUT, SHORT_PACKET_TERMINATE, USB_INTERFACE_DESCRIPTOR, UsbdPipeTypeBulk,
    WINUSB_INTERFACE_HANDLE, WINUSB_PIPE_INFORMATION, WinUsb_Free, WinUsb_Initialize,
    WinUsb_QueryInterfaceSettings, WinUsb_QueryPipe, WinUsb_ReadPipe, WinUsb_SetPipePolicy,
    WinUsb_WritePipe,
};
use windows_sys::Win32::Foundation::{
    DEVPROPKEY, ERROR_IO_PENDING, FALSE, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    TRUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::core::GUID;

use super::{Bulks, WRITE_TIMEOUT, is_held, no_pipes};
use crate::Problem;

/// The class that ADB interfaces are registered under, in the drivers of Google and of the makers.
const ADB_CLASS: GUID = GUID::from_u128(0xF72FE0D4_CBCB_407D_8814_9ED673D0DD6B);

/// A device below the phone's, as Windows describes it.
#[derive(Debug, Default)]
struct Node {
    /// Its hardware and compatible IDs. They name the kind of device, never the single one.
    ids: Vec<String>,
    /// The driver.
    service: Option<String>,
    /// Where the ADB interface is opened.
    path: Option<Vec<u16>>,
}

impl Node {
    fn read(device: u32) -> Self {
        let mut ids = strings(device, &DEVPKEY_Device_HardwareIds);
        ids.extend(strings(device, &DEVPKEY_Device_CompatibleIds));
        let service = strings(device, &DEVPKEY_Device_Service);
        Self {
            ids,
            service: service.into_iter().next(),
            path: adb_path(device),
        }
    }

    fn has_number(&self, interface: u8) -> bool {
        self.ids.iter().find_map(|id| number(id)) == Some(interface)
    }

    fn looks_like_adb(&self) -> bool {
        let named = |id: &String| {
            let id = id.to_ascii_uppercase();
            id.ends_with("&ADB") || id.contains("CLASS_FF&SUBCLASS_42&PROT_01")
        };
        self.path.is_some() || self.ids.iter().any(named)
    }

    fn has_winusb(&self) -> bool {
        self.service
            .as_ref()
            .is_some_and(|s| s.eq_ignore_ascii_case("winusb"))
    }
}

/// The number of the USB interface in a hardware ID (`USB\VID_04E8&PID_6860&MI_03`).
fn number(id: &str) -> Option<u8> {
    let id = id.to_ascii_uppercase();
    let (_, number) = id.split_once("&MI_")?;
    u8::from_str_radix(number.get(..2)?, 16).ok()
}

/// Where to open the ADB interface of a phone whose own driver is `driver`.
fn choose<'a>(
    nodes: &'a [Node],
    driver: Option<&str>,
    interface: u8,
) -> Result<&'a [u16], Problem> {
    // The number is the surest, but a maker's driver need not give it, or may count in its own way.
    let node = nodes
        .iter()
        .find(|node| node.has_number(interface))
        .or_else(|| nodes.iter().find(|node| node.looks_like_adb()));
    let Some(node) = node else {
        return Err(match driver {
            Some(driver) => {
                Problem::NoAccess(format!("{driver} shows no interface for USB debugging"))
            }
            None => Problem::NoDriver("the phone has no driver".into()),
        });
    };
    if !node.has_winusb() {
        return Err(Problem::NoDriver(match &node.service {
            Some(service) => format!("USB debugging has the driver {service}, not WinUSB"),
            None => "USB debugging has no driver".into(),
        }));
    }
    node.path.as_deref().ok_or_else(|| {
        Problem::NoAccess("the driver for USB debugging does not say where to open it".into())
    })
}

/// For the line of a bug report: what is below the phone.
fn describe(nodes: &[Node]) -> String {
    let mut text = String::new();
    for node in nodes {
        let id = node.ids.first().map_or("no ID", String::as_str);
        let service = node.service.as_deref().unwrap_or("no driver");
        let adb = if node.path.is_some() { ", ADB" } else { "" };
        let _ = write!(text, "; {id}: {service}{adb}");
    }
    text
}

/// Opens interface number `interface` of the device with this instance ID.
pub fn open(instance_id: &OsStr, interface: u8, way: &mut String) -> Result<WinUsb, Problem> {
    let device = locate(instance_id).ok_or_else(|| Problem::Gone("it is not connected".into()))?;
    let nodes: Vec<Node> = children(device).map(Node::read).collect();
    way.push_str(&describe(&nodes));
    let driver = strings(device, &DEVPKEY_Device_Service);
    let path = choose(&nodes, driver.first().map(String::as_str), interface)?;
    WinUsb::open(path)
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

fn locate(instance_id: &OsStr) -> Option<u32> {
    let id = wide(instance_id);
    let mut device = 0;
    // SAFETY: `id` ends with a zero, and both pointers are valid for the call.
    let result = unsafe { CM_Locate_DevNodeW(&mut device, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
    (result == CR_SUCCESS).then_some(device)
}

fn children(device: u32) -> impl Iterator<Item = u32> {
    let mut first = 0;
    // SAFETY: the pointer is valid for the call; a device that is gone is an error, not a fault.
    let result = unsafe { CM_Get_Child(&mut first, device, 0) };
    std::iter::successors((result == CR_SUCCESS).then_some(first), |device| {
        let mut next = 0;
        // SAFETY: as above.
        let result = unsafe { CM_Get_Sibling(&mut next, *device, 0) };
        (result == CR_SUCCESS).then_some(next)
    })
}

/// A property that is a text or a list of them; empty when the device has none.
fn strings(device: u32, key: &DEVPROPKEY) -> Vec<String> {
    let mut buffer = [0u16; 2048];
    let mut size = size_of_val(&buffer) as u32;
    let mut kind = 0;
    // SAFETY: the buffer is valid for `size` bytes, and so are the other pointers for the call.
    let result = unsafe {
        CM_Get_DevNode_PropertyW(
            device,
            key,
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut size,
            0,
        )
    };
    if result != CR_SUCCESS {
        return Vec::new();
    }
    let length = (size as usize / 2).min(buffer.len());
    buffer[..length]
        .split(|c| *c == 0)
        .filter(|text| !text.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// The first path of the device in [`ADB_CLASS`], with a zero at its end.
fn adb_path(device: u32) -> Option<Vec<u16>> {
    let id = strings(device, &DEVPKEY_Device_InstanceId);
    let id = wide(OsStr::new(id.first()?));
    let present = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    let mut length = 0;
    // SAFETY: `id` ends with a zero, and all pointers are valid for the call.
    let result = unsafe {
        CM_Get_Device_Interface_List_SizeW(&mut length, &ADB_CLASS, id.as_ptr(), present)
    };
    if result != CR_SUCCESS {
        return None;
    }
    let mut list = vec![0u16; length as usize];
    // SAFETY: as above, and `list` is valid for `length` characters.
    let result = unsafe {
        CM_Get_Device_Interface_ListW(&ADB_CLASS, id.as_ptr(), list.as_mut_ptr(), length, present)
    };
    // Zero-terminated paths, and an empty one at the end.
    let end = list.iter().position(|c| *c == 0)?;
    if result != CR_SUCCESS || end == 0 {
        return None;
    }
    list.truncate(end + 1);
    Some(list)
}

fn check(result: i32) -> io::Result<()> {
    if result == FALSE {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn problem(error: &io::Error) -> Problem {
    const ERROR_FILE_NOT_FOUND: u32 = 2;
    match error.raw_os_error().map(i32::cast_unsigned) {
        Some(code) if is_held(code) => Problem::Busy,
        Some(ERROR_FILE_NOT_FOUND) => Problem::Gone(error.to_string()),
        _ => Problem::NoAccess(error.to_string()),
    }
}

/// WinUSB's own handle.
struct Interface(WINUSB_INTERFACE_HANDLE);

impl Interface {
    fn set(&self, pipe: u8, policy: u32, value: &[u8]) -> io::Result<()> {
        // SAFETY: the handle is open, and `value` is valid for its length.
        check(unsafe {
            WinUsb_SetPipePolicy(
                self.0,
                pipe,
                policy,
                value.len() as u32,
                value.as_ptr().cast::<c_void>(),
            )
        })
    }

    /// The bulk pipes.
    fn pipes(&self) -> io::Result<Vec<WINUSB_PIPE_INFORMATION>> {
        let mut settings = USB_INTERFACE_DESCRIPTOR::default();
        // SAFETY: the handle is open and the pointer valid for the call.
        check(unsafe { WinUsb_QueryInterfaceSettings(self.0, 0, &mut settings) })?;
        let mut pipes = Vec::new();
        for index in 0..settings.bNumEndpoints {
            let mut pipe = WINUSB_PIPE_INFORMATION::default();
            // SAFETY: as above.
            check(unsafe { WinUsb_QueryPipe(self.0, 0, index, &mut pipe) })?;
            if pipe.PipeType == UsbdPipeTypeBulk {
                pipes.push(pipe);
            }
        }
        Ok(pipes)
    }
}

impl Drop for Interface {
    fn drop(&mut self) {
        // SAFETY: the handle came from `WinUsb_Initialize` and is freed only here.
        unsafe { WinUsb_Free(self.0) };
    }
}

/// An open ADB interface.
pub struct WinUsb {
    // The order counts: WinUSB's handle goes before the file it was made from.
    interface: Interface,
    file: OwnedHandle,
    /// Set when the transfer from the phone is over.
    event: OwnedHandle,
    from: u8,
    to: u8,
    packet: usize,
    /// The transfer from the phone. While it is `pending`, Windows writes to `overlapped` and to
    /// `buffer`, and neither is touched here.
    pending: bool,
    overlapped: Box<UnsafeCell<OVERLAPPED>>,
    buffer: Vec<u8>,
}

impl WinUsb {
    fn open(path: &[u16]) -> Result<Self, Problem> {
        let file = open_file(path).map_err(|e| problem(&e))?;
        let mut handle = null_mut();
        // SAFETY: the file is open, for overlapped use as WinUSB wants it, and the pointer valid.
        check(unsafe { WinUsb_Initialize(file.as_raw_handle(), &mut handle) })
            .map_err(|e| problem(&e))?;
        let interface = Interface(handle);
        let pipes = interface.pipes().map_err(|e| problem(&e))?;
        // The highest bit of a pipe's number says that it comes from the device.
        let pipe = |from| pipes.iter().find(|p| (p.PipeId & 0x80 != 0) == from);
        let (Some(from), Some(to)) = (pipe(true), pipe(false)) else {
            return Err(no_pipes());
        };
        let packet = usize::from(from.MaximumPacketSize);
        if packet == 0 {
            return Err(no_pipes());
        }
        let timeout = WRITE_TIMEOUT.as_millis() as u32;
        interface
            .set(to.PipeId, PIPE_TRANSFER_TIMEOUT, &timeout.to_ne_bytes())
            // An empty packet after a full last one.
            .and_then(|()| interface.set(to.PipeId, SHORT_PACKET_TERMINATE, &[1]))
            .map_err(|e| problem(&e))?;
        Ok(Self {
            from: from.PipeId,
            to: to.PipeId,
            packet,
            event: event().map_err(|e| problem(&e))?,
            interface,
            file,
            pending: false,
            overlapped: Box::default(),
            buffer: Vec::new(),
        })
    }

    fn file(&self) -> HANDLE {
        self.file.as_raw_handle()
    }

    /// The end of the transfer: how many bytes came.
    fn result(&mut self, wait: bool) -> io::Result<usize> {
        let mut count = 0;
        // SAFETY: `overlapped` belongs to the transfer that was begun on this file.
        let result = check(unsafe {
            GetOverlappedResult(
                self.file(),
                self.overlapped.get(),
                &mut count,
                if wait { TRUE } else { FALSE },
            )
        });
        result.map(|()| count as usize)
    }
}

/// `path` ends with a zero.
fn open_file(path: &[u16]) -> io::Result<OwnedHandle> {
    assert_eq!(path.last(), Some(&0));
    // SAFETY: `path` ends with a zero; the other pointers may be null.
    let file = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            null_mut(),
        )
    };
    if file == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the handle is open and nobody else's.
    Ok(unsafe { OwnedHandle::from_raw_handle(file) })
}

fn event() -> io::Result<OwnedHandle> {
    // SAFETY: both pointers may be null. It is reset by hand, as overlapped transfers want it.
    let event = unsafe { CreateEventW(null(), TRUE, FALSE, null()) };
    if event.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the handle is open and nobody else's.
    Ok(unsafe { OwnedHandle::from_raw_handle(event) })
}

impl Bulks for WinUsb {
    fn packet(&self) -> usize {
        self.packet
    }

    fn begin(&mut self, length: usize) -> io::Result<()> {
        if self.pending {
            return Err(io::Error::other("the phone is being read already"));
        }
        self.buffer.clear();
        self.buffer.resize(length, 0);
        *self.overlapped.get_mut() = OVERLAPPED {
            hEvent: self.event.as_raw_handle(),
            ..Default::default()
        };
        // SAFETY: the handle is open. The buffer is valid for `length` bytes, and it and
        // `overlapped` stay where they are on the heap, untouched, until `finish` or `drop` has
        // seen the end of the transfer.
        let result = check(unsafe {
            WinUsb_ReadPipe(
                self.interface.0,
                self.from,
                self.buffer.as_mut_ptr(),
                length as u32,
                null_mut(),
                self.overlapped.get(),
            )
        });
        match result {
            Err(e) if e.raw_os_error() != Some(ERROR_IO_PENDING as i32) => Err(e),
            _ => {
                self.pending = true;
                Ok(())
            }
        }
    }

    fn finish(&mut self, patience: Duration) -> Option<io::Result<Vec<u8>>> {
        if !self.pending {
            return Some(Err(io::Error::other("the phone is not being read")));
        }
        // SAFETY: the event is open.
        match unsafe {
            WaitForSingleObject(self.event.as_raw_handle(), patience.as_millis() as u32)
        } {
            WAIT_OBJECT_0 => {}
            WAIT_TIMEOUT => return None,
            _ => return Some(Err(io::Error::last_os_error())),
        }
        let result = self.result(false);
        self.pending = false;
        Some(result.map(|count| {
            self.buffer.truncate(count);
            std::mem::take(&mut self.buffer)
        }))
    }

    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut count = 0;
        // SAFETY: the handle is open and `bytes` valid for its length. Without an OVERLAPPED the
        // call returns only when the transfer is over, at the latest after the pipe's timeout.
        check(unsafe {
            WinUsb_WritePipe(
                self.interface.0,
                self.to,
                bytes.as_ptr(),
                bytes.len() as u32,
                &mut count,
                null(),
            )
        })?;
        if count as usize != bytes.len() {
            return Err(io::Error::other("the phone took only a part"));
        }
        Ok(())
    }
}

impl Drop for WinUsb {
    fn drop(&mut self) {
        if self.pending {
            // SAFETY: the file is open and `overlapped` the transfer's. When it is over already,
            // there is nothing to cancel.
            unsafe { CancelIoEx(self.file(), self.overlapped.get()) };
            // Windows writes to the buffer until the transfer is over.
            let _ = self.result(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &[u16] = &[b'p' as u16, 0];

    fn node(ids: &[&str], service: &str, path: bool) -> Node {
        Node {
            ids: ids.iter().map(ToString::to_string).collect(),
            service: (!service.is_empty()).then(|| service.into()),
            path: path.then(|| PATH.to_vec()),
        }
    }

    fn others() -> Vec<Node> {
        vec![
            node(&[r"USB\VID_04E8&PID_6860&MI_00"], "WUDFWpdMtp", false),
            node(&[r"USB\VID_04E8&PID_6860&MI_01"], "ssudmdm", false),
        ]
    }

    #[test]
    fn finds_the_interface_by_its_number() {
        let mut nodes = others();
        nodes.push(node(
            &[r"USB\VID_04E8&PID_6860&REV_0504&MI_0a"],
            "WINUSB",
            true,
        ));
        assert_eq!(choose(&nodes, Some("dg_ssudbus"), 10), Ok(PATH));
    }

    #[test]
    fn the_number_goes_before_the_other_signs() {
        let mut nodes = vec![node(&[r"USB\VID_04E8&PID_6860&ADB"], "", false)];
        nodes.push(node(&[r"USB\VID_04E8&PID_6860&MI_03"], "WINUSB", true));
        assert_eq!(choose(&nodes, Some("dg_ssudbus"), 3), Ok(PATH));
        // Counted in another way, but the class of ADB says enough.
        nodes.remove(0);
        assert_eq!(choose(&nodes, Some("dg_ssudbus"), 5), Ok(PATH));
    }

    #[test]
    fn finds_the_interface_without_a_number() {
        for ids in [
            &[r"USB\VID_04E8&PID_6860&ADB"][..],
            &[r"USB\Unknown", r"USB\Class_ff&SubClass_42&Prot_01"],
            &[],
        ] {
            let mut nodes = others();
            nodes.push(node(ids, "WinUSB", true));
            assert_eq!(choose(&nodes, Some("dg_ssudbus"), 3), Ok(PATH), "{ids:?}");
        }
    }

    #[test]
    fn the_driver_is_missing_only_when_it_is() {
        let adb = [r"USB\VID_04E8&PID_6860&MI_03"];
        for service in ["", "libusbK"] {
            let nodes = [node(&adb, service, false)];
            let problem = choose(&nodes, Some("dg_ssudbus"), 3).unwrap_err();
            assert!(matches!(problem, Problem::NoDriver(_)), "{service}");
        }
        assert!(matches!(choose(&[], None, 3), Err(Problem::NoDriver(_))));
        let no_path = [node(&adb, "WINUSB", false)];
        for nodes in [&no_path[..], &others(), &[]] {
            let problem = choose(nodes, Some("dg_ssudbus"), 3).unwrap_err();
            assert!(matches!(problem, Problem::NoAccess(_)), "{nodes:?}");
        }
    }

    #[test]
    fn a_held_interface_is_not_a_missing_driver() {
        let of = |code| problem(&io::Error::from_raw_os_error(code));
        assert_eq!(of(5), Problem::Busy);
        assert!(matches!(of(2), Problem::Gone(_)));
        assert!(matches!(of(1), Problem::NoAccess(_)));
    }

    #[test]
    fn the_line_says_what_is_below_the_phone() {
        let nodes = [
            node(&[r"USB\VID_04E8&PID_6860&MI_03"], "WINUSB", true),
            node(&[], "", false),
        ];
        assert_eq!(
            describe(&nodes),
            r"; USB\VID_04E8&PID_6860&MI_03: WINUSB, ADB; no ID: no driver"
        );
    }

    /// Every Windows has devices below the root, with a driver or an ID; nothing is opened.
    #[test]
    fn reads_the_devices_of_this_computer() {
        let root = locate(OsStr::new(r"HTREE\ROOT\0")).unwrap();
        let nodes: Vec<Node> = children(root).map(Node::read).collect();
        assert!(nodes.iter().any(|n| n.service.is_some()));
        assert!(nodes.iter().any(|n| !n.ids.is_empty()));
        assert!(locate(OsStr::new(r"USB\NOT_THERE\0")).is_none());
    }

    #[test]
    fn a_path_that_is_gone_is_a_phone_that_is_gone() {
        let path = wide(OsStr::new(r"\\?\usb#not_there"));
        assert!(matches!(WinUsb::open(&path), Err(Problem::Gone(_))));
    }
}
