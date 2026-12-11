use serde::Serialize;
use std::hash::{Hash, Hasher};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Ole::{
    SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationTextPattern, IUIAutomationValuePattern,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_TextPatternId, UIA_ValuePatternId,
    UIA_CONTROLTYPE_ID,
};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    VK_CONTROL, VK_MENU, VK_SHIFT, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, SendMessageTimeoutW, SetForegroundWindow,
    ShowWindow, GUITHREADINFO, SMTO_ABORTIFHUNG, SW_RESTORE, WM_GETTEXT, WM_GETTEXTLENGTH,
    WM_PASTE,
};

#[derive(Clone, Copy)]
pub struct DeliveryTarget {
    hwnd: usize,
    pid: u32,
    focus: usize,
    caret: usize,
    title_hash: Option<u64>,
    text_element: Option<u64>,
}
pub fn process_id(target: Option<DeliveryTarget>) -> Option<u32> {
    target.map(|t| t.pid)
}
pub fn window_center(target: DeliveryTarget) -> Option<(i32, i32)> {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetWindowRect(target.hwnd as _, &mut rect) } == 0 {
        return None;
    }
    Some((
        rect.left + (rect.right - rect.left) / 2,
        rect.top + (rect.bottom - rect.top) / 2,
    ))
}

fn gui_thread_info() -> Option<GUITHREADINFO> {
    let mut info: GUITHREADINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    if unsafe { GetGUIThreadInfo(0, &mut info) } != 0 {
        Some(info)
    } else {
        None
    }
}

fn title_hash(hwnd: usize) -> Option<u64> {
    let mut title = [0u16; 512];
    let length = unsafe { GetWindowTextW(hwnd as _, title.as_mut_ptr(), title.len() as i32) };
    if length <= 0 {
        return None;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    title[..length as usize].hash(&mut hasher);
    Some(hasher.finish())
}

struct ComApartment;

impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct TextFocusProbe {
    // Fields are dropped in declaration order: release UI Automation before COM.
    automation: IUIAutomation,
    _com: ComApartment,
}

impl TextFocusProbe {
    fn new() -> Option<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()? };
        let com = ComApartment;
        let automation =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()? };
        Some(Self {
            automation,
            _com: com,
        })
    }

    fn focused_edit_id(&self, pid: u32) -> Option<u64> {
        let element = unsafe { self.automation.GetFocusedElement().ok()? };
        let control_type = unsafe { element.CurrentControlType().ok()? };
        if unsafe { element.CurrentProcessId().ok()? } != pid as i32
            || !supported_text_control(control_type)
            || !unsafe { element.CurrentIsKeyboardFocusable().ok()?.as_bool() }
            || unsafe { element.CurrentIsPassword().ok()?.as_bool() }
        {
            return None;
        }
        let array = unsafe { element.GetRuntimeId().ok()? };
        let result = (|| {
            let first = unsafe { SafeArrayGetLBound(array, 1).ok()? };
            let last = unsafe { SafeArrayGetUBound(array, 1).ok()? };
            if last < first || last - first > 64 {
                return None;
            }
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            pid.hash(&mut hasher);
            for index in first..=last {
                let mut value = 0_i32;
                unsafe { SafeArrayGetElement(array, &index, &mut value as *mut _ as *mut _).ok()? };
                value.hash(&mut hasher);
            }
            Some(hasher.finish())
        })();
        let _ = unsafe { SafeArrayDestroy(array) };
        result
    }

    fn contains(&self, pid: u32, text: &str) -> Option<bool> {
        let element = unsafe { self.automation.GetFocusedElement().ok()? };
        if unsafe { element.CurrentProcessId().ok()? } != pid as i32
            || unsafe { element.CurrentIsPassword().ok()?.as_bool() }
        {
            return None;
        }
        let expected = text.replace("\r\n", "\n").replace('\r', "\n");
        let value = unsafe {
            element
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .ok()
                .and_then(|p| p.CurrentValue().ok())
                .map(|v| v.to_string())
        };
        let matches = |value: &str| {
            value
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .contains(expected.trim_end())
        };
        if value.as_deref().is_some_and(matches) {
            return Some(true);
        }
        // Some browser providers expose a stale/short Value while their text
        // range already contains the complete committed paragraph.
        let document = unsafe {
            element
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .ok()
                .and_then(|p| p.DocumentRange().ok())
                .and_then(|p| p.GetText(1_000_000).ok())
                .map(|v| v.to_string())
        };
        document.as_deref().or(value.as_deref()).map(matches)
    }

    fn focused_password(&self, pid: u32) -> bool {
        let Ok(element) = (unsafe { self.automation.GetFocusedElement() }) else {
            return false;
        };
        (unsafe { element.CurrentProcessId().ok() }) == Some(pid as i32)
            && unsafe { element.CurrentIsPassword().ok() }.is_some_and(|value| value.as_bool())
    }
}

fn supported_text_control(control_type: UIA_CONTROLTYPE_ID) -> bool {
    control_type == UIA_EditControlTypeId || control_type == UIA_DocumentControlTypeId
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_and_document_are_supported_text_controls() {
        assert!(supported_text_control(UIA_EditControlTypeId));
        assert!(supported_text_control(UIA_DocumentControlTypeId));
        assert!(!supported_text_control(UIA_CONTROLTYPE_ID(0)));
    }

    #[test]
    #[ignore = "Opens a disposable real editor to verify long-paragraph paste and clipboard preservation"]
    fn complete_long_paragraph_reaches_the_real_editor() {
        use std::os::windows::process::CommandExt;
        use std::path::PathBuf;
        use std::process::{Command, Stdio};
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        crate::transcription::reset_cancel();
        let browser = std::env::var_os("VOZBIT_PASTE_BROWSER").is_some();
        let directory = root.join(format!(
            "../../analysis/paste-check-{}-{}",
            std::process::id(),
            browser
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let mut command = if browser {
            let mut c = Command::new("node");
            c.arg(root.join("../tests/browser-paste-target.mjs"))
                .arg(&directory);
            c
        } else {
            let mut c = Command::new("pwsh");
            c.args(["-NoProfile", "-Sta", "-File"])
                .arg(root.join("../tests/paste-target.ps1"))
                .arg("-Directory")
                .arg(&directory);
            c
        };
        let error_file = std::fs::File::create(directory.join("helper.err")).unwrap();
        let mut child = command
            .stdout(Stdio::null())
            .stderr(Stdio::from(error_file))
            .creation_flags(0x08000000)
            .spawn()
            .unwrap();
        struct Cleanup<'a>(&'a mut std::process::Child, std::path::PathBuf);
        impl Drop for Cleanup<'_> {
            fn drop(&mut self) {
                let _ = std::fs::write(self.1.join("cerrar"), "");
                for _ in 0..20 {
                    if self.0.try_wait().ok().flatten().is_some() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let child_pid = child.id();
        let _cleanup = Cleanup(&mut child, directory.clone());
        for _ in 0..1200 {
            if directory.join("listo").is_file() {
                break;
            }
            if let Some(status) = _cleanup.0.try_wait().unwrap() {
                panic!(
                    "El editor de prueba terminó ({status}): {}",
                    std::fs::read_to_string(directory.join("helper.err")).unwrap_or_default()
                );
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            directory.join("listo").is_file(),
            "El editor de prueba no inició"
        );
        let expected_pid = if browser {
            std::fs::read_to_string(directory.join("listo"))
                .unwrap()
                .trim()
                .parse::<u32>()
                .unwrap()
        } else {
            child_pid
        };
        let tracker = TargetTracker::start();
        if browser {
            std::fs::write(directory.join("enfocar"), "").unwrap();
            for _ in 0..150 {
                if directory.join("enfocado").is_file() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        std::thread::sleep(Duration::from_millis(250));
        let mut target = tracker.snapshot();
        for _ in 0..20 {
            if target.is_some_and(|t| t.pid == expected_pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
            target = tracker.snapshot();
        }
        let target = target.expect("No se identificó el editor de prueba");
        assert_eq!(
            target.pid, expected_pid,
            "El foco no está en el editor aislado; no se insertará texto en otra aplicación"
        );
        let text = "Hola, girasoles. ¿Está completo? 10409027270; 3x + 4 = 0; 2⁸; log₂(32). 🟢\n"
            .repeat(700)
            + "Fin del dictado.";
        let clipboard_before = crate::clipboard_paste::read_text_for_test();
        let started = Instant::now();
        let status = deliver(Some(&tracker), Some(target), &text, false);
        let elapsed = started.elapsed().as_millis();
        assert!(status.sent, "{:?}", status.reason);
        let expected = format!("Destino: {text}").replace("\r\n", "\n");
        let mut actual = String::new();
        for _ in 0..60 {
            actual = std::fs::read_to_string(directory.join("texto.txt"))
                .unwrap_or_default()
                .replace("\r\n", "\n");
            if actual == expected {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(actual.chars().count(), expected.chars().count());
        assert!(actual == expected, "El contenido pegado no coincide");
        assert!(status.verified, "El editor no confirmó el párrafo completo");
        assert!(
            crate::clipboard_paste::read_text_for_test() == clipboard_before,
            "Cambió el portapapeles anterior"
        );
        println!(
            "Pegado completo verificado: {} unidades UTF-16, {elapsed} ms",
            text.encode_utf16().count()
        );
    }
}

fn capture_text_target(probe: Option<&TextFocusProbe>) -> Option<DeliveryTarget> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let mut info: GUITHREADINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    if unsafe { GetGUIThreadInfo(thread, &mut info) } == 0 {
        return None;
    }
    let text_element = probe.and_then(|probe| probe.focused_edit_id(pid));
    if text_element.is_none() && probe.is_some_and(|probe| probe.focused_password(pid)) {
        return None;
    }
    if text_element.is_none() && info.hwndCaret.is_null() {
        return None;
    }
    if unsafe { GetForegroundWindow() } != hwnd {
        return None;
    }
    Some(DeliveryTarget {
        hwnd: hwnd as usize,
        pid,
        focus: info.hwndFocus as usize,
        caret: info.hwndCaret as usize,
        title_hash: title_hash(hwnd as usize),
        text_element,
    })
}

/// Keeps the latest *verified* text focus, including when another non-text
/// window becomes foreground while the user is speaking.
pub struct TargetTracker {
    stop: Arc<AtomicBool>,
    latest: Arc<Mutex<Option<DeliveryTarget>>>,
    commands: mpsc::Sender<TrackerCommand>,
    worker: Option<JoinHandle<()>>,
}

enum TrackerCommand {
    Contains {
        pid: u32,
        text: String,
        reply: mpsc::SyncSender<Option<bool>>,
    },
    Snapshot(mpsc::SyncSender<Option<DeliveryTarget>>),
    Verify {
        pid: u32,
        expected: Option<u64>,
        reply: mpsc::SyncSender<FocusVerification>,
    },
}

enum FocusVerification {
    Matched,
    Changed,
    Password,
    Unavailable,
}

impl TargetTracker {
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let latest = Arc::new(Mutex::new(None));
        let (commands, requests) = mpsc::channel();
        let worker_stop = stop.clone();
        let worker_latest = latest.clone();
        let worker = std::thread::Builder::new()
            .name("voicetext-text-focus".into())
            .spawn(move || {
                let probe = TextFocusProbe::new();
                while !worker_stop.load(Ordering::Acquire) {
                    if let Some(target) = capture_text_target(probe.as_ref()) {
                        if let Ok(mut slot) = worker_latest.lock() {
                            *slot = Some(target);
                        }
                    }
                    match requests.recv_timeout(Duration::from_millis(90)) {
                        Ok(TrackerCommand::Contains { pid, text, reply }) => {
                            let _ = reply.send(probe.as_ref().and_then(|p| p.contains(pid, &text)));
                        }
                        Ok(TrackerCommand::Snapshot(reply)) => {
                            let _ = reply.send(worker_latest.lock().ok().and_then(|slot| *slot));
                        }
                        Ok(TrackerCommand::Verify {
                            pid,
                            expected,
                            reply,
                        }) => {
                            let result = match probe.as_ref() {
                                None => FocusVerification::Unavailable,
                                Some(probe) if probe.focused_password(pid) => {
                                    FocusVerification::Password
                                }
                                Some(probe)
                                    if expected.is_some()
                                        && probe.focused_edit_id(pid) == expected =>
                                {
                                    FocusVerification::Matched
                                }
                                Some(_) if expected.is_some() => FocusVerification::Changed,
                                Some(_) => FocusVerification::Matched,
                            };
                            let _ = reply.send(result);
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                }
            })
            .ok();
        Self {
            stop,
            latest,
            commands,
            worker,
        }
    }

    pub fn latest(&self) -> Option<DeliveryTarget> {
        self.latest.lock().ok().and_then(|slot| *slot)
    }

    pub fn snapshot(&self) -> Option<DeliveryTarget> {
        let (reply, result) = mpsc::sync_channel(1);
        if self.commands.send(TrackerCommand::Snapshot(reply)).is_ok() {
            if let Ok(target) = result.recv_timeout(Duration::from_secs(2)) {
                return target;
            }
        }
        self.latest()
    }

    fn contains(&self, target: DeliveryTarget, text: &str) -> Option<bool> {
        let (reply, result) = mpsc::sync_channel(1);
        self.commands
            .send(TrackerCommand::Contains {
                pid: target.pid,
                text: text.replace("\r\n", "\n"),
                reply,
            })
            .ok()?;
        result
            .recv_timeout(Duration::from_millis(250))
            .ok()
            .flatten()
    }

    fn verify(&self, target: DeliveryTarget) -> FocusVerification {
        let (reply, result) = mpsc::sync_channel(1);
        if self
            .commands
            .send(TrackerCommand::Verify {
                pid: target.pid,
                expected: target.text_element,
                reply,
            })
            .is_err()
        {
            return FocusVerification::Unavailable;
        }
        result
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or(FocusVerification::Unavailable)
    }
}

impl Drop for TargetTracker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Clone, Serialize)]
pub struct DeliveryStatus {
    pub(crate) sent: bool,
    pub(crate) verified: bool,
    pub(crate) reason: Option<String>,
    pub(crate) code: Option<String>,
}

pub fn skipped() -> DeliveryStatus {
    DeliveryStatus {
        sent: false,
        verified: false,
        reason: None,
        code: None,
    }
}

pub fn capture_target() -> Option<DeliveryTarget> {
    // The handle is used only as an opaque identifier, never dereferenced.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let focus_info = gui_thread_info();
    Some(DeliveryTarget {
        hwnd: hwnd as usize,
        pid,
        focus: focus_info
            .as_ref()
            .map_or(0, |info| info.hwndFocus as usize),
        caret: focus_info
            .as_ref()
            .map_or(0, |info| info.hwndCaret as usize),
        title_hash: title_hash(hwnd as usize),
        text_element: None,
    })
}

fn manual(code: &str, reason: &str) -> DeliveryStatus {
    DeliveryStatus {
        sent: false,
        verified: false,
        reason: Some(reason.into()),
        code: Some(code.into()),
    }
}

fn key_event(key: u16, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: if key_up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn native_edit(target: DeliveryTarget) -> bool {
    let mut name = [0u16; 256];
    let length = unsafe { GetClassNameW(target.focus as _, name.as_mut_ptr(), name.len() as i32) };
    let name = String::from_utf16_lossy(&name[..length.max(0) as usize]).to_ascii_lowercase();
    name == "edit" || name.starts_with("richedit") || name.starts_with("windowsforms10.edit.")
}

fn native_contains(target: DeliveryTarget, text: &str) -> Option<bool> {
    if !native_edit(target) {
        return None;
    }
    let mut length = 0usize;
    if unsafe {
        SendMessageTimeoutW(
            target.focus as _,
            WM_GETTEXTLENGTH,
            0,
            0,
            SMTO_ABORTIFHUNG,
            150,
            &mut length,
        )
    } == 0
        || length > 1_000_000
    {
        return None;
    }
    let mut value = vec![0u16; length + 1];
    let mut copied = 0usize;
    if unsafe {
        SendMessageTimeoutW(
            target.focus as _,
            WM_GETTEXT,
            value.len(),
            value.as_mut_ptr() as isize,
            SMTO_ABORTIFHUNG,
            150,
            &mut copied,
        )
    } == 0
    {
        return None;
    }
    Some(
        String::from_utf16_lossy(&value[..copied.min(length)])
            .replace("\r\n", "\n")
            .contains(text.trim_end()),
    )
}

fn validate_window(target: DeliveryTarget) -> Result<(), (&'static str, &'static str)> {
    if unsafe { IsWindow(target.hwnd as _) } == 0 {
        return Err((
            "TARGET_CLOSED",
            "El campo original ya no está disponible; el texto quedó en Inicio",
        ));
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(target.hwnd as _, &mut pid) };
    if pid != target.pid {
        return Err((
            "TARGET_PROCESS_CHANGED",
            "La ventana original cambió; no se insertó texto en otra aplicación",
        ));
    }
    Ok(())
}

fn restore_target(
    target: DeliveryTarget,
    tracker: &TargetTracker,
) -> Result<(), (&'static str, &'static str)> {
    validate_window(target)?;
    if unsafe { GetForegroundWindow() } as usize != target.hwnd {
        // Keyboard input only reaches the foreground window. Windows can deny activation;
        // in that case, leave the transcript available for manual copy.
        if target.focus == 0 {
            return Err(("TARGET_NOT_EDITABLE", "No se pudo verificar el campo original al cambiar de ventana; el texto quedó en Inicio"));
        }
        if unsafe { IsIconic(target.hwnd as _) } != 0 {
            unsafe { ShowWindow(target.hwnd as _, SW_RESTORE) };
        }
        unsafe { SetForegroundWindow(target.hwnd as _) };
        let deadline = Instant::now() + Duration::from_millis(650);
        while unsafe { GetForegroundWindow() } as usize != target.hwnd && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    if unsafe { GetForegroundWindow() } as usize != target.hwnd {
        return Err((
            "ACTIVATION_DENIED",
            "Windows no permitió volver al campo elegido; el texto quedó en Inicio",
        ));
    }
    validate_window(target)?;
    let focus_info = gui_thread_info();
    let current_focus = focus_info
        .as_ref()
        .map_or(0, |info| info.hwndFocus as usize);
    let current_caret = focus_info
        .as_ref()
        .map_or(0, |info| info.hwndCaret as usize);
    let win32_matches = (target.focus == 0 || current_focus == target.focus)
        && (target.caret == 0 || current_caret == target.caret);
    let title_matches = target.title_hash.is_none() || title_hash(target.hwnd) == target.title_hash;

    // UI Automation is authoritative for modern editors. Browser titles and
    // Win32 caret handles can legitimately change while the same edit element
    // remains focused. When UIA is unavailable, retain the conservative Win32
    // and title checks so input is never redirected to an unverified control.
    match tracker.verify(target) {
        FocusVerification::Matched => return Ok(()),
        FocusVerification::Password => {
            return Err((
                "PASSWORD_FIELD",
                "No se inserta dictado en campos de contraseña; el texto quedó en Inicio",
            ))
        }
        FocusVerification::Changed if target.text_element.is_some() => {
            return Err((
                "TARGET_ELEMENT_CHANGED",
                "El cursor de texto ya no está en el campo elegido; el texto quedó en Inicio",
            ))
        }
        FocusVerification::Changed | FocusVerification::Unavailable => {}
    }
    if !title_matches {
        return Err(("TARGET_PAGE_CHANGED", "Cambió la página o conversación y no se pudo confirmar el mismo campo; el texto quedó en Inicio"));
    }
    if !win32_matches {
        return Err((
            "TARGET_FOCUS_CHANGED",
            "Cambió el campo de texto original; el texto quedó en Inicio",
        ));
    }
    Ok(())
}

pub fn deliver(
    tracker: Option<&TargetTracker>,
    target: Option<DeliveryTarget>,
    text: &str,
    keep_clipboard: bool,
) -> DeliveryStatus {
    let Some(target) = target else {
        return manual(
            "NO_TEXT_TARGET",
            "No se identificó una ventana de destino externa; copia el texto manualmente",
        );
    };
    if text.is_empty() {
        return manual("EMPTY_TEXT", "No hay texto que enviar");
    }
    let units = text.encode_utf16().collect::<Vec<_>>();
    if units.len() > 1_000_000 {
        return manual(
            "TEXT_TOO_LONG",
            "El texto es demasiado largo para el envío directo; cópialo manualmente",
        );
    }
    for _ in 0..40 {
        if ![VK_CONTROL, VK_MENU, VK_SHIFT]
            .into_iter()
            .any(|k| (unsafe { GetAsyncKeyState(k as i32) } as u16 & 0x8000) != 0)
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let Some(tracker) = tracker else {
        return manual(
            "TRACKER_UNAVAILABLE",
            "No se pudo verificar el cursor de texto; el texto quedó en Inicio",
        );
    };
    if let Err((code, reason)) = restore_target(target, tracker) {
        return manual(code, reason);
    }
    if [VK_CONTROL, VK_MENU, VK_SHIFT]
        .into_iter()
        .any(|key| (unsafe { GetAsyncKeyState(key as i32) } as u16 & 0x8000) != 0)
    {
        return manual(
            "MODIFIERS_HELD",
            "Suelta Ctrl, Alt y Shift antes de insertar. El texto quedó en Inicio",
        );
    }
    if crate::transcription::cancelled() {
        return manual("CANCELLED", "Dictado cancelado");
    }
    let mut clipboard = match crate::clipboard_paste::ClipboardPaste::prepare(text, keep_clipboard)
    {
        Ok(value) => value,
        Err(reason) => return manual("CLIPBOARD_BUSY", &reason),
    };
    if crate::transcription::cancelled() {
        return manual("CANCELLED", "Dictado cancelado");
    }
    // Clipboard preparation may yield; confirm the destination again before pasting.
    if let Err((code, reason)) = restore_target(target, tracker) {
        return manual(code, reason);
    }
    if !clipboard.is_current() {
        return manual(
            "CLIPBOARD_CHANGED",
            "Cambió el portapapeles antes de pegar; el texto sigue disponible en Vozbit",
        );
    }
    if [VK_CONTROL, VK_MENU, VK_SHIFT]
        .into_iter()
        .any(|key| (unsafe { GetAsyncKeyState(key as i32) } as u16 & 0x8000) != 0)
    {
        return manual(
            "MODIFIERS_HELD",
            "Suelta las teclas antes de insertar el texto",
        );
    }
    let events = [
        key_event(VK_CONTROL, false),
        key_event(VK_V, false),
        key_event(VK_V, true),
        key_event(VK_CONTROL, true),
    ];
    let sent = if native_edit(target) {
        let mut result = 0usize;
        let accepted = unsafe {
            SendMessageTimeoutW(
                target.focus as _,
                WM_PASTE,
                0,
                0,
                SMTO_ABORTIFHUNG,
                1000,
                &mut result,
            )
        };
        if accepted != 0 {
            events.len() as u32
        } else {
            0
        }
    } else {
        unsafe {
            SendInput(
                events.len() as u32,
                events.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            )
        }
    };
    if sent != events.len() as u32 {
        return manual("INPUT_REJECTED", "Windows no aceptó todas las teclas. El texto sigue disponible para copia manual; un destino elevado puede bloquear el envío");
    }
    let started = Instant::now();
    let mut verified = false;
    while started.elapsed() < Duration::from_millis(900) {
        std::thread::sleep(Duration::from_millis(20));
        match native_contains(target, text).or_else(|| tracker.contains(target, text)) {
            Some(true) => {
                verified = true;
                break;
            }
            Some(false) => {}
            None => {}
        }
    }
    let warning = clipboard.restore().err();
    DeliveryStatus {
        sent: true,
        verified,
        code: warning.as_ref().map(|_| "CLIPBOARD_RESTORE".into()),
        reason: warning,
    }
}
