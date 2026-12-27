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
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextRange, IUIAutomationTextEditPattern, IUIAutomationValuePattern, UIA_TextEditPatternId,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_TextPatternId, UIA_ValuePatternId,
    UIA_CONTROLTYPE_ID,
    TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End,
    IUIAutomationSelectionItemPattern, UIA_SelectionItemPatternId, UIA_TabItemControlTypeId,
    UIA_ControlTypePropertyId, TreeScope_Descendants,
};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::System::Threading::{GetCurrentThreadId,AttachThreadInput};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, SetFocus, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    VK_CONTROL, VK_MENU, VK_SHIFT, VK_V, VK_RETURN, VK_LWIN, VK_RWIN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, SendMessageTimeoutW, SetForegroundWindow,
    ShowWindow, PeekMessageW, MSG, PM_NOREMOVE, GUITHREADINFO, SMTO_ABORTIFHUNG, SW_RESTORE, WM_GETTEXT, WM_GETTEXTLENGTH,
    WM_PASTE,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DeliveryTarget {
    hwnd: usize,
    pid: u32,
    focus: usize,
    caret: usize,
    title_hash: Option<u64>,
    text_element: Option<u64>,
}
pub fn process_id(target: Option<DeliveryTarget>) -> Option<u32> {
    target.map(|t|t.pid)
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

#[derive(Clone)]
struct NativeAnchor {
    target: DeliveryTarget,
    element: IUIAutomationElement,
    range: Option<IUIAutomationTextRange>,
    edit_selection: Option<(u32,u32)>,
    logical_selection: Option<LogicalSelection>,
    tab: Option<TabAnchor>,
}

#[derive(Clone)]
struct TabAnchor { element:IUIAutomationElement }
impl TabAnchor {
    fn supports_window(target:DeliveryTarget)->bool{
        let mut class=[0u16;64];let length=unsafe{GetClassNameW(target.hwnd as _,class.as_mut_ptr(),64)};
        String::from_utf16_lossy(&class[..length.max(0) as usize]).starts_with("Chrome_WidgetWin_")
    }
    fn capture(automation:&IUIAutomation,target:DeliveryTarget)->Option<Self>{
        if !Self::supports_window(target){return None;}
        unsafe{
            let window=automation.ElementFromHandle(windows::Win32::Foundation::HWND(target.hwnd as _)).ok()?;
            let condition=automation.CreatePropertyCondition(UIA_ControlTypePropertyId,&windows::Win32::System::Variant::VARIANT::from(UIA_TabItemControlTypeId.0)).ok()?;
            let tabs=window.FindAll(TreeScope_Descendants,&condition).ok()?;
            for index in 0..tabs.Length().ok()?.min(500){
                let tab=tabs.GetElement(index).ok()?;
                if Self::selected(&tab)&&Self::outside_document(automation,&tab){return Some(Self{element:tab});}
            }
        }
        None
    }
    fn outside_document(automation:&IUIAutomation,tab:&IUIAutomationElement)->bool{
        (||unsafe{
            let walker=automation.ControlViewWalker().ok()?;let mut parent=tab.clone();
            for _ in 0..16{parent=match walker.GetParentElement(&parent){Ok(value)=>value,Err(_)=>return Some(true)};if parent.CurrentControlType().ok()?==UIA_DocumentControlTypeId{return Some(false);}}
            Some(false)
        })()==Some(true)
    }
    fn selected(element:&IUIAutomationElement)->bool{
        unsafe{element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).and_then(|pattern|pattern.CurrentIsSelected())}.is_ok_and(|value|value.as_bool())
    }
    fn restore(&self)->bool{
        if Self::selected(&self.element){return true;}
        if unsafe{self.element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).and_then(|pattern|pattern.Select())}.is_err(){return false;}
        let until=Instant::now()+Duration::from_millis(500);
        while Instant::now()<until{if Self::selected(&self.element){std::thread::sleep(Duration::from_millis(60));return true;}std::thread::sleep(Duration::from_millis(20));}
        false
    }
}

#[derive(Clone)]
struct LogicalSelection { whole:String, prefix:String, through:String }
impl LogicalSelection {
    fn after_insert(&self,text:&str)->Option<String>{Some(format!("{}{}{}",self.prefix,text,self.whole.strip_prefix(&self.through)?))}
    fn capture(element:&IUIAutomationElement,range:&IUIAutomationTextRange)->Option<Self>{
        unsafe{
            let document=element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?.DocumentRange().ok()?;
            let whole=document.GetText(200001).ok()?.to_string();if whole.encode_utf16().count()>200000{return None;}
            let prefix=Self::text_until(&document,range,TextPatternRangeEndpoint_Start)?;
            let through=Self::text_until(&document,range,TextPatternRangeEndpoint_End)?;
            Some(Self{whole,prefix,through})
        }
    }
    fn text_until(document:&IUIAutomationTextRange,range:&IUIAutomationTextRange,endpoint:windows::Win32::UI::Accessibility::TextPatternRangeEndpoint)->Option<String>{
        unsafe{let prefix=document.Clone().ok()?;prefix.MoveEndpointByRange(TextPatternRangeEndpoint_End,range,endpoint).ok()?;Some(prefix.GetText(200001).ok()?.to_string())}
    }
    fn prefix_range(document:&IUIAutomationTextRange,text:&str)->Option<IUIAutomationTextRange>{
        unsafe{
            if text.is_empty(){let start=document.Clone().ok()?;start.MoveEndpointByRange(TextPatternRangeEndpoint_End,document,TextPatternRangeEndpoint_Start).ok()?;return Some(start);}
            let prefix=document.FindText(&windows::core::BSTR::from(text),false,false).ok()?;
            (prefix.CompareEndpoints(TextPatternRangeEndpoint_Start,document,TextPatternRangeEndpoint_Start).ok()?==0).then_some(prefix)
        }
    }
    fn resolve(&self,element:&IUIAutomationElement)->Option<IUIAutomationTextRange>{
        unsafe{
            let document=element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?.DocumentRange().ok()?;
            if document.GetText(200001).ok()?.to_string()!=self.whole{return None;}
            let start=Self::prefix_range(&document,&self.prefix)?;let end=Self::prefix_range(&document,&self.through)?;
            let selected=document.Clone().ok()?;selected.MoveEndpointByRange(TextPatternRangeEndpoint_Start,&start,TextPatternRangeEndpoint_End).ok()?;selected.MoveEndpointByRange(TextPatternRangeEndpoint_End,&end,TextPatternRangeEndpoint_End).ok()?;Some(selected)
        }
    }
}

struct AttachedInput { current:u32, attached:Vec<u32> }
impl AttachedInput {
    fn for_target(target:DeliveryTarget)->Self {
        unsafe {
            let mut message:MSG=std::mem::zeroed();PeekMessageW(&mut message,std::ptr::null_mut(),0,0,PM_NOREMOVE);
            let current=GetCurrentThreadId();let mut attached=Vec::new();
            let threads=[GetWindowThreadProcessId(GetForegroundWindow(),std::ptr::null_mut()),GetWindowThreadProcessId(target.focus as _,std::ptr::null_mut())];
            for thread in threads {
                if thread!=0&&thread!=current&&!attached.contains(&thread)&&AttachThreadInput(current,thread,1)!=0{attached.push(thread);}
            }
            Self{current,attached}
        }
    }
}
impl Drop for AttachedInput {fn drop(&mut self){for thread in self.attached.iter().rev(){unsafe{AttachThreadInput(self.current,*thread,0);}}}}
fn activate_native_window(target:DeliveryTarget){
    let _attached=AttachedInput::for_target(target);
    unsafe{SetForegroundWindow(target.hwnd as _);}
}
fn focus_native_control(target:DeliveryTarget){
    if unsafe{GetForegroundWindow()} as usize!=target.hwnd{return;}
    let _attached=AttachedInput::for_target(target);
    unsafe{SetFocus(target.focus as _);}
}

impl NativeAnchor {
    fn restore(&self, focus: bool) -> bool {
        if element_id(&self.element,self.target.pid)!=self.target.text_element{return false;}
        if focus&&self.tab.is_none()&&TabAnchor::supports_window(self.target)&&title_hash(self.target.hwnd)!=self.target.title_hash{return false;}
        if focus&&self.tab.as_ref().is_some_and(|tab|!tab.restore()){return false;}
        if !writable_element(&self.element) {return false;}
        if let Some((start,end)) = self.edit_selection {
            if validate_window(self.target).is_err() { return false; }
            let mut result = 0;
            return unsafe { SendMessageTimeoutW(self.target.focus as _, 0x00B1, start as usize, end as isize, SMTO_ABORTIFHUNG, 700, &mut result) } != 0;
        }
        if !focus || unsafe { self.element.SetFocus() }.is_err() { return false; }
        focus_native_control(self.target);
        let restored=match self.logical_selection.as_ref(){Some(location)=>location.resolve(&self.element),None=>self.range.clone()};
        let Some(range)=restored else{return false;};
        if unsafe{range.Select()}.is_err(){return false;}
        self.wait_for_selection(&range)&&self.tab.as_ref().is_none_or(|tab|TabAnchor::selected(&tab.element))
    }
    fn wait_for_selection(&self,range:&IUIAutomationTextRange)->bool{
        let until=Instant::now()+Duration::from_millis(500);let mut stable=0;
        while Instant::now()<until{
            if self.selection_matches(range){stable+=1;if stable>=3{return true;}}else{stable=0;}
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }
    fn selection_matches(&self,range:&IUIAutomationTextRange)->bool{
        let selected=(||unsafe{
            let pattern=self.element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
            let current=pattern.GetSelection().ok()?.GetElement(0).ok()?;
            if let Some(expected)=self.logical_selection.as_ref(){
                let document=pattern.DocumentRange().ok()?;
                let prefix=LogicalSelection::text_until(&document,&current,TextPatternRangeEndpoint_Start)?;
                let through=LogicalSelection::text_until(&document,&current,TextPatternRangeEndpoint_End)?;
                return Some(prefix==expected.prefix&&through==expected.through);
            }
            Some(current.CompareEndpoints(TextPatternRangeEndpoint_Start,range,TextPatternRangeEndpoint_Start).ok()?==0
                &&current.CompareEndpoints(TextPatternRangeEndpoint_End,range,TextPatternRangeEndpoint_End).ok()?==0)
        })();selected==Some(true)
    }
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
        if !writable_element(&element){return None;}
        element_id(&element, pid)
    }

    fn anchor(&self,capture_tab:bool) -> Option<NativeAnchor> {
        let target = capture_text_target(Some(self))?;
        let element = unsafe { self.automation.GetFocusedElement().ok()? };
        if element_id(&element,target.pid) != target.text_element { return None; }
        let range = unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()
            .and_then(|pattern| pattern.GetSelection().ok()).and_then(|ranges| ranges.GetElement(0).ok()).and_then(|range| range.Clone().ok()) };
        let edit_selection = if native_edit(target) {
            let (mut start,mut end,mut result) = (0u32,0u32,0usize);
            let read = unsafe { SendMessageTimeoutW(target.focus as _,0x00B0, (&mut start as *mut u32) as usize, (&mut end as *mut u32) as isize,SMTO_ABORTIFHUNG,500,&mut result) };
            if read == 0 { return None; }
            Some((start,end))
        } else { None };
        if range.is_none() && edit_selection.is_none() { return None; }
        let logical_selection=if edit_selection.is_none(){range.as_ref().and_then(|r|LogicalSelection::capture(&element,r))}else{None};
        let tab=if capture_tab{TabAnchor::capture(&self.automation,target)}else{None};
        Some(NativeAnchor {target,element,range,edit_selection,logical_selection,tab})
    }

    fn chosen_by(&self, intent: crate::input_intent::Intent) -> Option<NativeAnchor> {
        let anchor = self.anchor(true)?;
        self.field_was_chosen(&anchor.element,intent).then_some(anchor)
    }

    fn blocked_by(&self,intent:crate::input_intent::Intent)->bool{
        let Ok(element)=(unsafe{self.automation.GetFocusedElement()})else{return false;};
        let password=unsafe{element.CurrentIsPassword()}.is_ok_and(|value|value.as_bool());
        let own_editor=unsafe{element.CurrentProcessId()}.ok()==Some(std::process::id() as i32)&&writable_element(&element);
        (password||own_editor)&&self.field_was_chosen(&element,intent)
    }

    fn field_was_chosen(&self,focused:&IUIAutomationElement,intent:crate::input_intent::Intent)->bool{
        (||{
        if let crate::input_intent::Action::Pointer(x,y) = intent.action {
            let pid=unsafe{focused.CurrentProcessId().ok()?} as u32;
            let expected=element_id(focused,pid)?;
            let mut element = unsafe { self.automation.ElementFromPoint(windows::Win32::Foundation::POINT{x,y}).ok()? };
            let walker = unsafe { self.automation.ControlViewWalker().ok()? };
            let mut matched = false;
            for _ in 0..12 {
                if element_id(&element,pid) == Some(expected) { matched = true; break; }
                element = unsafe { walker.GetParentElement(&element).ok()? };
            }
            if !matched { return None; }
        }
        Some(true)})()==Some(true)
    }

}

fn writable_element(element:&IUIAutomationElement)->bool{
    if unsafe{element.CurrentIsPassword()}.map_or(true,|v|v.as_bool())||!unsafe{element.CurrentIsEnabled()}.is_ok_and(|v|v.as_bool()){return false;}
    if let Ok(pattern)=unsafe{element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)}{return unsafe{pattern.CurrentIsReadOnly()}.is_ok_and(|v|!v.as_bool());}
    match unsafe{element.CurrentControlType()}.ok(){
        Some(control) if control==UIA_EditControlTypeId=>unsafe{element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)}.is_ok(),
        Some(control) if control==UIA_DocumentControlTypeId=>unsafe{element.GetCurrentPatternAs::<IUIAutomationTextEditPattern>(UIA_TextEditPatternId)}.is_ok(),
        _=>false,
    }
}

fn raw_runtime_id(element:&IUIAutomationElement)->Option<Vec<i32>> {
    let array=unsafe{element.GetRuntimeId().ok()?};
    let result=(||{
        let first=unsafe{SafeArrayGetLBound(array,1).ok()?};
        let last=unsafe{SafeArrayGetUBound(array,1).ok()?};
        if last<first || last-first>64{return None;}
        let mut values=Vec::new();
        for index in first..=last{let mut value=0i32;unsafe{SafeArrayGetElement(array,&index,&mut value as *mut _ as *mut _).ok()?};values.push(value);}
        Some(values)
    })();
    let _=unsafe{SafeArrayDestroy(array)};result
}
fn element_id(element:&IUIAutomationElement,pid:u32)->Option<u64>{
    let mut hasher=std::collections::hash_map::DefaultHasher::new();pid.hash(&mut hasher);
    for value in raw_runtime_id(element)?{value.hash(&mut hasher);}
    Some(hasher.finish())
}

fn element_contains(element: &IUIAutomationElement, text: &str) -> Option<bool> {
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
                .trim_end()==expected.trim_end()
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

impl TextFocusProbe {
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
    fn replacement_acknowledgement_requires_the_new_full_content(){
        assert_eq!(expected_replacement("hola hola",4,4," hola"),Some("hola hola hola".into()));
        assert_eq!(expected_replacement("a🌻b",1,3,"2⁸"),Some("a2⁸b".into()));
        assert_eq!(expected_replacement("abc",3,1,"x"),None);
        assert_eq!(expected_replacement("abc",0,4,"x"),None);
        let selection=LogicalSelection{whole:"Antes: final".into(),prefix:"Antes: ".into(),through:"Antes: final".into()};
        assert_eq!(selection.after_insert("nuevo"),Some("Antes: nuevo".into()));
    }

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
        let tracker = TargetTracker::start().begin();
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
        let target = tracker.freeze().expect("No se identificó el editor de prueba");
        assert_eq!(
            target.pid, expected_pid,
            "El foco no está en el editor aislado; no se insertará texto en otra aplicación"
        );
        let text = "Hola, girasoles. ¿Está completo? 10409027270; 3x + 4 = 0; 2⁸; log₂(32). 🟢\n"
            .repeat(700)
            + "Fin del dictado.";
        let clipboard_before = crate::clipboard_paste::read_text_for_test();
        let started = Instant::now();
        // Never retarget a test payload to a user window after a focus change.
        let status = deliver_once(Some(&tracker), Some(target), &text, false);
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
#[derive(Clone)]
pub struct TargetTracker(Arc<TrackerWorker>,bool);

struct TrackerWorker {
    stop: Arc<AtomicBool>,
    latest: Arc<Mutex<Option<DeliveryTarget>>>,
    commands: mpsc::Sender<TrackerCommand>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

enum TrackerCommand {
    Begin(mpsc::SyncSender<()>),
    End,
    Unchanged { target:DeliveryTarget, reply:mpsc::SyncSender<bool> },
    Expected { target:DeliveryTarget,text:String,reply:mpsc::SyncSender<Option<String>> },
    Observation { target:DeliveryTarget,text:String,reply:mpsc::SyncSender<Option<crate::learning::ObservationAnchor>> },
    Contains {
        target: DeliveryTarget,
        text: String,
        reply: mpsc::SyncSender<Option<bool>>,
    },
    #[cfg(test)] Snapshot(mpsc::SyncSender<Option<DeliveryTarget>>),
    Freeze(mpsc::SyncSender<Option<DeliveryTarget>>),
    Restore { target: DeliveryTarget, focus: bool, reply: mpsc::SyncSender<bool> },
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

struct TrackingSession {
    // All retained COM objects must be released before the apartment.
    monitor: Option<crate::input_intent::Monitor>,
    anchor: Option<NativeAnchor>,
    frozen_anchor: Option<NativeAnchor>,
    frozen_revision: u64,
    probe: Option<TextFocusProbe>,
    choice: crate::destination_core::Destination<DeliveryTarget>,
    pending_intent: Option<crate::input_intent::Intent>,
    active: bool,
    refreshed: Instant,
}
impl TrackingSession {
    fn new() -> Self {
        let monitor = crate::input_intent::Monitor::start().ok();
        let started = crate::input_intent::now_ms();
        let probe = TextFocusProbe::new();
        let anchor = probe.as_ref().and_then(|probe|probe.anchor(true));
        let mut choice = crate::destination_core::Destination::default();
        if monitor.is_some() { if let Some(anchor) = anchor.as_ref() { choice.choose(anchor.target,started); } }
        Self {probe,anchor,frozen_anchor:None,frozen_revision:0,choice,monitor,pending_intent:None,active:false,refreshed:Instant::now()}
    }
    fn tick(&mut self) {
        let intents: Vec<_> = self.monitor.as_ref().map(|m| m.receiver.try_iter().collect()).unwrap_or_default();
        for intent in intents {
            self.pending_intent=Some(intent);
        }
        self.settle_intent();
        if self.active && self.pending_intent.is_none() && self.refreshed.elapsed() >= Duration::from_millis(100) {
            if let Some(mut anchor) = self.probe.as_ref().and_then(|probe|probe.anchor(false)) {
                if self.choice.current().is_some_and(|target| target.text_element == anchor.target.text_element && target.pid == anchor.target.pid) { anchor.tab=self.anchor.as_ref().and_then(|old|old.tab.clone());self.anchor = Some(anchor); }
            }
            self.refreshed = Instant::now();
        }
    }
    fn settle_intent(&mut self){
        let Some(intent)=self.pending_intent else{return;};
        // The low-level key-up hook runs before the destination app necessarily
        // handles the click or Tab. Let its UI Automation focus catch up.
        let age=crate::input_intent::now_ms().saturating_sub(intent.at);if age<60{return;}
        if self.probe.as_ref().is_some_and(|probe|probe.blocked_by(intent)){
            if self.choice.clear(intent.at){self.anchor=None;}
            self.pending_intent=None;return;
        }
        if let Some(anchor)=self.probe.as_ref().and_then(|probe|probe.chosen_by(intent)){
            if self.choice.choose(anchor.target,intent.at){self.anchor=Some(anchor);}
            self.pending_intent=None;
        }
        if age>=300{self.pending_intent=None;}
    }
    fn freeze(&mut self)->Option<DeliveryTarget>{
        self.frozen_anchor=None;
        let until=Instant::now()+Duration::from_millis(700);
        while Instant::now()<until{
            let revision=crate::input_intent::revision();
            self.active=true;self.refreshed=Instant::now()-Duration::from_millis(100);self.tick();self.active=false;
            if self.pending_intent.is_none()&&revision==crate::input_intent::revision(){
                self.frozen_revision=revision;self.frozen_anchor=self.anchor.clone();
                return self.choice.clone().freeze().and(self.frozen_anchor.as_ref().map(|anchor|anchor.target));
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        None
    }
    fn unchanged(&self,target:DeliveryTarget)->bool{
        self.frozen_revision==crate::input_intent::revision()
            &&self.pending_intent.is_none()
            &&self.frozen_anchor.as_ref().is_some_and(|anchor|anchor.target==target)
    }
    fn restore(&self,target: DeliveryTarget,focus:bool) -> bool {
        self.frozen_anchor.as_ref().filter(|a| a.target == target).is_some_and(|a| a.restore(focus))
    }
    fn contains(&self,target:DeliveryTarget,text:&str) -> Option<bool> {
        self.frozen_anchor.as_ref().filter(|a| a.target == target).and_then(|a| element_contains(&a.element,text))
    }
    fn observation(&self,target:DeliveryTarget,text:&str)->Option<crate::learning::ObservationAnchor>{
        let anchor=self.frozen_anchor.as_ref().filter(|anchor|anchor.target==target)?;
        let baseline=self.expected(target,text)?;
        let span_length=text.encode_utf16().count();
        let span_start=if let Some((start,_))=anchor.edit_selection{start as usize}
            else if baseline==text{0}else{anchor.logical_selection.as_ref()?.prefix.encode_utf16().count()};
        Some(crate::learning::ObservationAnchor{window:target.hwnd,focus:target.focus,runtime_id:raw_runtime_id(&anchor.element)?,baseline,span_start,span_length})
    }
    fn expected(&self,target:DeliveryTarget,text:&str)->Option<String>{
        let anchor=self.frozen_anchor.as_ref().filter(|anchor|anchor.target==target)?;
        if let Some((start,end))=anchor.edit_selection{return expected_replacement(&native_text(target)?,start,end,text);}
        // Chromium can return the accessible name as DocumentRange text for an
        // empty textbox. Its actual empty Value must take precedence.
        if unsafe{anchor.element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|value|value.CurrentValue())}.is_ok_and(|value|value.is_empty()) {return Some(text.into());}
        anchor.logical_selection.as_ref()?.after_insert(text)
    }
}

impl TargetTracker {
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let latest = Arc::new(Mutex::new(None));
        let (commands, requests) = mpsc::channel();
        let (ready,started)=mpsc::sync_channel(1);
        let worker_stop = stop.clone();
        let worker_latest = latest.clone();
        let worker = std::thread::Builder::new()
            .name("voicetext-text-focus".into())
            .spawn(move || {
                let mut session = TrackingSession::new();
                if let Ok(mut slot)=worker_latest.lock(){*slot=session.choice.current();}
                let _=ready.send(());
                while !worker_stop.load(Ordering::Acquire) {
                    session.tick();
                    if let Ok(mut slot) = worker_latest.lock() { *slot = session.choice.current(); }
                    match requests.recv_timeout(Duration::from_millis(25)) {
                        Ok(TrackerCommand::Begin(reply)) => {
                            session.active=true;session.frozen_anchor=None;session.tick();let _=reply.send(());
                        }
                        Ok(TrackerCommand::End)=>{session.active=false;session.frozen_anchor=None;}
                        Ok(TrackerCommand::Unchanged {target,reply})=>{let _=reply.send(session.unchanged(target));}
                        Ok(TrackerCommand::Expected {target,text,reply})=>{let _=reply.send(session.expected(target,&text));}
                        Ok(TrackerCommand::Observation {target,text,reply})=>{let _=reply.send(session.observation(target,&text));}
                        Ok(TrackerCommand::Contains { target, text, reply }) => {
                            let _ = reply.send(session.contains(target, &text));
                        }
                        #[cfg(test)] Ok(TrackerCommand::Snapshot(reply)) => {
                            let _ = reply.send(session.choice.current());
                        }
                        Ok(TrackerCommand::Freeze(reply)) => {
                            let _ = reply.send(session.freeze());
                        }
                        Ok(TrackerCommand::Restore {target,focus,reply}) => {
                            let _ = reply.send(session.restore(target,focus));
                        }
                        Ok(TrackerCommand::Verify {
                            pid,
                            expected,
                            reply,
                        }) => {
                            let result = match session.probe.as_ref() {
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
        let _=started.recv_timeout(Duration::from_secs(2));
        Self(Arc::new(TrackerWorker { stop, latest, commands, worker:Mutex::new(worker) }),false)
    }

    pub fn begin(&self) -> Self {
        let (reply,result)=mpsc::sync_channel(1);
        if self.0.commands.send(TrackerCommand::Begin(reply)).is_ok(){let _=result.recv_timeout(Duration::from_secs(2));}
        Self(self.0.clone(),true)
    }

    pub fn latest(&self) -> Option<DeliveryTarget> {
        self.0.latest.lock().ok().and_then(|slot| *slot)
    }

    #[cfg(test)] pub fn snapshot(&self) -> Option<DeliveryTarget> {
        let (reply, result) = mpsc::sync_channel(1);
        if self.0.commands.send(TrackerCommand::Snapshot(reply)).is_ok() {
            if let Ok(target) = result.recv_timeout(Duration::from_secs(2)) {
                return target;
            }
        }
        self.latest()
    }

    pub fn freeze(&self) -> Option<DeliveryTarget> {
        let (reply,result) = mpsc::sync_channel(1);
        self.0.commands.send(TrackerCommand::Freeze(reply)).ok()?;
        result.recv_timeout(Duration::from_secs(2)).ok().flatten()
    }

    fn restore(&self,target:DeliveryTarget,focus:bool) -> bool {
        let (reply,result) = mpsc::sync_channel(1);
        self.0.commands.send(TrackerCommand::Restore {target,focus,reply}).is_ok() && result.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
    }

    fn input_unchanged(&self,target:DeliveryTarget)->bool{
        let(reply,result)=mpsc::sync_channel(1);
        self.0.commands.send(TrackerCommand::Unchanged {target,reply}).is_ok()&&result.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
    }
    fn observation(&self,target:DeliveryTarget,text:&str)->Option<crate::learning::ObservationAnchor>{
        let(reply,result)=mpsc::sync_channel(1);
        self.0.commands.send(TrackerCommand::Observation {target,text:text.into(),reply}).ok()?;
        result.recv_timeout(Duration::from_secs(2)).ok().flatten()
    }
    fn expected(&self,target:DeliveryTarget,text:&str)->Option<String>{
        let(reply,result)=mpsc::sync_channel(1);
        self.0.commands.send(TrackerCommand::Expected {target,text:text.into(),reply}).ok()?;
        result.recv_timeout(Duration::from_secs(2)).ok().flatten()
    }

    fn contains(&self, target: DeliveryTarget, text: &str) -> Option<bool> {
        let (reply, result) = mpsc::sync_channel(1);
        self.0.commands
            .send(TrackerCommand::Contains {
                target,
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
            .0.commands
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

impl Drop for TargetTracker{
    fn drop(&mut self){if self.1{let _=self.0.commands.send(TrackerCommand::End);}}
}

impl Drop for TrackerWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.get_mut().ok().and_then(Option::take) {
            let _ = worker.join();
        }
    }
}

#[derive(Clone, Serialize)]
pub struct DeliveryStatus {
    pub(crate) sent: bool,
    pub(crate) verified: bool,
    pub(crate) enter_sent: bool,
    #[serde(skip)]
    enter_revision: Option<u64>,
    #[serde(skip)]
    actual_target: Option<DeliveryTarget>,
    #[serde(skip)]
    observation: Option<crate::learning::ObservationAnchor>,
    pub(crate) reason: Option<String>,
    pub(crate) code: Option<String>,
}

impl DeliveryStatus {
    pub(crate) fn actual_target(&self)->Option<DeliveryTarget>{self.actual_target}
    pub(crate) fn observation(&self)->Option<crate::learning::ObservationAnchor>{self.observation.clone()}
    fn with_observation(mut self,observation:Option<crate::learning::ObservationAnchor>)->Self{self.observation=observation;self}
}

fn unconfirmed(target:DeliveryTarget,reason:&str)->DeliveryStatus{
    DeliveryStatus{sent:true,verified:false,enter_sent:false,enter_revision:None,actual_target:Some(target),observation:None,code:Some("DELIVERY_UNCONFIRMED".into()),reason:Some(reason.into())}
}

pub fn skipped() -> DeliveryStatus {
    DeliveryStatus {
        sent: false,
        verified: false,
        enter_sent: false,
        enter_revision: None,
        actual_target: None,
        observation: None,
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
        enter_sent: false,
        enter_revision: None,
        actual_target: None,
        observation: None,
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

fn native_text(target: DeliveryTarget) -> Option<String> {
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
    Some(String::from_utf16_lossy(&value[..copied.min(length)]))
}

fn expected_replacement(whole:&str,start:u32,end:u32,text:&str)->Option<String>{
    let mut units:Vec<_>=whole.encode_utf16().collect();
    if start>end||end as usize>units.len(){return None;}
    units.splice(start as usize..end as usize,text.encode_utf16());String::from_utf16(&units).ok()
}

fn native_contains(target:DeliveryTarget,text:&str)->Option<bool>{
    Some(native_text(target)?.replace("\r\n","\n").replace('\r',"\n").trim_end()==text.replace("\r\n","\n").replace('\r',"\n").trim_end())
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
    if native_edit(target) {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(target.focus as _, &mut pid); }
        if pid != target.pid || !tracker.restore(target,false) {
            return Err(("TARGET_UNAVAILABLE", "No se pudo recuperar el campo elegido; el dictado sigue disponible en Vozbit"));
        }
        return Ok(());
    }
    if unsafe { GetForegroundWindow() } as usize != target.hwnd {
        // Keyboard input only reaches the foreground window. Windows can deny activation;
        // in that case, leave the transcript available for manual copy.
        if target.focus == 0 {
            return Err(("TARGET_NOT_EDITABLE", "No se pudo verificar el campo original al cambiar de ventana; el texto quedó en Inicio"));
        }
        if unsafe { IsIconic(target.hwnd as _) } != 0 {
            unsafe { ShowWindow(target.hwnd as _, SW_RESTORE) };
        }
        activate_native_window(target);
        let _ = tracker.restore(target,true);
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
    if !tracker.restore(target,true) {
        return Err(("TARGET_UNAVAILABLE", "El campo elegido ya no está disponible; el dictado se conserva en Vozbit"));
    }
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

pub fn deliver(tracker:Option<&TargetTracker>,mut target:Option<DeliveryTarget>,text:&str,keep_clipboard:bool)->DeliveryStatus {
    for _ in 0..3 {
        let result=deliver_once(tracker,target,text,keep_clipboard);
        if result.sent || crate::transcription::cancelled(){return result;}
        let changed=tracker.zip(target).is_some_and(|(tracker,target)|!tracker.input_unchanged(target));
        if !changed{return result;}
        target=tracker.and_then(TargetTracker::freeze);
    }
    manual("TARGET_INPUT_CHANGED","El destino sigue cambiando; el dictado se conserva en Vozbit para evitar pegarlo en otro campo")
}

fn deliver_once(
    tracker: Option<&TargetTracker>,
    target: Option<DeliveryTarget>,
    text: &str,
    keep_clipboard: bool,
) -> DeliveryStatus {
    let Some(target) = target else {
        return manual(
            "NO_TEXT_TARGET",
            "No se pudo confirmar un campo de texto compatible; el dictado sigue disponible en Inicio",
        );
    };
    if text.trim().is_empty() {
        return manual("EMPTY_TEXT", "No hay texto que enviar");
    }
    let units = text.encode_utf16().collect::<Vec<_>>();
    if units.len() > 1_000_000 {
        return manual(
            "TEXT_TOO_LONG",
            "El texto es demasiado largo para el envío directo; cópialo manualmente",
        );
    }
    if crate::transcription::cancelled() { return manual("CANCELLED","Dictado cancelado"); }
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
    if !tracker.input_unchanged(target){return manual("TARGET_INPUT_CHANGED","El destino cambió antes de pegar");}
    if let Err((code, reason)) = restore_target(target, tracker) {
        return manual(code, reason);
    }
    if !native_edit(target) && [VK_CONTROL, VK_MENU, VK_SHIFT]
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
    if !tracker.input_unchanged(target){return manual("TARGET_INPUT_CHANGED","El destino cambió antes de pegar");}
    if let Err((code, reason)) = restore_target(target, tracker) {
        return manual(code, reason);
    }
    if !clipboard.is_current() {
        return manual(
            "CLIPBOARD_CHANGED",
            "Cambió el portapapeles antes de pegar; el texto sigue disponible en Vozbit",
        );
    }
    if !native_edit(target) && [VK_CONTROL, VK_MENU, VK_SHIFT]
        .into_iter()
        .any(|key| (unsafe { GetAsyncKeyState(key as i32) } as u16 & 0x8000) != 0)
    {
        return manual(
            "MODIFIERS_HELD",
            "Suelta las teclas antes de insertar el texto",
        );
    }
    if crate::transcription::cancelled(){return manual("CANCELLED","Dictado cancelado");}
    if !tracker.input_unchanged(target){return manual("TARGET_INPUT_CHANGED","El destino cambió antes de pegar");}
    if !native_edit(target) && (unsafe{GetForegroundWindow()} as usize!=target.hwnd || !matches!(tracker.verify(target),FocusVerification::Matched)){
        return manual("TARGET_FOCUS_CHANGED","El campo cambió antes del pegado; el dictado sigue disponible en Vozbit");
    }
    // The observation already carries the exact post-insertion value. Avoid a
    // second UI Automation roundtrip unless the editor lacks an observation.
    let observation=tracker.observation(target,text);
    let expected=observation.as_ref().map(|anchor| anchor.baseline.clone())
        .or_else(|| tracker.expected(target,text));
    let events = [
        key_event(VK_CONTROL, false),
        key_event(VK_V, false),
        key_event(VK_V, true),
        key_event(VK_CONTROL, true),
    ];
    let enter_revision=crate::input_intent::revision();
    if crate::transcription::cancelled(){return manual("CANCELLED","Dictado cancelado");}
    if !tracker.input_unchanged(target){return manual("TARGET_INPUT_CHANGED","El destino cambió antes de pegar");}
    if !native_edit(target)&&unsafe{GetForegroundWindow()} as usize!=target.hwnd{return manual("TARGET_FOCUS_CHANGED","La ventana cambió antes del pegado; el dictado sigue disponible en Vozbit");}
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
            // A timeout does not prove the destination will never handle WM_PASTE.
            clipboard.keep_payload();
            return unconfirmed(target,"El editor no confirmó el pegado a tiempo. El dictado sigue en Inicio y en el portapapeles; comprueba el destino antes de volver a pegar").with_observation(observation);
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
        if sent>0{
            let release=[key_event(VK_V,true),key_event(VK_CONTROL,true)];
            unsafe{SendInput(release.len() as u32,release.as_ptr(),std::mem::size_of::<INPUT>() as i32);}
            clipboard.keep_payload();
            return unconfirmed(target,"Windows aceptó solo parte de las teclas. No se repitió el envío; el texto sigue en Inicio y en el portapapeles").with_observation(observation);
        }
        return manual("INPUT_REJECTED", "Windows no aceptó todas las teclas. El texto sigue disponible para copia manual; un destino elevado puede bloquear el envío");
    }
    let started = Instant::now();
    let mut verified = false;
    while expected.is_some() && started.elapsed() < Duration::from_millis(900) {
        std::thread::sleep(Duration::from_millis(20));
        match expected.as_deref().and_then(|expected|native_contains(target, expected).or_else(|| tracker.contains(target, expected))) {
            Some(true) => {
                verified = true;
                break;
            }
            Some(false) => {}
            None => {}
        }
    }
    // Until confirmed, a delayed editor might still read this payload.
    if !verified{clipboard.keep_payload();}
    let warning = clipboard.restore().err();
    if !verified{return unconfirmed(target,"No se pudo confirmar el pegado. El dictado queda en Inicio y en el portapapeles; comprueba el campo antes de volver a pegar").with_observation(observation);}
    DeliveryStatus {
        sent: true,
        verified,
        enter_sent: false,
        enter_revision: Some(enter_revision),
        actual_target: Some(target),
        observation,
        code: warning.as_ref().map(|_| "CLIPBOARD_RESTORE".into()),
        reason: warning,
    }
}

pub(crate) fn maybe_enter(tracker:Option<&TargetTracker>,target:Option<DeliveryTarget>,status:&mut DeliveryStatus,enabled:bool){
    if !enabled||!status.sent||!status.verified||status.enter_sent{return;}
    match enter_confirmed(tracker,status.actual_target.or(target),status.enter_revision){
        Ok(())=>status.enter_sent=true,
        Err(())=>{status.code=Some("AUTO_ENTER_SKIPPED".into());status.reason=Some("El texto se pegó, pero no se pulsó Enter porque no se pudo confirmar el foco o había teclas pulsadas. Puedes enviarlo manualmente.".into());}
    }
}

fn enter_confirmed(tracker:Option<&TargetTracker>,target:Option<DeliveryTarget>,revision:Option<u64>)->Result<(),()>{
    if crate::transcription::cancelled(){return Err(());}
    let revision=revision.filter(|value|*value==crate::input_intent::revision()).ok_or(())?;
    let tracker=tracker.ok_or(())?;let target=target.ok_or(())?;
    validate_window(target).map_err(|_|())?;
    focus_native_after_paste(target)?;
    if !enter_focus_matches(tracker,target){return Err(());}
    // UIA may yield. Check the foreground once more immediately before input.
    if !enter_input_allowed(target,revision){return Err(());}
    press_enter_key()
}

fn press_enter_key()->Result<(),()>{
    let events=[key_event(VK_RETURN,false),key_event(VK_RETURN,true)];
    let sent=unsafe{SendInput(events.len() as u32,events.as_ptr(),std::mem::size_of::<INPUT>() as i32)};
    if sent==events.len() as u32{Ok(())}else{Err(())}
}

fn enter_input_allowed(target:DeliveryTarget,revision:u64)->bool{
    !crate::transcription::cancelled()
        &&revision==crate::input_intent::revision()
        &&unsafe{GetForegroundWindow()} as usize==target.hwnd
        &&[VK_CONTROL,VK_MENU,VK_SHIFT,VK_LWIN,VK_RWIN,VK_RETURN].into_iter().all(|key|(unsafe{GetAsyncKeyState(key as i32)} as u16&0x8000)==0)
}

fn enter_focus_matches(tracker:&TargetTracker,target:DeliveryTarget)->bool{
    let until=Instant::now()+Duration::from_millis(300);
    loop{
        if unsafe{GetForegroundWindow()} as usize!=target.hwnd{return false;}
        let matched=matches!(tracker.verify(target),FocusVerification::Matched);
        if matched{return unsafe{GetForegroundWindow()} as usize==target.hwnd;}
        if Instant::now()>=until{return false;}std::thread::sleep(Duration::from_millis(15));
    }
}

fn focus_native_after_paste(target:DeliveryTarget)->Result<(),()>{
    if !native_edit(target){return Ok(());}
    // Retain the caret AFTER the paste. Restoring the dictation's original
    // selection here would insert the newline before the delivered text.
    let(mut start,mut end,mut result)=(0u32,0u32,0usize);
    if unsafe{SendMessageTimeoutW(target.focus as _,0x00B0,(&mut start as *mut u32) as usize,(&mut end as *mut u32) as isize,SMTO_ABORTIFHUNG,300,&mut result)}==0{return Err(());}
    activate_native_window(target);focus_native_control(target);
    if unsafe{GetForegroundWindow()} as usize!=target.hwnd{return Err(());}
    if gui_thread_info().is_none_or(|info|info.hwndFocus as usize!=target.focus){return Err(());}
    if unsafe{SendMessageTimeoutW(target.focus as _,0x00B1,start as usize,end as isize,SMTO_ABORTIFHUNG,300,&mut result)}==0{return Err(());}
    Ok(())
}
