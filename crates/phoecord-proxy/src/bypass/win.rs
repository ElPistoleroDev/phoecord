//! What the bypass asks Windows: the running programs, the flow service, the router in use. Only
//! questions, and one start of PhoeCord's own service; nothing here needs an administrator.

use std::io;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_SERVICE_ALREADY_RUNNING, HANDLE, INVALID_HANDLE_VALUE, NO_ERROR,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetBestRoute2, GetIpNetEntry2, MIB_IPFORWARD_ROW2, MIB_IPNET_ROW2, ResolveIpNetEntry2,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, SOCKADDR_INET};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QUERY_SERVICE_CONFIGW, QueryServiceConfigW,
    QueryServiceStatusEx, SC_HANDLE, SC_MANAGER_CONNECT, SC_STATUS_PROCESS_INFO,
    SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS, SERVICE_START, SERVICE_STATUS_PROCESS,
    StartServiceW,
};

/// A running program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub parent: u32,
    /// The file's name, in lower case.
    pub name: String,
}

pub fn processes() -> io::Result<Vec<Process>> {
    struct Snapshot(HANDLE);
    impl Drop for Snapshot {
        fn drop(&mut self) {
            // SAFETY: the handle is the snapshot's, closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
    // SAFETY: no pointers; the handle is checked and closed by `Snapshot`.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let snapshot = Snapshot(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut out = Vec::new();
    // SAFETY: `entry` is writable and says its own size.
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while more {
        let name = &entry.szExeFile;
        let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        out.push(Process {
            parent: entry.th32ParentProcessID,
            name: String::from_utf16_lossy(&name[..len]).to_lowercase(),
        });
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    Ok(out)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// A service of this computer, open for questions.
struct Service {
    handle: SC_HANDLE,
}

impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: opened by `Service::open`, closed once.
        unsafe { CloseServiceHandle(self.handle) };
    }
}

impl Service {
    fn open(name: &str, access: u32) -> io::Result<Service> {
        // SAFETY: null names mean this computer and its active database; `name` ends with a zero.
        unsafe {
            let manager = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
            if manager.is_null() {
                return Err(io::Error::last_os_error());
            }
            let handle = OpenServiceW(manager, wide(name).as_ptr(), access);
            let error = io::Error::last_os_error();
            CloseServiceHandle(manager);
            if handle.is_null() {
                return Err(error);
            }
            Ok(Service { handle })
        }
    }

    /// Its process, 0 while it does not run.
    fn process(&self) -> io::Result<u32> {
        let mut status = SERVICE_STATUS_PROCESS::default();
        let mut needed = 0;
        // SAFETY: the buffer is `status` and its size is given.
        let ok = unsafe {
            QueryServiceStatusEx(
                self.handle,
                SC_STATUS_PROCESS_INFO,
                (&raw mut status).cast(),
                size_of::<SERVICE_STATUS_PROCESS>() as u32,
                &mut needed,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(status.dwProcessId)
    }

    /// The account it runs as.
    fn account(&self) -> io::Result<String> {
        // 8 KB is the most Windows answers with; the fields are pointers into the buffer.
        let mut buffer = vec![0u64; 1024];
        let mut needed = 0;
        // SAFETY: the buffer is aligned for the structure and its size is given; on success the
        // account's name is a zero-terminated string inside the buffer, which outlives its use.
        unsafe {
            let config: *mut QUERY_SERVICE_CONFIGW = buffer.as_mut_ptr().cast();
            if QueryServiceConfigW(self.handle, config, 8192, &mut needed) == 0 {
                return Err(io::Error::last_os_error());
            }
            let name = (*config).lpServiceStartName;
            if name.is_null() {
                return Ok(String::new());
            }
            let len = (0..256).take_while(|i| *name.add(*i) != 0).count();
            Ok(String::from_utf16_lossy(std::slice::from_raw_parts(
                name, len,
            )))
        }
    }
}

/// The process of the service `name`, 0 while it does not run.
pub fn service_process(name: &str) -> io::Result<u32> {
    Service::open(name, SERVICE_QUERY_STATUS)?.process()
}

/// Starts the service `name`; it may run already.
pub fn start_service(name: &str) -> io::Result<()> {
    let service = Service::open(name, SERVICE_START)?;
    // SAFETY: an open handle and no arguments.
    if unsafe { StartServiceW(service.handle, 0, std::ptr::null()) } != 0 {
        return Ok(());
    }
    match io::Error::last_os_error() {
        e if e.raw_os_error() == Some(ERROR_SERVICE_ALREADY_RUNNING as i32) => Ok(()),
        e => Err(e),
    }
}

/// Whether the process at the other end of `pipe` is the service `name`, running as SYSTEM. Any
/// program may make a pipe of that name; only an administrator can register a service, so the
/// service manager's word on its process settles it.
pub fn is_the_service(
    pipe: &impl std::os::windows::io::AsRawHandle,
    name: &str,
) -> io::Result<bool> {
    let mut server = 0;
    // SAFETY: an open pipe's handle and a writable number.
    if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut server) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let service = Service::open(name, SERVICE_QUERY_STATUS | SERVICE_QUERY_CONFIG)?;
    Ok(server != 0
        && service.process()? == server
        && service.account()?.eq_ignore_ascii_case("LocalSystem"))
}

/// What tells the network in use from others: its router's hardware address, or the adapter and
/// the next hop where there is none (a VPN). `None` without a way to the internet. Nothing is
/// sent, except the question for a router's address that Windows does not know yet.
pub fn network_traits() -> Option<Vec<u8>> {
    let mut to4 = SOCKADDR_INET::default();
    to4.Ipv4.sin_family = AF_INET;
    to4.Ipv4.sin_addr.S_un.S_addr = u32::from_ne_bytes([1, 1, 1, 1]);
    let mut to6 = SOCKADDR_INET::default();
    to6.Ipv6.sin6_family = AF_INET6;
    to6.Ipv6.sin6_addr.u.Byte = "2606:4700:4700::1111"
        .parse::<std::net::Ipv6Addr>()
        .ok()?
        .octets();
    [to4, to6].iter().find_map(|to| {
        let mut route = MIB_IPFORWARD_ROW2::default();
        let mut source = SOCKADDR_INET::default();
        // SAFETY: the addresses are initialised, the results writable; null and 0 leave the
        // choice of the adapter to Windows.
        let found = unsafe {
            GetBestRoute2(
                std::ptr::null(),
                0,
                std::ptr::null(),
                to,
                0,
                &mut route,
                &mut source,
            )
        };
        if found != NO_ERROR {
            return None;
        }
        let mut router = MIB_IPNET_ROW2 {
            Address: route.NextHop,
            InterfaceIndex: route.InterfaceIndex,
            InterfaceLuid: route.InterfaceLuid,
            ..Default::default()
        };
        // SAFETY: `router` names the neighbour and takes the answer.
        let hardware = unsafe {
            (GetIpNetEntry2(&mut router) == NO_ERROR && router.PhysicalAddressLength > 0)
                || (ResolveIpNetEntry2(&mut router, std::ptr::null()) == NO_ERROR
                    && router.PhysicalAddressLength > 0)
        };
        if hardware {
            let len = (router.PhysicalAddressLength as usize).min(router.PhysicalAddress.len());
            let address = &router.PhysicalAddress[..len];
            if address.iter().any(|b| *b != 0) {
                return Some(address.to_vec());
            }
        }
        // SAFETY: every byte of both unions was written by Windows or is zero.
        let (luid, hop) = unsafe {
            let hop = if route.NextHop.si_family == AF_INET {
                route
                    .NextHop
                    .Ipv4
                    .sin_addr
                    .S_un
                    .S_addr
                    .to_ne_bytes()
                    .to_vec()
            } else {
                route.NextHop.Ipv6.sin6_addr.u.Byte.to_vec()
            };
            (route.InterfaceLuid.Value.to_ne_bytes(), hop)
        };
        Some([&luid[..], &hop].concat())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_this_process() {
        let me = std::env::current_exe().unwrap();
        let name = me.file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(processes().unwrap().iter().any(|p| p.name == name));
    }

    #[test]
    fn asks_about_services() {
        // Every Windows has these two; the second runs as another account.
        assert_ne!(service_process("EventLog").unwrap(), 0);
        let open = |name| Service::open(name, SERVICE_QUERY_CONFIG).unwrap().account();
        assert!(
            open("Schedule")
                .unwrap()
                .eq_ignore_ascii_case("LocalSystem")
        );
        assert!(
            !open("EventLog")
                .unwrap()
                .eq_ignore_ascii_case("LocalSystem")
        );
        assert!(service_process("PhoeCordNoSuchService").is_err());
    }

    #[test]
    fn a_pipe_of_our_own_is_not_the_service() {
        use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};
        let name = format!(r"\\.\pipe\phoecord-bypass-test-{}", std::process::id());
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let _server = ServerOptions::new().create(&name).unwrap();
            let client = ClientOptions::new().open(&name).unwrap();
            assert!(!is_the_service(&client, "Schedule").unwrap());
            assert!(is_the_service(&client, "PhoeCordNoSuchService").is_err());
        });
    }

    #[test]
    fn the_network_stays_the_same() {
        assert_eq!(network_traits(), network_traits());
    }
}
