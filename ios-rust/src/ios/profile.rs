use super::*;
#[link(name = "UIKit", kind = "framework")]
extern "C" {
    static UIImagePickerControllerOriginalImage: *const NSString;
    fn UIImageJPEGRepresentation(image: Obj, quality: f64) -> Obj;
}
impl App {
    pub(super) unsafe fn pick_avatar(&self) {
        let vc: Obj = msg_send![&*self.window, rootViewController];
        let current: Obj = msg_send![vc, presentedViewController];
        if !current.is_null() {
            return;
        }
        let picker: Owned = msg_send![class!(UIImagePickerController), new];
        let _: () = msg_send![&*picker,setDelegate:self.delegate];
        let _: () = msg_send![&*picker,setSourceType:0isize];
        let _: () = msg_send![&*picker,setModalPresentationStyle:0isize];
        let _: () = msg_send![vc,presentViewController:&*picker,animated:true,completion:null_mut::<AnyObject>()];
    }
}
pub(super) extern "C" fn cancel(_: &AnyObject, _: Sel, picker: Obj) {
    unsafe {
        let _: () =
            msg_send![picker,dismissViewControllerAnimated:true,completion:null_mut::<AnyObject>()];
    }
}
pub(super) extern "C" fn picked(sender: &AnyObject, selector: Sel, picker: Obj, info: Obj) {
    unsafe {
        let image: Obj = msg_send![info,objectForKey:UIImagePickerControllerOriginalImage];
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
