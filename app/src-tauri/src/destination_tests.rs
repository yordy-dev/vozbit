use crate::{input_intent, delivery, transcription};
use serde_json::{json,Value};
use std::{path::PathBuf,process::{Child,Command,Stdio},time::{Duration,Instant}};
struct Fixture { path:PathBuf, child:Child, sequence:u32 }

#[test]
#[ignore="Verifies a password choice cannot redirect the dictation to the preceding chat"]
fn a_protected_field_never_falls_back_to_the_previous_chat(){
    transcription::reset_cancel();let mut fixture=Fixture::native();
    fixture.command(json!({"operation":"focus","page":"a","value":"Conversación anterior"}));
    let service=delivery::TargetTracker::start();let session=service.begin();assert!(session.freeze().is_some());
    fixture.command(json!({"operation":"focus","page":"b","value":"prueba privada","password":true}));
    let target=session.freeze();assert!(target.is_none());
    let result=delivery::deliver(Some(&session),target,"No enviar a ningún campo",false);assert!(!result.sent);
    let actual=fixture.command(json!({"operation":"read"}));assert_eq!(actual["a"],"Conversación anterior");assert_eq!(actual["b"],"prueba privada");
}

#[test]
#[ignore="Uses owned local editors to reproduce choosing ChatGPT after visiting another app"]
fn retained_service_follows_the_last_click_before_and_after_processing(){
    transcription::reset_cancel();let mut native=Fixture::native();
    let native_pid=native.wait_json("ready.json")["pid"].as_u64().unwrap() as u32;
    native.command(json!({"operation":"focus","page":"a","value":"Antes: final.","start":7}));
    let service=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(150));
    native.command(json!({"operation":"navigate"}));
    {
        let session=service.begin();let target=session.freeze();assert_eq!(delivery::process_id(target),Some(native_pid));
        let result=delivery::deliver(Some(&session),target,"primer ",false);assert!(result.sent&&result.verified,"{}",serde_json::to_string(&result).unwrap());
        assert_eq!(native.command(json!({"operation":"read"}))["a"],"Antes: primer final.");
    }
    {
        let session=service.begin();let old=session.freeze();
        native.command(json!({"operation":"focus","page":"b","value":"Inicio: fin","start":8}));
        let result=delivery::deliver(Some(&session),old,"nuevo ",false);assert!(result.sent&&result.verified,"{}",serde_json::to_string(&result).unwrap());
        let actual=native.command(json!({"operation":"read"}));assert_eq!(actual["b"],"Inicio: nuevo fin");assert_eq!(actual["a"],"Antes: primer final.");assert_eq!(actual["changesB"],1);
    }
    {
        native.command(json!({"operation":"focus","page":"a","value":"hola hola","start":4}));
        let session=service.begin();let old=session.freeze();
        native.command(json!({"operation":"navigate"}));
        native.command(json!({"operation":"focus","page":"a","start":0}));
        let result=delivery::deliver(Some(&session),old,"hola ",false);assert!(result.sent&&result.verified,"{}",serde_json::to_string(&result).unwrap());
        let actual=native.command(json!({"operation":"read"}));assert_eq!(actual["a"],"hola hola hola");assert_eq!(actual["changesA"],1);
    }
    let mut browser=Fixture::browser();let paragraph="Mensaje repetido. Fórmula: 2⁸ y log₂(32). 🌻 ".repeat(300);
    for page in ["a","b"]{
        browser.command(json!({"operation":"focus","page":page,"value":"Antes: ","start":7}));
        std::thread::sleep(Duration::from_millis(100));
        native.command(json!({"operation":"navigate"}));let session=service.begin();let target=session.freeze();
        browser.command(json!({"operation":"focus","page":page,"value":"Antes: ","start":7}));
        let result=delivery::deliver(Some(&session),target,&paragraph,false);assert!(result.sent&&result.verified,"{}",serde_json::to_string(&result).unwrap());
        let actual=browser.command(json!({"operation":"read"}));assert_eq!(actual[page]["value"],format!("Antes: {paragraph}"));assert_eq!(actual[page]["inputs"],1);
    }
    std::fs::write(native.path.join("retained-results.json"),"{\"before_start\":true,\"late_field_choice\":true,\"late_caret\":true,\"repeated_text\":true,\"long_browser_fields\":true}").unwrap();
}
#[test]
#[ignore="Checks optional Enter against isolated local chats, never real messages"]
fn optional_enter_sends_once_only_after_a_verified_paste_in_the_same_field(){
    transcription::reset_cancel();let mut browser=Fixture::browser();let pid=browser.wait_json("ready.json")["pid"].as_u64().unwrap() as u32;let text="Texto completo: 2⁸, log₂(32) y girasoles. 🌻";
    for enabled in [false,true]{for page in ["a","b"]{
        browser.command(json!({"operation":"focus","page":page,"submit_on_enter":true}));let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(200));let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(pid));
        let mut status=delivery::deliver(Some(&tracker),target,text,false);assert!(status.sent&&status.verified);delivery::maybe_enter(Some(&tracker),target,&mut status,enabled);delivery::maybe_enter(Some(&tracker),target,&mut status,enabled);
        assert_eq!(status.enter_sent,enabled,"{}",serde_json::to_string(&status).unwrap());let actual=browser.command(json!({"operation":"read"}));assert_eq!(actual[page]["submits"],if enabled{1}else{0});assert_eq!(actual[page]["enters"],if enabled{1}else{0});
        if enabled{assert_eq!(actual[page]["submitted"],text);assert_eq!(actual[page]["value"],"");}else{assert_eq!(actual[page]["value"],text);}
    }}
    for guard in ["unverified","cancelled","focus_changed"]{
        browser.command(json!({"operation":"focus","page":"b","submit_on_enter":true}));
        browser.command(json!({"operation":"focus","page":"a","submit_on_enter":true}));let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(200));let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(pid));
        let mut status=delivery::deliver(Some(&tracker),target,text,false);assert!(status.sent&&status.verified);
        match guard{"unverified"=>status.verified=false,"cancelled"=>transcription::cancel(),_=>{browser.command(json!({"operation":"focus","page":"b","submit_on_enter":true}));}}
        delivery::maybe_enter(Some(&tracker),target,&mut status,true);transcription::reset_cancel();assert!(!status.enter_sent);let actual=browser.command(json!({"operation":"read"}));assert_eq!(actual["a"]["enters"],0);assert_eq!(actual["a"]["value"],text);assert_eq!(actual["b"]["enters"],0);
    }
    let mut skipped=delivery::skipped();delivery::maybe_enter(None,None,&mut skipped,true);assert!(!skipped.enter_sent);
    {
        let mut native=Fixture::native();let native_pid=native.wait_json("ready.json")["pid"].as_u64().unwrap() as u32;
        native.command(json!({"operation":"focus","page":"a","value":"Antes: fin.","start":7}));let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(200));native.command(json!({"operation":"navigate"}));let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(native_pid));
        let mut status=delivery::deliver(Some(&tracker),target,"Mensaje",false);assert!(status.sent&&status.verified);delivery::maybe_enter(Some(&tracker),target,&mut status,true);assert!(status.enter_sent,"{}",serde_json::to_string(&status).unwrap());std::thread::sleep(Duration::from_millis(100));let actual=native.command(json!({"operation":"read"}));assert_eq!(actual["a"].as_str().unwrap().replace("\r\n","\n"),"Antes: Mensaje\nfin.");
    }
    std::fs::write(browser.path.join("enter-results.json"),"{\"on\":true,\"off\":true,\"single_enter\":true,\"unverified\":true,\"cancelled\":true,\"focus_changed\":true}").unwrap();
}
#[test]
#[ignore="Verifies native UI Automation tab restoration with browser extensions disabled"]
fn browser_fields_return_to_the_chosen_tab_without_an_extension(){
    transcription::reset_cancel();let mut browser=Fixture::browser();let pid=browser.wait_json("ready.json")["pid"].as_u64().unwrap() as u32;
    for page in ["a","b"]{
        browser.command(json!({"operation":"focus","page":page,"value":"Antes: ","start":7}));
        let tracker=delivery::TargetTracker::start();let until=Instant::now()+Duration::from_secs(3);while delivery::process_id(tracker.snapshot())!=Some(pid){assert!(Instant::now()<until,"Initial browser destination missing");std::thread::sleep(Duration::from_millis(30));}
        browser.command(json!({"operation":"navigate","page":"notes"}));let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(pid));
        let result=delivery::deliver(Some(&tracker),target,"Todo el dictado, 2⁸ y log₂(32).",false);assert!(result.sent&&result.verified,"{}",serde_json::to_string(&result).unwrap());
        let actual=browser.command(json!({"operation":"read"}));assert_eq!(actual[page]["value"],"Antes: Todo el dictado, 2⁸ y log₂(32).");assert_eq!(actual["notes"]["auto"],"Buscador automático");assert_eq!(actual[page]["inputs"],1);assert_eq!(actual[page]["submits"],0);
    }
    std::fs::write(browser.path.join("native-tab-results.json"),"{\"textarea\":true,\"contenteditable\":true,\"extensions\":false}").unwrap();
}
impl Fixture {
    fn native() -> Self {
        use std::os::windows::process::CommandExt;
        let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path=root.join(format!("analysis/destination-native-{}-{}",std::process::id(),input_intent::now_ms()));std::fs::create_dir_all(&path).unwrap();
        let log=std::fs::File::create(path.join("fixture.log")).unwrap();
        let child=Command::new("pwsh").args(["-NoProfile","-File"]).arg(root.join("app/tests/destination-native-target.ps1")).arg("-Directory").arg(&path).creation_flags(0x08000000).stdout(Stdio::from(log.try_clone().unwrap())).stderr(Stdio::from(log)).spawn().unwrap();
        let fixture=Self{path,child,sequence:0};fixture.wait_json("ready.json");fixture
    }
    fn browser() -> Self {
        let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path=root.join(format!("analysis/destination-check-{}-{}",std::process::id(),input_intent::now_ms()));
        std::fs::create_dir_all(&path).unwrap();
        let log=std::fs::File::create(path.join("fixture.log")).unwrap();
        let mut command=Command::new("node");command.arg(root.join("app/tests/destination-browser-target.mjs")).arg(&path).stdout(Stdio::from(log.try_clone().unwrap())).stderr(Stdio::from(log));
        let child=command.spawn().unwrap();
        let fixture=Self{path,child,sequence:0}; fixture.wait_json("ready.json");fixture
    }
    fn wait_json(&self,name:&str)->Value {
        let until=Instant::now()+Duration::from_secs(60);
        loop {
            if let Ok(error)=std::fs::read_to_string(self.path.join("error.txt")){if !error.is_empty(){panic!("Fixture: {error}");}}
            if let Ok(bytes)=std::fs::read(self.path.join(name)){if let Ok(value)=serde_json::from_slice(&bytes){return value;}}
            assert!(Instant::now()<until,"Fixture timeout: {name}; {}",self.path.display());
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    fn command(&mut self,message:Value)->Value {
        self.sequence+=1;std::fs::write(self.path.join(format!("command-{}.json",self.sequence)),serde_json::to_vec(&message).unwrap()).unwrap();
        let reply=self.wait_json(&format!("response-{}.json",self.sequence));assert_eq!(reply["ok"],true,"{reply}");reply["result"].clone()
    }
}

#[test]
#[ignore="Verifies retained UI Automation elements in a modern editor without an extension"]
fn modern_text_fields_restore_their_caret_after_another_window(){
    transcription::reset_cancel();let mut browser=Fixture::browser();let mut native=Fixture::native();let pid=browser.wait_json("ready.json")["pid"].as_u64().unwrap() as u32;
    for page in ["a","b"]{
        browser.command(json!({"operation":"focus","page":page,"value":"Antes: ","start":7}));
        let tracker=delivery::TargetTracker::start();let until=Instant::now()+Duration::from_secs(3);while delivery::process_id(tracker.snapshot())!=Some(pid){assert!(Instant::now()<until,"Modern field must be identified");std::thread::sleep(Duration::from_millis(30));}
        native.command(json!({"operation":"navigate"}));let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(pid),"Never paste outside the isolated modern editor");
        let result=delivery::deliver(Some(&tracker),target,"Mensaje completo, 2⁸ y log₂(32).",false);assert!(result.sent&&result.verified,"{}",serde_json::to_string(&result).unwrap());
        let actual=browser.command(json!({"operation":"read"}));assert_eq!(actual[page]["value"],"Antes: Mensaje completo, 2⁸ y log₂(32).");
    }
    std::fs::write(browser.path.join("uia-results.json"),"{\"textarea\":true,\"contenteditable\":true}").unwrap();
}

#[test]
#[ignore="Opens disposable native windows to verify focus intent and background delivery"]
fn native_destinations_keep_the_field_and_selection_between_windows(){

    transcription::reset_cancel();let mut fixture=Fixture::native();let pid=fixture.wait_json("ready.json")["pid"].as_u64().unwrap() as u32;
    let cases=[("a",false),("b",true)];
    for (page,change) in cases {
        fixture.command(json!({"operation":"focus","page":"a","value":"Antes: fin.","start":7}));
        let tracker=delivery::TargetTracker::start();let until=Instant::now()+Duration::from_secs(3);
        while delivery::process_id(tracker.snapshot())!=Some(pid){assert!(Instant::now()<until,"Native field was not identified");std::thread::sleep(Duration::from_millis(30));}
        if change {fixture.command(json!({"operation":"focus","page":"b","value":""}));std::thread::sleep(Duration::from_millis(200));}
        fixture.command(json!({"operation":"navigate"}));std::thread::sleep(Duration::from_millis(200));
        let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(pid),"Never paste outside the disposable native fixture");
        let result=delivery::deliver(Some(&tracker),target,"Dictado completo. ",false);assert!(result.sent&&result.verified,"{}",serde_json::to_string(&result).unwrap());
        let actual=fixture.command(json!({"operation":"read"}));assert_eq!(actual[page],if change{"Dictado completo. "}else{"Antes: Dictado completo. fin."});assert_eq!(actual["readerActive"],true,"WM_PASTE must not steal foreground");
    }
    fixture.command(json!({"operation":"focus","page":"a","value":""}));
    let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(250));fixture.command(json!({"operation":"tab"}));std::thread::sleep(Duration::from_millis(200));fixture.command(json!({"operation":"navigate"}));std::thread::sleep(Duration::from_millis(200));
    let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(pid));let result=delivery::deliver(Some(&tracker),target,"Con teclado",false);let actual=fixture.command(json!({"operation":"read"}));assert!(result.sent&&result.verified,"{}; {actual}",serde_json::to_string(&result).unwrap());assert_eq!(actual["b"],"Dictado completo. Con teclado");drop(tracker);
    fixture.command(json!({"operation":"focus","page":"a","value":""}));let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(200));fixture.command(json!({"operation":"destroy"}));fixture.command(json!({"operation":"navigate"}));let target=tracker.freeze();let result=delivery::deliver(Some(&tracker),target,"No insertar",false);assert!(!result.sent);
    std::fs::write(fixture.path.join("results.json"),serde_json::to_vec_pretty(&json!({"background":true,"explicit_change":true,"keyboard":true,"closed_field":true})).unwrap()).unwrap();println!("Native destinations checked: {}",fixture.path.display());
}

#[test]
#[ignore="Uses disposable browser and native windows to verify destination changes across apps"]
fn destinations_follow_explicit_choices_across_applications(){
    transcription::reset_cancel();
    let mut browser=Fixture::browser();let mut native=Fixture::native();let native_pid=native.wait_json("ready.json")["pid"].as_u64().unwrap() as u32;
    native.command(json!({"operation":"focus","page":"a","value":""}));
    {
        let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(200));browser.command(json!({"operation":"navigate","page":"notes","activate":true}));let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(native_pid));let result=delivery::deliver(Some(&tracker),target,"Sigue en el editor original",false);assert!(result.sent&&result.verified);assert_eq!(native.command(json!({"operation":"read"}))["a"],"Sigue en el editor original");
    }
    native.command(json!({"operation":"focus","page":"a","value":""}));
    {
        let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(200));browser.command(json!({"operation":"focus","page":"b"}));browser.command(json!({"operation":"navigate","page":"notes"}));let target=tracker.freeze();assert_eq!(delivery::process_id(target),browser.wait_json("ready.json")["pid"].as_u64().map(|n|n as u32));let result=delivery::deliver(Some(&tracker),target,"Ahora en el chat elegido",false);assert!(result.sent&&result.verified);assert_eq!(browser.command(json!({"operation":"read"}))["b"]["value"],"Ahora en el chat elegido");assert_eq!(native.command(json!({"operation":"read"}))["a"],"");
    }
    browser.command(json!({"operation":"focus","page":"a"}));
    {
        let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(200));native.command(json!({"operation":"focus","page":"b","value":""}));std::thread::sleep(Duration::from_millis(200));browser.command(json!({"operation":"navigate","page":"notes","activate":true}));let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(native_pid));let result=delivery::deliver(Some(&tracker),target,"Ahora en Windows",false);assert!(result.sent&&result.verified);assert_eq!(native.command(json!({"operation":"read"}))["b"],"Ahora en Windows");assert_eq!(browser.command(json!({"operation":"read"}))["a"]["value"],"");
    }
    std::fs::write(browser.path.join("cross-app-results.json"),"{\"native_to_browser_navigation\":true,\"native_to_browser_choice\":true,\"browser_to_native_choice\":true}").unwrap();
}
impl Drop for Fixture { fn drop(&mut self){let _=std::fs::write(self.path.join("quit"),"");for _ in 0..100{if self.child.try_wait().ok().flatten().is_some(){return;}std::thread::sleep(Duration::from_millis(30));}let _=self.child.kill();let _=self.child.wait();} }

#[test]
#[ignore="Exercises long native browser pastes, keyboard choices, cancellation and unavailable fields"]
fn native_browser_delivery_is_complete_and_never_guesses_a_closed_field(){
    transcription::reset_cancel();let mut browser=Fixture::browser();let pid=browser.wait_json("ready.json")["pid"].as_u64().unwrap() as u32;
    let paragraph="Hola, mi compañera revisa 2⁸, log₂(32) y 3x + 4 = 0. 🌻\n".repeat(1200)+"Fin del dictado.";
    for page in ["a","b"]{
        browser.command(json!({"operation":"focus","page":page}));let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(200));browser.command(json!({"operation":"navigate","page":"notes"}));let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(pid));
        let result=delivery::deliver(Some(&tracker),target,&paragraph,false);assert!(result.sent&&result.verified,"{}",serde_json::to_string(&result).unwrap());let actual=browser.command(json!({"operation":"read"}));assert_eq!(actual[page]["value"].as_str(),Some(paragraph.as_str()));assert_eq!(actual[page]["inputs"],1);assert_eq!(actual[page]["submits"],0);
    }
    browser.command(json!({"operation":"focus","page":"a"}));{
        let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(200));assert_eq!(browser.command(json!({"operation":"tab"}))["active"],"second");browser.command(json!({"operation":"navigate","page":"notes"}));let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(pid));let result=delivery::deliver(Some(&tracker),target,"Elegido con Tab",false);assert!(result.sent&&result.verified);let actual=browser.command(json!({"operation":"read"}));assert_eq!(actual["a"]["second"],"Elegido con Tab");assert_eq!(actual["a"]["value"],"");
    }
    for operation in ["reload","close"]{
        browser.command(json!({"operation":"focus","page":"a"}));let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(200));browser.command(json!({"operation":operation,"page":"a"}));browser.command(json!({"operation":"navigate","page":"notes"}));let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(pid));let result=delivery::deliver(Some(&tracker),target,"No pegar en otro sitio",false);assert!(!result.sent,"{}",serde_json::to_string(&result).unwrap());assert_eq!(browser.command(json!({"operation":"read"}))["notes"]["auto"],"Buscador automático");
    }
    browser.command(json!({"operation":"focus","page":"a"}));{
        let tracker=delivery::TargetTracker::start();std::thread::sleep(Duration::from_millis(200));let target=tracker.freeze();assert_eq!(delivery::process_id(target),Some(pid));transcription::cancel();let result=delivery::deliver(Some(&tracker),target,"Cancelado",false);transcription::reset_cancel();assert!(!result.sent);assert_eq!(browser.command(json!({"operation":"read"}))["a"]["value"],"");
    }
    std::fs::write(browser.path.join("native-long-results.json"),serde_json::to_vec_pretty(&json!({"extensions":false,"utf16":paragraph.encode_utf16().count(),"long_textarea":true,"long_contenteditable":true,"keyboard":true,"closed":true,"reload":true,"cancelled":true})).unwrap()).unwrap();
}
