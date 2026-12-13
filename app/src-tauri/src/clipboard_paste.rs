//! Temporary clipboard transport. Snapshot all duplicable formats before changing anything.
use std::{ptr, thread, time::Duration};
use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HWND};
use windows_sys::Win32::Graphics::Gdi::{DeleteEnhMetaFile, DeleteMetaFile, DeleteObject};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, OpenClipboard, SetClipboardData, METAFILEPICT,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::System::Ole::{
    OleDuplicateData, CF_BITMAP, CF_ENHMETAFILE, CF_METAFILEPICT, CF_PALETTE, CF_UNICODETEXT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE};

struct Open;
impl Open {
    fn acquire(owner: HWND) -> Result<Self, String> {
        for _ in 0..15 {
            if unsafe { OpenClipboard(owner) } != 0 {
                return Ok(Self);
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err(
            "Otra aplicación mantiene ocupado el portapapeles; el texto sigue disponible en Vozbit"
                .into(),
        )
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

struct Format {
    id: u32,
    handle: HANDLE,
}
impl Drop for Format {
    fn drop(&mut self) {
        if self.handle.is_null() {
            return;
        }
        unsafe {
            match self.id as u16 {
                CF_BITMAP | CF_PALETTE => {
                    DeleteObject(self.handle);
                }
                CF_ENHMETAFILE => {
                    DeleteEnhMetaFile(self.handle);
                }
                CF_METAFILEPICT => {
                    let data = GlobalLock(self.handle).cast::<METAFILEPICT>();
                    if !data.is_null() {
                        DeleteMetaFile((*data).hMF);
                        GlobalUnlock(self.handle);
                    }
                    GlobalFree(self.handle);
                }
                _ => {
                    GlobalFree(self.handle);
                }
            }
        }
    }
}

pub(crate) struct ClipboardPaste {
    owner: HWND,
    previous: Vec<Format>,
    sequence: Option<u32>,
    keep: bool,
    published: bool,
    payload: Vec<u16>,
}

fn snapshot_formats() -> Result<Vec<Format>, String> {
    let mut previous = Vec::new();
    let mut format = 0;
    loop {
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            return Ok(previous);
        }
        let source = unsafe { GetClipboardData(format) };
        if source.is_null() {
            return Err("No se pudo conservar el portapapeles actual".into());
        }
        let copy = unsafe { OleDuplicateData(source, format as u16, GMEM_MOVEABLE) };
        if copy.is_null() {
            return Err("No se pudo conservar el formato actual del portapapeles; el texto sigue disponible en Vozbit".into());
        }
        previous.push(Format {
            id: format,
            handle: copy,
        });
        if previous.len() > 512 {
            return Err("El portapapeles contiene demasiados formatos para conservarlo".into());
        }
    }
}

impl ClipboardPaste {
    fn owns_payload(&self) -> bool {
        if unsafe { GetClipboardOwner() } != self.owner {
            return false;
        }
        let data = unsafe { GetClipboardData(CF_UNICODETEXT as u32) };
        if data.is_null() || unsafe { GlobalSize(data) } < self.payload.len() * 2 {
            return false;
        }
        let pointer = unsafe { GlobalLock(data).cast::<u16>() };
        if pointer.is_null() {
            return false;
        }
        let equal =
            unsafe { std::slice::from_raw_parts(pointer, self.payload.len()) } == self.payload;
        unsafe {
            GlobalUnlock(data);
        }
        equal
    }

    pub(crate) fn is_current(&mut self) -> bool {
        let Ok(open) = Open::acquire(self.owner) else {
            return false;
        };
        let equal = self.owns_payload();
        drop(open);
        if equal {
            self.sequence = Some(unsafe { GetClipboardSequenceNumber() });
        }
        equal
    }
    pub(crate) fn prepare(text: &str, keep: bool) -> Result<Self, String> {
        const STATIC: &[u16] = &[83, 84, 65, 84, 73, 67, 0];
        let owner = unsafe {
            CreateWindowExW(
                0,
                STATIC.as_ptr(),
                STATIC.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        if owner.is_null() {
            return Err("No se pudo preparar la entrega del texto".into());
        }
        let mut paste = Self {
            owner,
            previous: Vec::new(),
            sequence: None,
            keep,
            published: false,
            payload: Vec::new(),
        };
        let open = Open::acquire(owner)?;
        paste.previous = snapshot_formats()?;
        let units: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        paste.payload = units.clone();
        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) };
        if memory.is_null() {
            return Err("No hay memoria para entregar el texto".into());
        }
        let mut data = Format {
            id: CF_UNICODETEXT as u32,
            handle: memory,
        };
        let pointer = unsafe { GlobalLock(memory).cast::<u16>() };
        if pointer.is_null() {
            return Err("No se pudo preparar el texto completo".into());
        }
        unsafe {
            ptr::copy_nonoverlapping(units.as_ptr(), pointer, units.len());
            GlobalUnlock(memory);
        }
        if unsafe { EmptyClipboard() } == 0 {
            return Err("No se pudo preparar el portapapeles".into());
        }
        // From here Drop restores the snapshot on every error path.
        paste.sequence = Some(unsafe { GetClipboardSequenceNumber() });
        if unsafe { SetClipboardData(CF_UNICODETEXT as u32, memory) }.is_null() {
            drop(open);
            return Err("Windows no aceptó el texto completo".into());
        }
        data.handle = ptr::null_mut(); // Windows now owns the memory.
        paste.published = true;
        paste.sequence = Some(unsafe { GetClipboardSequenceNumber() });
        drop(open);
        // Closing can synthesize the standard text formats and advance the
        // sequence. Capture the published clipboard revision, not the open one.
        paste.sequence = Some(unsafe { GetClipboardSequenceNumber() });
        Ok(paste)
    }

    pub(crate) fn keep_payload(&mut self){self.keep=true;}

    pub(crate) fn restore(&mut self) -> Result<(), String> {
        let Some(_sequence) = self.sequence else {
            return Ok(());
        };
        if self.keep && self.published {
            self.sequence = None;
            return Ok(());
        }
        let _open = Open::acquire(self.owner)?;
        if !self.can_restore() {
            // Never overwrite something the user copied while the paste was in flight.
            self.sequence = None;
            return Ok(());
        }
        if unsafe { EmptyClipboard() } == 0 {
            return Err("No se pudo restaurar el portapapeles anterior".into());
        }
        self.sequence = None;
        for format in &mut self.previous {
            if unsafe { SetClipboardData(format.id, format.handle) }.is_null() {
                return Err("No se pudieron restaurar todos los formatos del portapapeles".into());
            }
            format.handle = ptr::null_mut();
        }
        Ok(())
    }

    fn can_restore(&self) -> bool {
        if self.published {
            self.owns_payload()
        } else {
            let owner = unsafe { GetClipboardOwner() };
            owner == self.owner
        }
    }
}

impl Drop for ClipboardPaste {
    fn drop(&mut self) {
        let _ = self.restore();
        unsafe {
            DestroyWindow(self.owner);
        }
    }
}

#[cfg(test)]
pub(crate) fn read_text_for_test() -> Option<String> {
    let _open = Open::acquire(ptr::null_mut()).ok()?;
    let data = unsafe { GetClipboardData(CF_UNICODETEXT as u32) };
    if data.is_null() {
        return None;
    }
    let count = unsafe { GlobalSize(data) } / 2;
    if count == 0 || count > 1_000_001 {
        return None;
    }
    let pointer = unsafe { GlobalLock(data).cast::<u16>() };
    if pointer.is_null() {
        return None;
    }
    let units = unsafe { std::slice::from_raw_parts(pointer, count) };
    let end = units.iter().position(|x| *x == 0).unwrap_or(count);
    let text = String::from_utf16_lossy(&units[..end]);
    unsafe {
        GlobalUnlock(data);
    }
    Some(text)
}
