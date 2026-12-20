//! Call stacks of another thread of this process, read while that thread is suspended.
//!
//! While the thread is suspended nothing here allocates or takes a lock: it may hold the
//! heap lock or the loader lock. So names are looked up afterwards ([`Stacks::describe`]).
//!
//! Other threads unload DLLs at any time, so memory of a module known only from a module
//! list is never read. Unwind tables are read only from the images the suspended thread is
//! in or returns into: those stay loaded. Holding a reference to every listed module
//! instead would run a plugin's unload on this thread.

use std::{
    collections::HashSet,
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::{
            Debug::{
                CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, IMAGE_RUNTIME_FUNCTION_ENTRY,
                RtlVirtualUnwind, SYMBOL_INFOW, SYMFLAG_EXPORT, SYMOPT_UNDNAME, SymFromAddrW,
                SymInitializeW, SymRefreshModuleList, SymSetOptions, UNW_FLAG_NHANDLER,
            },
            ToolHelp::{
                CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW,
                TH32CS_SNAPMODULE,
            },
        },
        Memory::{
            MemoryRegionInfo, QueryVirtualMemoryInformation, WIN32_MEMORY_REGION_INFORMATION,
        },
        Threading::{
            GetCurrentProcess, GetCurrentProcessId, OpenThread, ResumeThread, SuspendThread,
            THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
        },
    },
};

const DEPTH: usize = 48;

#[repr(C, align(16))]
struct AlignedContext(CONTEXT);

struct Module {
    base: u64,
    size: u64,
    name: String,
}

pub struct Stacks {
    thread: HANDLE,
    modules: Vec<Module>,
    /// Addresses found in no module since the last [`Stacks::refresh`].
    unknown: HashSet<u64>,
    symbols: bool,
}

// The handle is only used by the thread that owns `Stacks`.
unsafe impl Send for Stacks {}

impl Stacks {
    pub fn open(thread_id: u32) -> Option<Self> {
        let access = THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION;
        let thread = unsafe { OpenThread(access, 0, thread_id) };
        (!thread.is_null()).then(|| Self {
            thread,
            modules: Vec::new(),
            unknown: HashSet::new(),
            symbols: false,
        })
    }

    /// Re-reads the names and the places of the loaded modules.
    pub fn refresh(&mut self) {
        self.unknown.clear();
        self.modules = Self::loaded();
    }

    /// Adds the modules loaded since [`refresh`](Self::refresh) when a frame is in none of
    /// the known ones. The unloaded ones stay, for the samples taken in them. An address
    /// asks once, because code outside any module stays unknown.
    pub fn learn(&mut self, frames: &[u64]) {
        let mut strange = false;
        for pc in frames {
            strange |= self.module(*pc).is_none() && self.unknown.insert(*pc);
        }
        if !strange {
            return;
        }
        let mut modules = Self::loaded();
        for old in std::mem::take(&mut self.modules) {
            let apart = |m: &Module| m.base + m.size <= old.base || old.base + old.size <= m.base;
            if modules.iter().all(apart) {
                modules.push(old);
            }
        }
        modules.sort_by_key(|m| m.base);
        self.modules = modules;
    }

    fn loaded() -> Vec<Module> {
        let mut modules = Vec::new();
        // Fails now and then while another thread loads or unloads a module.
        const TRIES: usize = 10;
        let Some(snapshot) = (0..TRIES)
            .map(|_| unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, GetCurrentProcessId()) })
            .find(|snapshot| *snapshot != INVALID_HANDLE_VALUE)
        else {
            return modules;
        };
        let mut entry: MODULEENTRY32W = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
        let mut more = unsafe { Module32FirstW(snapshot, &mut entry) } != 0;
        while more {
            let base = entry.modBaseAddr as u64;
            let end = entry.szModule.iter().position(|c| *c == 0).unwrap_or(0);
            modules.push(Module {
                base,
                size: entry.modBaseSize as u64,
                name: OsString::from_wide(&entry.szModule[..end])
                    .to_string_lossy()
                    .into_owned(),
            });
            more = unsafe { Module32NextW(snapshot, &mut entry) } != 0;
        }
        modules.sort_by_key(|m| m.base);
        unsafe { CloseHandle(snapshot) };
        modules
    }

    /// The thread's return addresses, innermost first; empty when it could not be read.
    pub fn sample(&self) -> Vec<u64> {
        let mut frames = [0u64; DEPTH];
        let mut context: AlignedContext = unsafe { std::mem::zeroed() };
        context.0.ContextFlags = CONTEXT_FULL_AMD64;
        if unsafe { SuspendThread(self.thread) } == u32::MAX {
            return Vec::new();
        }
        let mut depth = 0;
        if unsafe { GetThreadContext(self.thread, &mut context.0) } != 0 {
            depth = unsafe { unwind(&mut context.0, &mut frames) };
        }
        unsafe { ResumeThread(self.thread) };
        frames[..depth].to_vec()
    }

    fn module(&self, pc: u64) -> Option<&Module> {
        let index = self
            .modules
            .partition_point(|m| m.base <= pc)
            .checked_sub(1)?;
        let module = &self.modules[index];
        (pc < module.base + module.size).then_some(module)
    }

    /// `module!symbol` from debug info, otherwise `module+0x..`.
    pub fn describe(&mut self, pc: u64) -> String {
        let process = unsafe { GetCurrentProcess() };
        if !self.symbols {
            unsafe {
                // Deferred loading finds no symbols in the Rust executable's PDB, and
                // the PDB is found only beside the executable.
                SymSetOptions(SYMOPT_UNDNAME);
                let search: Option<Vec<u16>> = std::env::current_exe().ok().and_then(|exe| {
                    let folder = exe.parent()?.as_os_str().encode_wide();
                    Some(folder.chain([0]).collect())
                });
                let search = search.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());
                SymInitializeW(process, search, 1);
            }
            self.symbols = true;
        }
        let Some(module) = self.module(pc) else {
            return format!("{pc:#x}");
        };
        const NAME: usize = 512;
        #[repr(C, align(8))]
        struct Buffer(SYMBOL_INFOW, [u16; NAME]);
        let mut buffer: Buffer = unsafe { std::mem::zeroed() };
        buffer.0.SizeOfStruct = std::mem::size_of::<SYMBOL_INFOW>() as u32;
        buffer.0.MaxNameLen = NAME as u32;
        let mut displacement = 0;
        let found = unsafe { SymFromAddrW(process, pc, &mut displacement, &mut buffer.0) } != 0;
        // Export names of modules without debug info point at unrelated functions.
        if found && buffer.0.Flags & SYMFLAG_EXPORT == 0 {
            // `NameLen` is the whole name's length; a longer name is cut to the buffer.
            let length = (buffer.0.NameLen as usize).min(NAME - 1);
            let name = unsafe { std::slice::from_raw_parts(buffer.0.Name.as_ptr(), length) };
            let name = OsString::from_wide(name).to_string_lossy().into_owned();
            return format!("{}!{name}", module.name);
        }
        format!("{}+{:#x}", module.name, pc - module.base)
    }

    /// Lets [`describe`](Self::describe) see modules loaded since the last call.
    pub fn refresh_symbols(&self) {
        if self.symbols {
            unsafe { SymRefreshModuleList(GetCurrentProcess()) };
        }
    }
}

impl Drop for Stacks {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.thread) };
    }
}

/// Runs with the thread suspended: no allocation, no lock.
unsafe fn unwind(context: &mut CONTEXT, frames: &mut [u64; DEPTH]) -> usize {
    unsafe {
        let mut depth = 0;
        while depth < DEPTH && context.Rip != 0 {
            let pc = context.Rip;
            frames[depth] = pc;
            depth += 1;
            let Some(base) = image_base(pc) else { break };
            match function(base, pc) {
                Some(entry) => {
                    let mut handler = std::ptr::null_mut();
                    let mut frame = 0;
                    RtlVirtualUnwind(
                        UNW_FLAG_NHANDLER,
                        base,
                        pc,
                        entry,
                        context,
                        &mut handler,
                        &mut frame,
                        std::ptr::null_mut(),
                    );
                }
                // Only a leaf function has no unwind entry; its return address is on top.
                None if depth == 1 => {
                    context.Rip = *(context.Rsp as *const u64);
                    context.Rsp += 8;
                }
                None => break,
            }
        }
        depth
    }
}

/// Where the image holding `pc` is mapped now. `VirtualQuery` tells it too, but walks the
/// pages after `pc`, which takes longer than the rest of a sample.
fn image_base(pc: u64) -> Option<u64> {
    const MAPPED_IMAGE: u32 = 1 << 2;
    let mut region = WIN32_MEMORY_REGION_INFORMATION::default();
    let known = unsafe {
        QueryVirtualMemoryInformation(
            GetCurrentProcess(),
            pc as *const _,
            MemoryRegionInfo,
            (&raw mut region).cast(),
            std::mem::size_of::<WIN32_MEMORY_REGION_INFORMATION>(),
            std::ptr::null_mut(),
        )
    } != 0;
    let flags = unsafe { region.Anonymous.Flags };
    (known && flags & MAPPED_IMAGE != 0).then_some(region.AllocationBase as u64)
}

/// The exception directory of a mapped PE32+ image.
unsafe fn unwind_table(base: *const u8) -> (*const IMAGE_RUNTIME_FUNCTION_ENTRY, usize) {
    unsafe {
        let none = (std::ptr::null(), 0);
        if base.is_null() || *(base as *const u16) != 0x5a4d {
            return none;
        }
        let nt = base.add(*(base.add(0x3c) as *const u32) as usize);
        // "PE\0\0", then the 20-byte file header, then the PE32+ optional header.
        if *(nt as *const u32) != 0x4550 || *(nt.add(24) as *const u16) != 0x20b {
            return none;
        }
        let directories = *(nt.add(24 + 108) as *const u32);
        if directories <= 3 {
            return none;
        }
        let exception = nt.add(24 + 112 + 3 * 8);
        let (rva, size) = (
            *(exception as *const u32),
            *(exception.add(4) as *const u32),
        );
        if rva == 0 || size == 0 {
            return none;
        }
        (
            base.add(rva as usize) as *const IMAGE_RUNTIME_FUNCTION_ENTRY,
            size as usize / std::mem::size_of::<IMAGE_RUNTIME_FUNCTION_ENTRY>(),
        )
    }
}

/// The unwind entry covering `pc`; the table is sorted by start address.
unsafe fn function(base: u64, pc: u64) -> Option<*const IMAGE_RUNTIME_FUNCTION_ENTRY> {
    unsafe {
        let (functions, count) = unwind_table(base as *const u8);
        let rva = (pc - base) as u32;
        let (mut low, mut high) = (0, count);
        while low < high {
            let middle = (low + high) / 2;
            let entry = functions.add(middle);
            if rva < (*entry).BeginAddress {
                high = middle;
            } else if rva >= (*entry).EndAddress {
                low = middle + 1;
            } else {
                return Some(entry);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
