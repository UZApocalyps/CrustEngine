//! Implémentation Windows de l'accès mémoire.
//!
//! Notions : un *handle* est un « ticket » opaque donné par Windows pour
//! manipuler un objet (ici un processus) ; il doit être fermé avec
//! `CloseHandle`, ce que fait `Drop`. Ce fichier est le seul à contenir du
//! code `unsafe` (appels à l'API Win32 via la crate `windows`).

use super::{MemoryRegion, ProcessMemory, Protection, RegionKind, RegionState};
use crate::process::{Arch, ModuleInfo, ProcessInfo};
use crate::{Error, Result};
use std::ffi::c_void;
use std::path::PathBuf;
use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE};
use windows::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, Process32FirstW, Process32NextW,
    MODULEENTRY32W, PROCESSENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Memory::{
    VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_FREE, MEM_IMAGE, MEM_MAPPED,
    MEM_RESERVE,
};
use windows::Win32::System::SystemInformation::IMAGE_FILE_MACHINE;
use windows::Win32::System::Threading::{
    IsWow64Process2, OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
};

const IMAGE_FILE_MACHINE_I386: u16 = 0x014c;

fn win_err(e: &windows::core::Error) -> Error {
    Error::Windows {
        code: e.code().0 as u32,
        message: e.message(),
    }
}

fn utf16_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Handle fermé automatiquement.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: le handle est valide (obtenu d'un appel réussi) et n'est
        // fermé qu'ici, une seule fois, car on possède la valeur.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn architecture(handle: HANDLE) -> Arch {
    let mut process_machine = IMAGE_FILE_MACHINE(0);
    // SAFETY: `handle` est valide ; le pointeur de sortie référence une
    // variable locale vivante ; le second pointeur optionnel est absent.
    let res = unsafe { IsWow64Process2(handle, &mut process_machine, None) };
    match res {
        Err(_) => Arch::Unknown,
        Ok(()) if process_machine.0 == IMAGE_FILE_MACHINE_I386 => Arch::X86,
        // Machine « inconnue » = pas WOW64 : processus natif (x64 pour nous).
        Ok(()) => Arch::X64,
    }
}

/// Énumère les processus du système.
pub fn list_processes() -> Result<Vec<ProcessInfo>> {
    // SAFETY: appel sans pointeur ; le résultat est encapsulé dans OwnedHandle.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .map(OwnedHandle)
        .map_err(|e| win_err(&e))?;
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut out = Vec::new();
    // SAFETY: snapshot valide ; `entry` est initialisée avec dwSize correct.
    let mut ok = unsafe { Process32FirstW(snap.0, &mut entry) }.is_ok();
    while ok {
        let pid = entry.th32ProcessID;
        out.push(ProcessInfo {
            pid,
            name: utf16_to_string(&entry.szExeFile),
            arch: arch_of_pid(pid),
        });
        // SAFETY: mêmes garanties que ci-dessus.
        ok = unsafe { Process32NextW(snap.0, &mut entry) }.is_ok();
    }
    Ok(out)
}

fn arch_of_pid(pid: u32) -> Arch {
    if pid == 0 {
        return Arch::Unknown;
    }
    // SAFETY: appel simple ; le handle éventuel est encapsulé et fermé par Drop.
    match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(h) => {
            let h = OwnedHandle(h);
            architecture(h.0)
        }
        Err(_) => Arch::Unknown,
    }
}

/// Processus ouvert ; possède son handle.
pub struct WindowsProcess {
    pid: u32,
    handle: OwnedHandle,
}

// SAFETY: un HANDLE de processus est une valeur opaque utilisable depuis
// n'importe quel thread ; ReadProcessMemory/WriteProcessMemory sont
// thread-safe côté noyau et nous n'avons aucun état mutable partagé.
unsafe impl Send for WindowsProcess {}
// SAFETY: voir ci-dessus ; toutes les méthodes prennent `&self` et ne
// modifient pas le handle.
unsafe impl Sync for WindowsProcess {}

impl WindowsProcess {
    pub fn open(pid: u32) -> Result<Self> {
        let access =
            PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_QUERY_INFORMATION;
        // SAFETY: appel sans pointeur ; le handle retourné est possédé.
        let h = unsafe { OpenProcess(access, false, pid) }.map_err(|e| {
            if e.code() == E_ACCESSDENIED {
                Error::AccessDenied { pid }
            } else if e.code().0 as u32 == 0x8007_0057 {
                // ERROR_INVALID_PARAMETER : PID inexistant.
                Error::ProcessNotFound(pid.to_string())
            } else {
                win_err(&e)
            }
        })?;
        Ok(Self {
            pid,
            handle: OwnedHandle(h),
        })
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn arch(&self) -> Arch {
        architecture(self.handle.0)
    }

    pub fn modules(&self) -> Result<Vec<ModuleInfo>> {
        // SAFETY: appel sans pointeur ; handle encapsulé.
        let snap =
            unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, self.pid) }
                .map(OwnedHandle)
                .map_err(|e| {
                    if e.code() == E_ACCESSDENIED {
                        Error::AccessDenied { pid: self.pid }
                    } else {
                        win_err(&e)
                    }
                })?;
        let mut entry = MODULEENTRY32W {
            dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32,
            ..Default::default()
        };
        let mut out = Vec::new();
        // SAFETY: snapshot valide ; `entry` initialisée avec dwSize correct.
        let mut ok = unsafe { Module32FirstW(snap.0, &mut entry) }.is_ok();
        while ok {
            out.push(ModuleInfo {
                name: utf16_to_string(&entry.szModule),
                base: entry.modBaseAddr as usize,
                size: entry.modBaseSize as usize,
                path: PathBuf::from(utf16_to_string(&entry.szExePath)),
            });
            // SAFETY: mêmes garanties que ci-dessus.
            ok = unsafe { Module32NextW(snap.0, &mut entry) }.is_ok();
        }
        Ok(out)
    }
}

impl ProcessMemory for WindowsProcess {
    fn regions(&self) -> Result<Vec<MemoryRegion>> {
        let mut out = Vec::new();
        let mut addr: usize = 0;
        loop {
            let mut mbi = MEMORY_BASIC_INFORMATION::default();
            // SAFETY: handle valide ; `mbi` est une structure locale dont on
            // passe la taille exacte.
            let n = unsafe {
                VirtualQueryEx(
                    self.handle.0,
                    Some(addr as *const c_void),
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if n == 0 {
                break; // fin de l'espace d'adresses
            }
            let base = mbi.BaseAddress as usize;
            let size = mbi.RegionSize;
            let state = match mbi.State.0 {
                s if s == MEM_COMMIT.0 => Some(RegionState::Commit),
                s if s == MEM_RESERVE.0 => Some(RegionState::Reserve),
                s if s == MEM_FREE.0 => None,
                _ => None,
            };
            if let Some(state) = state {
                let kind = match mbi.Type.0 {
                    t if t == MEM_IMAGE.0 => RegionKind::Image,
                    t if t == MEM_MAPPED.0 => RegionKind::Mapped,
                    _ => RegionKind::Private,
                };
                out.push(MemoryRegion {
                    base,
                    size,
                    protection: Protection::from_raw(mbi.Protect.0),
                    state,
                    kind,
                });
            }
            match base.checked_add(size) {
                Some(next) if next > addr && size > 0 => addr = next,
                _ => break,
            }
        }
        Ok(out)
    }

    fn read(&self, address: usize, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut read = 0usize;
        // SAFETY: handle valide ; `buf` est un tampon mutable valide de
        // `buf.len()` octets ; `read` est une variable locale.
        let res = unsafe {
            ReadProcessMemory(
                self.handle.0,
                address as *const c_void,
                buf.as_mut_ptr().cast::<c_void>(),
                buf.len(),
                Some(&mut read),
            )
        };
        match res {
            Ok(()) => Ok(read),
            // Lecture partielle (ERROR_PARTIAL_COPY) : on renvoie ce qui a été lu.
            Err(_) if read > 0 => Ok(read),
            Err(e) => Err(Error::ReadFailed {
                address,
                reason: e.message(),
            }),
        }
    }

    fn write(&self, address: usize, data: &[u8]) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        let mut written = 0usize;
        // SAFETY: handle valide ; `data` est un tampon valide de `data.len()`
        // octets lu uniquement ; `written` est une variable locale.
        let res = unsafe {
            WriteProcessMemory(
                self.handle.0,
                address as *const c_void,
                data.as_ptr().cast::<c_void>(),
                data.len(),
                Some(&mut written),
            )
        };
        match res {
            Ok(()) if written == data.len() => Ok(()),
            Ok(()) => Err(Error::PartialWrite {
                address,
                written,
                expected: data.len(),
            }),
            Err(_) if written > 0 => Err(Error::PartialWrite {
                address,
                written,
                expected: data.len(),
            }),
            Err(e) => Err(Error::WriteFailed {
                address,
                reason: e.message(),
            }),
        }
    }
}
