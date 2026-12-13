use super::*;
#[link(name = "UIKit", kind = "framework")]
extern "C" {
    static UIImagePickerControllerOriginalImage: *const NSString;
    fn UIImageJPEGRepresentation(image: Obj, quality: f64) -> Obj;
}
impl App {
    pub(super) unsafe fn pick_avatar(&mut self) {
        let vc: Obj = msg_send![&*self.window, rootViewController];
        let current: Obj = msg_send![vc, presentedViewController];
        if !current.is_null() {
            return;
        }
        let picker: Owned = msg_send![class!(UIImagePickerController), new];
        let ticket = match &self.page {
            Page::Ticket(id) => Some(id.clone()),
            Page::Account => None,
            _ => return,
        };
        self.photo_picker = Some((picker.clone(), ticket));
        let _: () = msg_send![&*picker,setDelegate:self.delegate];
        let _: () = msg_send![&*picker,setSourceType:0isize];
        let _: () = msg_send![&*picker,setModalPresentationStyle:0isize];
        let _: () = msg_send![vc,presentViewController:&*picker,animated:true,completion:null_mut::<AnyObject>()];
    }
}
pub(super) extern "C" fn cancel(_: &AnyObject, _: Sel, picker: Obj) {
    with_app(|a| {
        if a.photo_picker
            .as_ref()
            .is_some_and(|(p, _)| Retained::as_ptr(p) == picker)
        {
            a.photo_picker = None;
        }
    });
    unsafe {
        let _: () =
            msg_send![picker,dismissViewControllerAnimated:true,completion:null_mut::<AnyObject>()];
    }
}
pub(super) extern "C" fn picked(sender: &AnyObject, selector: Sel, picker: Obj, info: Obj) {
    unsafe {
        let image: Obj = msg_send![info,objectForKey:UIImagePickerControllerOriginalImage];
        let mut avatar = false;
        with_app(|a| {
            if !a
                .photo_picker
                .as_ref()
                .is_some_and(|(p, _)| Retained::as_ptr(p) == picker)
            {
                return;
            }
            let Some((_, Some(id))) = a.photo_picker.take() else {
                avatar = true;
                return;
            };
            let upload = (|| {
                if image.is_null() {
                    return None;
                }
                let data = UIImageJPEGRepresentation(image, 0.85);
                if data.is_null() {
                    return None;
                }
                let len: usize = msg_send![data, length];
                if !(1..=crate::support::LIMIT).contains(&len) {
                    return None;
                }
                let bytes: *const u8 = msg_send![data, bytes];
                if bytes.is_null() {
                    return None;
                }
                crate::support::Upload::new(
                    "Фото.jpg",
                    std::slice::from_raw_parts(bytes, len).to_vec(),
                )
            })();
            a.stage_support(&id, upload);
        });
        if !avatar {
            cancel(sender, selector, picker);
            return;
        }
        let thumb: Option<Owned> = if image.is_null() {
            None
        } else {
            msg_send![image,imageByPreparingThumbnailOfSize:NSSize::new(512.,512.)]
        };
        cancel(sender, selector, picker);
        with_app(|a| {
            if !a.connected || a.page != Page::Account {
                return;
            }
            if let Some(img) = thumb {
                let data = UIImageJPEGRepresentation(Retained::as_ptr(&img) as Obj, 0.82);
                if !data.is_null() {
                    let len: usize = msg_send![data, length];
                    if (1..=768 * 1024).contains(&len) {
                        let value = string(msg_send![data,base64EncodedStringWithOptions:0usize]);
                        a.send(
                            Job::UploadAvatar,
                            json!({"mime":"image/jpeg","avatar_base64":value}),
                        );
                        return;
                    }
                }
            }
            a.notice = "Не удалось подготовить фотографию".into();
            a.draw()
        })
    }
}
