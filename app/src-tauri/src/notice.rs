use std::{path::{Path,PathBuf},sync::OnceLock};
use tauri::{AppHandle,Manager};
use windows::{core::{HSTRING,PCWSTR},Data::Xml::Dom::XmlDocument,UI::Notifications::{ToastNotification,ToastNotificationManager}};
use windows::Win32::{System::{Com::CoIncrementMTAUsage,WinRT::{RoInitialize,RoUninitialize,RO_INIT_MULTITHREADED}},UI::Shell::SetCurrentProcessExplicitAppUserModelID};
use windows_sys::Win32::System::Registry::{RegCreateKeyW,RegSetValueExW,RegCloseKey,HKEY,HKEY_CURRENT_USER,REG_SZ};

pub(crate) const APP_ID:&str="com.voicetext.local";
const ICON:&[u8]=include_bytes!("../icons/128x128.png");
static REGISTERED_ICON:OnceLock<PathBuf>=OnceLock::new();

fn wide(value:&str)->Vec<u16>{value.encode_utf16().chain(Some(0)).collect()}
pub(crate) fn set_process_identity(){
    if let Err(error)=unsafe{SetCurrentProcessExplicitAppUserModelID(PCWSTR(wide(APP_ID).as_ptr()))}{eprintln!("No se pudo establecer la identidad de Vozbit: {error}");}
}
struct RegistryKey(HKEY);
impl Drop for RegistryKey{fn drop(&mut self){unsafe{RegCloseKey(self.0);}}}
fn register_value(key:&RegistryKey,name:&str,value:&str)->Result<(),String>{
    let data=wide(value);let name=wide(name);
    let result=unsafe{RegSetValueExW(key.0,name.as_ptr(),0,REG_SZ,data.as_ptr().cast(),(data.len()*2) as u32)};
    if result==0{Ok(())}else{Err(format!("No se pudo registrar la identidad de notificaciones ({result})"))}
}
fn register(icon:&Path)->Result<(),String>{
    let path=wide(&format!("Software\\Classes\\AppUserModelId\\{APP_ID}"));let mut handle=std::ptr::null_mut();
    let result=unsafe{RegCreateKeyW(HKEY_CURRENT_USER,path.as_ptr(),&mut handle)};
    if result!=0{return Err(format!("Windows no permitió registrar las notificaciones ({result})"));}
    let key=RegistryKey(handle);
    register_value(&key,"DisplayName","Vozbit")?;
    register_value(&key,"IconUri",&icon.to_string_lossy())
}
pub(crate) fn initialize(app:&AppHandle)->Result<PathBuf,String>{
    if let Some(icon)=REGISTERED_ICON.get(){return Ok(icon.clone());}
    let icon=app.path().app_local_data_dir().map_err(|e|e.to_string())?.join("notifications/vozbit.png");
    std::fs::create_dir_all(icon.parent().ok_or("Ruta de icono inválida")?).map_err(|e|e.to_string())?;
    if std::fs::read(&icon).ok().as_deref()!=Some(ICON){std::fs::write(&icon,ICON).map_err(|e|e.to_string())?;}
    register(&icon)?;let _=REGISTERED_ICON.set(icon.clone());Ok(icon)
}
fn escape_xml(value:&str)->String{
    value.chars().filter(|c|matches!(*c,'\t'|'\n'|'\r')||(*c>=' '&&!matches!(*c,'\u{fffe}'|'\u{ffff}'))).take(2000).map(|c|match c{'&'=>"&amp;".into(),'<'=>"&lt;".into(),'>'=>"&gt;".into(),'"'=>"&quot;".into(),'\''=>"&apos;".into(),_=>c.to_string()}).collect()
}
fn toast_xml(message:&str,icon:&Path)->Result<String,String>{
    let uri=reqwest::Url::from_file_path(icon).map_err(|_|"Ruta de icono inválida")?;
    Ok(format!("<toast><visual><binding template=\"ToastGeneric\"><image placement=\"appLogoOverride\" src=\"{}\"/><text>Vozbit</text><text>{}</text></binding></visual></toast>",escape_xml(uri.as_str()),escape_xml(message)))
}
struct Runtime(bool);
// WinRT caches agile activation factories process-wide. Keep their MTA alive
// when a short-lived dictation/learning worker finishes its last notification.
static MTA_ALIVE:OnceLock<Result<(),String>>=OnceLock::new();
impl Runtime{
    fn initialize()->Result<Self,String>{
        MTA_ALIVE.get_or_init(||unsafe{CoIncrementMTAUsage()}.map(|_|()).map_err(|error|error.to_string())).clone()?;
        match unsafe{RoInitialize(RO_INIT_MULTITHREADED)}{Ok(())=>Ok(Self(true)),Err(error) if error.code().0 as u32==0x80010106=>Ok(Self(false)),Err(error)=>Err(error.to_string())}
    }
}
impl Drop for Runtime{fn drop(&mut self){if self.0{unsafe{RoUninitialize();}}}}
fn create_toast(message:&str,icon:&Path)->Result<ToastNotification,String>{
    let document=XmlDocument::new().map_err(|e|e.to_string())?;
    document.LoadXml(&HSTRING::from(toast_xml(message,icon)?)).map_err(|e|e.to_string())?;
    ToastNotification::CreateToastNotification(&document).map_err(|e|e.to_string())
}
fn send(message:&str,icon:&Path)->Result<(),String>{
    let _runtime=Runtime::initialize()?;
    let toast=create_toast(message,icon)?;
    let notifier=ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID)).map_err(|e|e.to_string())?;
    notifier.Show(&toast).map_err(|e|e.to_string())
}
fn undo_xml(message: &str, icon: &Path, multiple: bool) -> Result<String, String> {
    let label = if multiple { "Deshacer la última" } else { "Deshacer" };
    Ok(toast_xml(message, icon)?.replace("</toast>", &format!(
        r#"<actions><action content="{label}" arguments="undo" activationType="foreground"/></actions></toast>"#
    )))
}

fn send_learning(app: &AppHandle, message: &str, id: i64, multiple: bool) -> Result<(), String> {
    use windows::{core::{Interface, IInspectable}, Foundation::TypedEventHandler, UI::Notifications::ToastActivatedEventArgs};
    use std::{collections::VecDeque, sync::Mutex};
    static ACTIVE: Mutex<VecDeque<ToastNotification>> = Mutex::new(VecDeque::new());
    let icon = initialize(app)?;
    let _runtime = Runtime::initialize()?;
    let document = XmlDocument::new().map_err(|e|e.to_string())?;
    let xml = undo_xml(message, &icon, multiple)?;
    document.LoadXml(&HSTRING::from(xml)).map_err(|e|e.to_string())?;
    let toast = ToastNotification::CreateToastNotification(&document).map_err(|e|e.to_string())?;
    let handle = app.clone();
    let activate = TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, args| {
        let undo = args.as_ref()
            .and_then(|args| args.cast::<ToastActivatedEventArgs>().ok())
            .and_then(|args| args.Arguments().ok())
            .is_some_and(|arg| arg.to_string() == "undo");
        if undo {
            let result = crate::storage::learning_memory::learning_undo(handle.clone(), id);
            show(&handle, result.as_ref().err().map(String::as_str).unwrap_or("Aprendizaje deshecho."));
        }
        Ok(())
    });
    toast.Activated(&activate).map_err(|e|e.to_string())?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))
        .and_then(|notifier| notifier.Show(&toast)).map_err(|e|e.to_string())?;
    if let Ok(mut active) = ACTIVE.lock() {
        active.push_back(toast);
        if active.len() > 30 { active.pop_front(); }
    }
    Ok(())
}

pub(crate) fn learned(app: &AppHandle, message: &str, id: i64, multiple: bool) {
    if send_learning(app, message, id, multiple).is_err() { show(app, message); }
}

pub fn show(app:&AppHandle,message:&str){
    if let Err(error)=initialize(app).and_then(|icon|send(message,&icon)){eprintln!("No se pudo mostrar la notificación de Vozbit: {error}");}
}

#[cfg(test)]
pub(crate) fn history_contains(fragment:&str)->bool{
    let fragment=fragment.to_owned();let(sender,receiver)=std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move ||{let _=sender.send(history_contains_in_mta(&fragment));});
    receiver.recv_timeout(std::time::Duration::from_secs(8)).unwrap_or(false)
}
#[cfg(test)]
fn history_contains_in_mta(fragment:&str)->bool{
    let Ok(_runtime)=Runtime::initialize()else{return false;};
    (||->windows::core::Result<bool>{
        let items=ToastNotificationManager::History()?.GetHistoryWithId(&HSTRING::from(APP_ID))?;
        for index in 0..items.Size()?{if items.GetAt(index)?.Content()?.GetXml()?.to_string().contains(fragment){return Ok(true);}}
        Ok(false)
    })().unwrap_or(false)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn learning_action_does_not_embed_user_text_in_arguments() {
        let xml = undo_xml("a < b", Path::new(r"C:\app\icon.png"), false).unwrap();
        assert!(xml.contains("a &lt; b"));
        assert!(xml.contains(r#"content="Deshacer" arguments="undo""#));
        assert!(!toast_xml("Normal", Path::new(r"C:\app\icon.png")).unwrap().contains("<action"));
    }
    #[test]fn app_identity_matches_the_installer(){let config:serde_json::Value=serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();assert_eq!(config["identifier"],APP_ID);}
    #[test]fn message_and_icon_are_safe_xml(){let icon=Path::new("C:\\Vozbit prueba\\icono.png");let xml=toast_xml("Error <A> & \"B\"\0 🌻",icon).unwrap();assert!(xml.contains("appLogoOverride"));assert!(xml.contains("Error &lt;A&gt; &amp; &quot;B&quot; 🌻"));assert!(!xml.contains('\0'));assert!(xml.contains("Vozbit%20prueba"));}
    #[test]
    #[ignore="Shows and removes one owned Vozbit notification and verifies its Windows history identity"]
    fn windows_accepts_vozbit_notification_with_its_own_icon(){
        let icon=PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join(APP_ID).join("notifications/vozbit.png");
        std::fs::create_dir_all(icon.parent().unwrap()).unwrap();std::fs::write(&icon,ICON).unwrap();register(&icon).unwrap();set_process_identity();
        let _runtime=Runtime::initialize().unwrap();let toast=create_toast("Verificación local de notificaciones.",&icon).unwrap();
        let tag=HSTRING::from(format!("check-{}",std::process::id()));let group=HSTRING::from("vozbit-check");let app_id=HSTRING::from(APP_ID);
        toast.SetTag(&tag).unwrap();toast.SetGroup(&group).unwrap();
        let notifier=ToastNotificationManager::CreateToastNotifierWithId(&app_id).unwrap();notifier.Show(&toast).unwrap();
        let history=ToastNotificationManager::History().unwrap();let until=std::time::Instant::now()+std::time::Duration::from_secs(8);
        loop{
            let items=history.GetHistoryWithId(&app_id).unwrap();let mut found=false;
            for index in 0..items.Size().unwrap(){let item=items.GetAt(index).unwrap();if item.Tag().unwrap()==tag{let xml=item.Content().unwrap().GetXml().unwrap().to_string();assert!(xml.contains("Vozbit"));assert!(xml.contains("appLogoOverride"));assert!(xml.contains("vozbit.png"));found=true;}}
            if found{break;}assert!(std::time::Instant::now()<until,"Windows did not retain the Vozbit notification");std::thread::sleep(std::time::Duration::from_millis(100));
        }
        history.RemoveGroupedTagWithId(&tag,&group,&app_id).unwrap();
    }
}
