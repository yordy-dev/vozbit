//! Only pointer releases and keyboard field navigation are observed. No typed text is recorded.
use std::sync::{mpsc, Mutex};
use windows_sys::Win32::{Foundation::{LPARAM, LRESULT, WPARAM}, System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::{GetAsyncKeyState, VK_TAB, VK_CONTROL, VK_MENU}, WindowsAndMessaging::*}};
static EVENTS: Mutex<Option<mpsc::Sender<Intent>>> = Mutex::new(None);
static REVISION:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
pub(crate) fn revision()->u64{REVISION.load(std::sync::atomic::Ordering::Acquire)}
pub(crate) fn now_ms()->u64{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64}
#[derive(Clone, Copy)]
pub(crate) enum Action { Pointer(i32,i32), Keyboard }
#[derive(Clone, Copy)]
pub(crate) struct Intent { pub action: Action, pub at: u64 }
fn emit(action: Action) {
    REVISION.fetch_add(1,std::sync::atomic::Ordering::AcqRel);
    if let Ok(sender) = EVENTS.lock() { if let Some(sender) = sender.as_ref() { let _ = sender.send(Intent {action, at: now_ms()}); } }
}
unsafe extern "system" fn mouse(code:i32, message:WPARAM, data:LPARAM) -> LRESULT {
    if code >= 0 && message as u32 == WM_LBUTTONUP {
        let event = &*(data as *const MSLLHOOKSTRUCT); emit(Action::Pointer(event.pt.x,event.pt.y));
    }
    CallNextHookEx(std::ptr::null_mut(),code,message,data)
}
unsafe extern "system" fn keyboard(code:i32, message:WPARAM, data:LPARAM) -> LRESULT {
    if code >= 0 && message as u32 == WM_KEYUP {
        let event = &*(data as *const KBDLLHOOKSTRUCT);
        if event.vkCode == VK_TAB as u32 && [VK_CONTROL,VK_MENU].iter().all(|key| (GetAsyncKeyState(*key as i32) as u16 & 0x8000) == 0) { emit(Action::Keyboard); }
    }
    CallNextHookEx(std::ptr::null_mut(),code,message,data)
}
pub(crate) struct Monitor { pub receiver: mpsc::Receiver<Intent>, thread: Option<std::thread::JoinHandle<()>>, id:u32 }
impl Monitor {
    pub fn start() -> Result<Self,String> {
        let (sender,receiver) = mpsc::channel();
        let (ready,started) = mpsc::sync_channel(1);
        let thread = std::thread::spawn(move || unsafe {
            let mut message:MSG = std::mem::zeroed();
            PeekMessageW(&mut message,std::ptr::null_mut(),0,0,PM_NOREMOVE);
            let module = GetModuleHandleW(std::ptr::null());
            let mouse_hook = SetWindowsHookExW(WH_MOUSE_LL,Some(mouse),module,0);
            let keyboard_hook = SetWindowsHookExW(WH_KEYBOARD_LL,Some(keyboard),module,0);
            if mouse_hook.is_null() || keyboard_hook.is_null() {
                if !mouse_hook.is_null() { UnhookWindowsHookEx(mouse_hook); }
                if !keyboard_hook.is_null() { UnhookWindowsHookEx(keyboard_hook); }
                let _ = ready.send(Err("No se pudo observar la elección del campo".to_string())); return;
            }
            *EVENTS.lock().unwrap() = Some(sender);
            let _ = ready.send(Ok(GetCurrentThreadId()));
            while GetMessageW(&mut message,std::ptr::null_mut(),0,0) > 0 { TranslateMessage(&message); DispatchMessageW(&message); }
            *EVENTS.lock().unwrap() = None;
            UnhookWindowsHookEx(mouse_hook); UnhookWindowsHookEx(keyboard_hook);
        });
        let id = started.recv_timeout(std::time::Duration::from_secs(3)).map_err(|_| "El observador de destino no respondió")??;
        Ok(Self {receiver,thread:Some(thread),id})
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe { PostThreadMessageW(self.id,WM_QUIT,0,0); }
        if let Some(thread) = self.thread.take() { let _ = thread.join(); }
    }
}
