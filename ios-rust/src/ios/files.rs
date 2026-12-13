//! The document picker imports copies. AVFoundation works on one copy at a
//! time on a worker; no UIKit objects or borrowed URLs cross the thread boundary.
use super::*;
use crate::offline::{fingerprint, imported_track, inspect, Imported, Progress, Staging};
use objc2::rc::autoreleasepool;
use objc2_core_media::CMTime;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{sync_channel, TryRecvError},
    Arc,
};

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {
    static AVAssetExportPresetAppleM4A: *const NSString;
    static AVFileTypeAppleM4A: *const NSString;
    static AVURLAssetReferenceRestrictionsKey: *const NSString;
}
enum Outcome {
    Ready(Box<Imported>),
    Duplicate,
    Failed,
}
struct Scan {
    damaged: Vec<String>,
    sizes: Vec<(String, u64)>,
}
#[derive(Default)]
pub(super) struct Files {
    picker: Option<Owned>,
    support_ticket: Option<String>,
    transfer_picker: bool,
    support_preview: Option<Staging>,
    pending: Option<Receiver<Outcome>>,
    audit: Option<Receiver<Scan>>,
    cancelled: Arc<AtomicBool>,
}
impl Drop for Files {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release)
    }
}
impl App {
    pub(super) unsafe fn pick_transfer_file(&mut self) {
        if self.page!=Page::Transfer||self.db.session.transfer.busy||self.db.session.transfer.commit.is_some(){return;}
        let vc:Obj=msg_send![&*self.window,rootViewController];
        let current:Obj=msg_send![vc,presentedViewController];if !current.is_null(){return;}
        let types:Obj=msg_send![class!(NSArray),arrayWithObject:&*ns("public.data")];
        let raw:Obj=msg_send![class!(UIDocumentPickerViewController),alloc];
        let picker:Option<Owned>=Retained::from_raw(msg_send![raw,initWithDocumentTypes:types,inMode:0usize]);
        let Some(picker)=picker else{return;};
        let _:()=msg_send![&*picker,setAllowsMultipleSelection:false];
        let _:()=msg_send![&*picker,setDelegate:self.delegate];
        let _:()=msg_send![vc,presentViewController:&*picker,animated:true,completion:null_mut::<AnyObject>()];
        self.files.picker=Some(picker);self.files.support_ticket=None;self.files.transfer_picker=true;
    }
    pub(super) unsafe fn pick_support_file(&mut self, id: String) {
        let s = &self.db.session.support;
        if !self.connected || self.page != Page::SupportTicket(id.clone()) || s.writing || s.attachment_busy || s.opening.is_some()
            || !s.details.get(&id).is_some_and(|t| t.status != "closed") { return; }
        let vc: Obj = msg_send![&*self.window, rootViewController];
        let current: Obj = msg_send![vc, presentedViewController];
        if !current.is_null() { return; }
        let types: Obj = msg_send![class!(NSArray),arrayWithObject:&*ns("public.item")];
        let raw: Obj = msg_send![class!(UIDocumentPickerViewController), alloc];
        let picker: Option<Owned> = Retained::from_raw(msg_send![raw,initWithDocumentTypes:types,inMode:0usize]);
        let Some(picker) = picker else { self.notice = "Не удалось открыть файлы".into(); return; };
        let _: () = msg_send![&*picker,setAllowsMultipleSelection:false];
        let _: () = msg_send![&*picker,setDelegate:self.delegate];
        let _: () = msg_send![vc,presentViewController:&*picker,animated:true,completion:null_mut::<AnyObject>()];
        self.files.picker = Some(picker);
        self.files.support_ticket = Some(id);
    }
    pub(super) unsafe fn open_support_file(&mut self, file: Staging) {
        let vc: Obj = msg_send![&*self.window, rootViewController];
        let current: Obj = msg_send![vc, presentedViewController];
        if !current.is_null() { self.notice = "Закрой открытое окно и повтори".into(); return; }
        let url = file_url(&file.0);
        self.files.support_preview = Some(file);
        self.share_item(url);
    }
    unsafe fn upload_support_file(&mut self, id: String, urls: Obj) {
        use std::io::Read;
        let s = &self.db.session.support;
        if !self.connected || self.page != Page::SupportTicket(id.clone()) || s.writing || s.attachment_busy || !s.details.get(&id).is_some_and(|t| t.status != "closed") { return; }
        let count: usize = msg_send![urls, count];
        if count == 0 { return; }
        let url: Obj = msg_send![urls,objectAtIndex:0usize];
        let file: bool = msg_send![url, isFileURL];
        if !file { return; }
        let path = PathBuf::from(string(msg_send![url, path]));
        let name = crate::support::filename(&path.file_name().unwrap_or_default().to_string_lossy());
        let mut bytes = Vec::new();
        if fs::File::open(&path).and_then(|f| f.take(crate::support::MAX_ATTACHMENT as u64 + 1).read_to_end(&mut bytes)).is_err()
            || bytes.is_empty() || bytes.len() > crate::support::MAX_ATTACHMENT {
            self.notice = "Не удалось прочитать файл или он больше 10 МБ".into();
            self.draw();
            return;
        }
        let boundary = format!("Nightwell-{}", uuid());
        if let Some(body) = crate::support::multipart(&boundary, &name, &bytes) {
            self.db.session.support.attachment_busy = true;
            let request = Request::new(Job::SupportUpload(id), Value::Null);
            network::send_payload(self, request, 0, Some((&format!("multipart/form-data; boundary={boundary}"), &body)));
            self.draw();
        }
    }
    pub(super) unsafe fn pick_files(&mut self) {
        if self.account.is_empty() || self.db.session.imports.active() {
            return;
        }
        let vc: Obj = msg_send![&*self.window, rootViewController];
        let current: Obj = msg_send![vc, presentedViewController];
        if !current.is_null() {
            return;
        }
        let types: Obj = msg_send![class!(NSArray),arrayWithObject:&*ns("public.audio")];
        let raw: Obj = msg_send![class!(UIDocumentPickerViewController), alloc];
        // UIDocumentPickerModeImport = 0. The source remains in the user's provider.
        let picker: Option<Owned> =
            Retained::from_raw(msg_send![raw,initWithDocumentTypes:types,inMode:0usize]);
        let Some(picker) = picker else {
            self.notice = "Не удалось открыть «Файлы»".into();
            return;
        };
        let _: () = msg_send![&*picker,setAllowsMultipleSelection:true];
        let _: () = msg_send![&*picker,setDelegate:self.delegate];
        let _: () = msg_send![vc,presentViewController:&*picker,animated:true,completion:null_mut::<AnyObject>()];
        self.files.support_ticket = None;
        self.files.picker = Some(picker)
    }
    pub(super) fn audit_audio(&mut self) {
        let dir = self.dir.clone();
        let todo: Vec<_> = self
            .db
            .downloads
            .iter()
            .map(|id| (id.clone(), self.db.offline_size(id)))
            .collect();
        if todo.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        if std::thread::Builder::new()
            .name("offline-check".into())
            .spawn(move || {
                let mut scan = Scan {
                    damaged: vec![],
                    sizes: vec![],
                };
                for (id, size) in todo {
                    match inspect(&audio(&dir, &id), size) {
                        Ok(len) if size.is_none() => scan.sizes.push((id, len)),
                        Err(_) => scan.damaged.push(id),
                        _ => {}
                    }
                }
                let _ = tx.send(scan);
            })
            .is_ok()
        {
            self.files.audit = Some(rx)
        }
    }
    pub(super) fn poll_files(&mut self) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.files.audit {
            match rx.try_recv() {
                Ok(scan) => {
                    self.files.audit = None;
                    let known: HashSet<_> = self.db.downloads.iter().collect();
                    for (id, len) in scan.sizes {
                        if known.contains(&id) {
                            self.db.file_sizes.entry(id).or_insert(len);
                            changed = true
                        }
                    }
                    for id in scan.damaged {
                        // A repair may have completed while the scan ran.
                        if self.db.downloads.contains(&id)
                            && inspect(&audio(&self.dir, &id), self.db.offline_size(&id)).is_err()
                        {
                            self.db.mark_damaged(&id);
                            changed = true
                        }
                    }
                }
                Err(TryRecvError::Disconnected) => self.files.audit = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        while let Some(rx) = &self.files.pending {
            match rx.try_recv() {
                Ok(item) => {
                    let result = match item {
                        Outcome::Ready(item) => self.db.install_import(&self.dir, *item).ok(),
                        Outcome::Duplicate => Some(false),
                        Outcome::Failed => None,
                    };
                    let p = &mut self.db.session.imports;
                    match result {
                        Some(true) => p.added += 1,
                        Some(false) => p.skipped += 1,
                        None => p.failed += 1,
                    }
                    changed = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.files.pending = None;
                    let p = &mut self.db.session.imports;
                    p.failed += p.total.saturating_sub(p.done());
                    changed = true;
                }
            }
        }
        if changed {
            self.dirty = true;
            if self.page == Page::Search && !self.query.is_empty() {
                self.search(&self.plan.results())
            }
        }
        changed
            && matches!(
                self.page,
                Page::Downloads | Page::Library | Page::Search | Page::Likes | Page::History
            )
    }
}
pub(super) extern "C" fn cancelled(_: &AnyObject, _: Sel, picker: Obj) {
    with_app(|app| {
        if app
            .files
            .picker
            .as_ref()
            .is_some_and(|p| Retained::as_ptr(p) == picker)
        {
            app.files.picker = None;
            app.files.support_ticket = None;
            app.files.transfer_picker = false;
        }
    })
}
pub(super) extern "C" fn picked(_: &AnyObject, _: Sel, picker: Obj, urls: Obj) {
    with_app(|app| unsafe {
        if !app
            .files
            .picker
            .as_ref()
            .is_some_and(|p| Retained::as_ptr(p) == picker)
        {
            return;
        }
        app.files.picker = None;
        if std::mem::take(&mut app.files.transfer_picker){
            let count:usize=msg_send![urls,count];
            if count==0||app.page!=Page::Transfer{return;}
            let url:Obj=msg_send![urls,objectAtIndex:0usize];
            let path=PathBuf::from(string(msg_send![url,path]));
            let extension=path.extension().and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase();
            let input=if matches!(extension.as_str(),"json"|"csv"|"txt") {
                use std::io::Read;
                let mut bytes=Vec::new();
                fs::File::open(&path).and_then(|f|f.take(1024*1024+1).read_to_end(&mut bytes)).ok()
                    .filter(|&n|n>0&&n<=1024*1024)
                    .and_then(|_|String::from_utf8(bytes).ok())
            }else{None};
            if let Some(input)=input{
                let s=&mut app.db.session.transfer;
                if !s.busy&&s.commit.is_none(){
                    s.input=input.trim_start_matches('\u{feff}').to_owned();
                    s.filename=path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    s.results.clear();s.request_id.clear();s.progress=0;s.total=0;s.manual=None;s.options.clear();s.attempted.clear();s.message.clear();
                    app.persist_transfer();
                }
            }else{app.notice="Выбери текстовый JSON, CSV или TXT до 1 МБ".into();}
            app.draw();return;
        }
        if let Some(ticket) = app.files.support_ticket.take() {
            app.upload_support_file(ticket, urls);
            return;
        }
        let count: usize = msg_send![urls, count];
        if count == 0 || app.account.is_empty() {
            return;
        }
        let mut paths = Vec::new();
        for i in 0..count {
            let url: Obj = msg_send![urls,objectAtIndex:i];
            let file: bool = msg_send![url, isFileURL];
            if file {
                paths.push(PathBuf::from(string(msg_send![url, path])))
            }
        }
        app.db.session.imports = Progress {
            total: count,
            failed: count - paths.len(),
            ..Default::default()
        };
        app.offset = 0;
        app.db.session.browse.query = None;
        app.visible = None;
        app.positions.retain(|(p, _), _| *p != Page::Downloads);
        let (tx, rx) = sync_channel(1);
        let dir = app.dir.clone();
        let known: std::collections::HashMap<_, _> = app
            .db
            .downloads
            .iter()
            .filter(|id| crate::offline::local(id))
            .map(|id| (id.clone(), app.db.offline_size(id)))
            .collect();
        let cancelled = app.files.cancelled.clone();
        if std::thread::Builder::new()
            .name("offline-import".into())
            .spawn(move || {
                for path in paths {
                    if cancelled.load(Ordering::Acquire) {
                        return;
                    }
                    let imported = match fingerprint(&path) {
                        Ok(id)
                            if known
                                .get(&id)
                                .is_some_and(|size| inspect(&audio(&dir, &id), *size).is_ok()) =>
                        {
                            Outcome::Duplicate
                        }
                        Ok(id) => autoreleasepool(|_| export(&path, &dir, &cancelled, id))
                            .map(|item| Outcome::Ready(Box::new(item)))
                            .unwrap_or(Outcome::Failed),
                        Err(_) => Outcome::Failed,
                    };
                    if tx.send(imported).is_err() {
                        break;
                    }
                }
            })
            .is_ok()
        {
            app.files.pending = Some(rx)
        } else {
            app.db.session.imports.failed = count
        }
        app.draw()
    })
}
unsafe fn file_url(path: &Path) -> Obj {
    msg_send![class!(NSURL),fileURLWithPath:&*ns(&path.to_string_lossy())]
}
unsafe fn export(input: &Path, dir: &Path, cancelled: &AtomicBool, id: String) -> Option<Imported> {
    let staging = Staging(dir.join(format!(".import-{}.m4a", uuid())));
    let flags: Obj = msg_send![class!(NSNumber),numberWithUnsignedInteger:0xffffusize];
    let options: Obj = msg_send![class!(NSDictionary),dictionaryWithObject:flags,forKey:AVURLAssetReferenceRestrictionsKey];
    let asset: Obj = msg_send![class!(AVURLAsset),URLAssetWithURL:file_url(input),options:options];
    if asset.is_null() {
        return None;
    }
    let exporter: Option<Owned> = msg_send![class!(AVAssetExportSession),exportSessionWithAsset:asset,presetName:AVAssetExportPresetAppleM4A];
    let export = exporter?;
    let _: () = msg_send![&*export,setOutputURL:file_url(&staging.0)];
    let _: () = msg_send![&*export,setOutputFileType:AVFileTypeAppleM4A];
    let (tx, rx) = channel();
    let handler = block2::RcBlock::new(move || {
        let _ = tx.send(());
    });
    let _: () = msg_send![&*export,exportAsynchronouslyWithCompletionHandler:&*handler];
    while rx.recv_timeout(Duration::from_secs(1)).is_err() {
        if cancelled.load(Ordering::Acquire) {
            let _: () = msg_send![&*export, cancelExport];
            return None;
        }
    }
    let status: isize = msg_send![&*export, status];
    if status != 3 || cancelled.load(Ordering::Acquire) {
        return None;
    }
    let duration: CMTime = msg_send![asset, duration];
    let mut title = String::new();
    let mut artist = String::new();
    let mut album = String::new();
    let mut artwork = None;
    let metadata: Obj = msg_send![asset, commonMetadata];
    let count: usize = msg_send![metadata, count];
    for i in 0..count.min(128) {
        let item: Obj = msg_send![metadata,objectAtIndex:i];
        match string(msg_send![item, commonKey]).as_str() {
            "title" => title = string(msg_send![item, stringValue]),
            "artist" => artist = string(msg_send![item, stringValue]),
            "albumName" => album = string(msg_send![item, stringValue]),
            "artwork" if artwork.is_none() => {
                let data: Obj = msg_send![item, dataValue];
                if !data.is_null() {
                    let len: usize = msg_send![data, length];
                    if (1..=8 * 1024 * 1024).contains(&len) {
                        let ptr: *const u8 = msg_send![data, bytes];
                        if !ptr.is_null() {
                            artwork = Some(std::slice::from_raw_parts(ptr, len).to_vec())
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Some(Imported {
        track: imported_track(input, id, duration.seconds(), &title, &artist, &album),
        output: staging,
        artwork,
    })
}
