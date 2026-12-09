//! Reading and writing another process's memory.

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex};

pub trait Memory: Send {
    /// Base address of the module the address file's paths start from.
    fn base(&self) -> u64;
    fn read(&self, addr: u64, buf: &mut [u8]) -> io::Result<()>;
    fn write(&self, addr: u64, data: &[u8]) -> io::Result<()>;

    fn read_u64(&self, addr: u64) -> io::Result<u64> {
        let mut b = [0u8; 8];
        self.read(addr, &mut b)?;
        Ok(u64::from_le_bytes(b))
    }
}

/// In-memory stand-in for the game, for tests. Clones share the same bytes, so a test can
/// play the game while the client watches it. Unwritten bytes read as zero.
#[derive(Clone, Default)]
pub struct FakeMemory {
    bytes: Arc<Mutex<HashMap<u64, u8>>>,
}

impl FakeMemory {
    pub const BASE: u64 = 0x1_4000_0000;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn put(&self, addr: u64, data: &[u8]) {
        let mut m = self.bytes.lock().unwrap();
        for (i, b) in data.iter().enumerate() {
            m.insert(addr + i as u64, *b);
        }
    }

    pub fn get(&self, addr: u64, len: usize) -> Vec<u8> {
        let m = self.bytes.lock().unwrap();
        (0..len as u64)
            .map(|i| *m.get(&(addr + i)).unwrap_or(&0))
            .collect()
    }
}

impl Memory for FakeMemory {
    fn base(&self) -> u64 {
        Self::BASE
    }
    fn read(&self, addr: u64, buf: &mut [u8]) -> io::Result<()> {
        if addr == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "null pointer"));
        }
        buf.copy_from_slice(&self.get(addr, buf.len()));
        Ok(())
    }
    fn write(&self, addr: u64, data: &[u8]) -> io::Result<()> {
        if addr == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "null pointer"));
        }
        self.put(addr, data);
        Ok(())
    }
}

#[cfg(windows)]
pub use windows::GameProcess;

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::io;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, Process32FirstW, Process32NextW,
        MODULEENTRY32W, PROCESSENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ,
        PROCESS_VM_WRITE,
    };

    /// The running game, opened for reading and writing its memory.
    pub struct GameProcess {
        handle: HANDLE,
        base: u64,
        pub pid: u32,
        pub exe: String,
    }

    // The handle is only used through ReadProcessMemory/WriteProcessMemory, which are thread-safe.
    unsafe impl Send for GameProcess {}

    fn wide_to_string(w: &[u16]) -> String {
        let end = w.iter().position(|c| *c == 0).unwrap_or(w.len());
        String::from_utf16_lossy(&w[..end])
    }

    fn find_process(names: &[String]) -> Option<(u32, String)> {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut found = None;
            let mut ok = Process32FirstW(snap, &mut entry) != 0;
            while ok {
                let exe = wide_to_string(&entry.szExeFile);
                if names.iter().any(|n| n.eq_ignore_ascii_case(&exe)) {
                    found = Some((entry.th32ProcessID, exe));
                    break;
                }
                ok = Process32NextW(snap, &mut entry) != 0;
            }
            CloseHandle(snap);
            found
        }
    }

    fn module_base(pid: u32, module: &str) -> Option<u64> {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut entry: MODULEENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
            let mut found = None;
            let mut ok = Module32FirstW(snap, &mut entry) != 0;
            while ok {
                if wide_to_string(&entry.szModule).eq_ignore_ascii_case(module) {
                    found = Some(entry.modBaseAddr as u64);
                    break;
                }
                ok = Module32NextW(snap, &mut entry) != 0;
            }
            CloseHandle(snap);
            found
        }
    }

    impl GameProcess {
        /// Attach to the first running process among `names`. `module` defaults to its exe.
        pub fn attach(names: &[String], module: Option<&str>) -> io::Result<Self> {
            let (pid, exe) = find_process(names).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("jeu non lancé ({})", names.join(", ")),
                )
            })?;
            let base = module_base(pid, module.unwrap_or(&exe)).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "module du jeu introuvable")
            })?;
            let access = PROCESS_VM_READ
                | PROCESS_VM_WRITE
                | PROCESS_VM_OPERATION
                | PROCESS_QUERY_INFORMATION;
            let handle = unsafe { OpenProcess(access, 0, pid) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(GameProcess {
                handle,
                base,
                pid,
                exe,
            })
        }
    }

    impl Drop for GameProcess {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }

    impl super::Memory for GameProcess {
        fn base(&self) -> u64 {
            self.base
        }

        fn read(&self, addr: u64, buf: &mut [u8]) -> io::Result<()> {
            let mut done = 0usize;
            let ok = unsafe {
                ReadProcessMemory(
                    self.handle,
                    addr as *const c_void,
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len(),
                    &mut done,
                )
            };
            if ok == 0 || done != buf.len() {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        fn write(&self, addr: u64, data: &[u8]) -> io::Result<()> {
            let mut done = 0usize;
            let ok = unsafe {
                WriteProcessMemory(
                    self.handle,
                    addr as *const c_void,
                    data.as_ptr() as *const c_void,
                    data.len(),
                    &mut done,
                )
            };
            if ok == 0 || done != data.len() {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }
}
