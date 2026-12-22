//! NativeActivity owns the surface. Keep one real IME target in the activity's
//! view hierarchy and paint its text in the same field as the Rust scene.
use super::*;
use music::ui::Action::*;
pub(super) struct Editor {
    pub(super) view: GlobalRef,
    listener: GlobalRef,
    page: Page,
    pub index: usize,
    changed: Option<Instant>,
    pub cursor: usize,
    pub scroll: f64,
    pub layout: Option<paint::InputLayout>,
    pub has_focus: bool,
    started: Instant,
}

#[no_mangle]
extern "system" fn Java_fun_nightwell_music_Host_00024Editor_onEditorAction(
    mut e: JNIEnv,
    state: JObject,
    _: JObject,
    action: i32,
    _: JObject,
) -> u8 {
    if action == 0 {
        return 0;
    }
    let _ = e.set_field(state, "action", "I", I(action));
    clear(&mut e);
    1
}
impl Native {
    // NativeActivity receives hardware keys before the focused EditText.
    pub(super) unsafe fn edit_key(&self, e: &mut JNIEnv, event: *mut AInputEvent) -> Result<bool> {
        use jni::objects::JValueGen::Long;
        let Some(editor) = &self.edit else {
            return Ok(false);
        };
        let key = e.new_object(
            "android/view/KeyEvent",
            "(JJIIII)V",
            &[
                Long(AKeyEvent_getDownTime(event) / 1_000_000),
                Long(AKeyEvent_getEventTime(event) / 1_000_000),
                I(AKeyEvent_getAction(event)),
                I(AKeyEvent_getKeyCode(event)),
                I(AKeyEvent_getRepeatCount(event)),
                I(AKeyEvent_getMetaState(event)),
            ],
        )?;
        e.call_method(
            &editor.view,
            "dispatchKeyEvent",
            "(Landroid/view/KeyEvent;)Z",
            &[O(&key)],
        )?
        .z()
    }

    pub(super) fn keyboard<'a>(&self, e: &mut JNIEnv<'a>) -> Result<JObject<'a>> {
        let name = e.new_string("input_method")?;
        e.call_method(
            &self.activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[O(&name)],
        )?
        .l()
    }
    pub(super) fn edit(
        &mut self,
        e: &mut JNIEnv,
        n: usize,
        label: &str,
        secret: bool,
        frame: Frame,
    ) -> Result<()> {
        self.close_editor(e, false);
        let input = e.new_object(
            "android/widget/EditText",
            "(Landroid/content/Context;)V",
            &[O(&self.activity)],
        )?;
        let multiline = label == "Сообщение";
        let email = label.contains("почта");
        let kind = if multiline {
            0x20001
        } else if secret {
            129
        } else if email {
            33
        } else {
            1
        };
        let action = if multiline {
            1
        } else if email {
            5
        } else if self.app.page == Page::Search {
            3
        } else {
            6
        };
        e.call_method(&input, "setSingleLine", "(Z)V", &[Z(u8::from(!multiline))])?;
        e.call_method(&input, "setInputType", "(I)V", &[I(kind)])?;
        e.call_method(
            &input,
            "setImeOptions",
            "(I)V",
            &[I(action | 0x10000000 | 0x02000000)],
        )?;
        e.call_method(&input, "setFocusableInTouchMode", "(Z)V", &[Z(1)])?;
        e.call_method(&input, "setBackgroundColor", "(I)V", &[I(0)])?;
        e.call_method(&input, "setPadding", "(IIII)V", &[I(0), I(0), I(0), I(0)])?;
        e.call_method(&input, "setAlpha", "(F)V", &[F(0.)])?;
        e.call_method(
            &input,
            "setTextSize",
            "(IF)V",
            &[I(0), F((16. * self.scale) as f32)],
        )?;
        let initial = self.app.input(n);
        let cursor = initial.encode_utf16().count();
        let value = e.new_string(initial)?;
        e.call_method(
            &input,
            "setText",
            "(Ljava/lang/CharSequence;)V",
            &[O(&value)],
        )?;
        e.call_method(&input, "setSelection", "(I)V", &[I(cursor as i32)])?;
        let loader = e
            .call_method(
                &self.activity,
                "getClassLoader",
                "()Ljava/lang/ClassLoader;",
                &[],
            )?
            .l()?;
        let class = e.new_string("fun.nightwell.music.Host$Editor")?;
        let ty = e
            .call_method(
                loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[O(&class)],
            )?
            .l()?;
        let listener = e.new_object(jni::objects::JClass::from(ty), "()V", &[])?;
        e.call_method(
            &input,
            "setOnEditorActionListener",
            "(Landroid/widget/TextView$OnEditorActionListener;)V",
            &[O(&listener)],
        )?;
        let [x, y, w, h] = frame.map(|p| (p * self.scale).round() as i32);
        let params = e.new_object(
            "android/widget/FrameLayout$LayoutParams",
            "(III)V",
            &[I(w), I(h), I(51)],
        )?;
        e.call_method(&params, "setMargins", "(IIII)V", &[I(x), I(y), I(0), I(0)])?;
        e.call_method(
            &self.activity,
            "addContentView",
            "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
            &[O(&input), O(&params)],
        )?;
        self.edit = Some(Editor {
            view: e.new_global_ref(&input)?,
            listener: e.new_global_ref(&listener)?,
            page: self.app.page.clone(),
            index: n,
            changed: None,
            cursor,
            scroll: 0.,
            layout: None,
            started: Instant::now(),
            has_focus: false,
        });
        e.call_method(&input, "requestFocus", "()Z", &[])?;
        let keyboard = self.keyboard(e)?;
        e.call_method(
            &keyboard,
            "showSoftInput",
            "(Landroid/view/View;I)Z",
            &[O(&input), I(0)],
        )?;
        self.dirty = true;
        Ok(())
    }
    pub(super) fn close_editor(&mut self, e: &mut JNIEnv, hide: bool) {
        let Some(editor) = self.edit.take() else {
            return;
        };
        let view = editor.view;
        if hide {
            let _ = (|| -> Result<()> {
                let token = e
                    .call_method(&view, "getWindowToken", "()Landroid/os/IBinder;", &[])?
                    .l()?;
                let keyboard = self.keyboard(e)?;
                e.call_method(
                    keyboard,
                    "hideSoftInputFromWindow",
                    "(Landroid/os/IBinder;I)Z",
                    &[O(&token), I(0)],
                )?;
                Ok(())
            })();
            clear(e);
        }
        let _ = (|| -> Result<()> {
            let parent = e
                .call_method(&view, "getParent", "()Landroid/view/ViewParent;", &[])?
                .l()?;
            if !parent.is_null() {
                e.call_method(parent, "removeView", "(Landroid/view/View;)V", &[O(&view)])?;
            }
            Ok(())
        })();
        clear(e);
        self.dirty = true;
    }
    pub(super) fn poll_editor(&mut self, e: &mut JNIEnv, finish: bool) -> Result<()> {
        let Some(editor) = self.edit.as_ref() else {
            return Ok(());
        };
        if self.app.page != editor.page || self.app.fields.len() <= editor.index {
            self.close_editor(e, true);
            return Ok(());
        }
        if !editor.has_focus && editor.started.elapsed().as_millis() > 85 {
            let kb = self.keyboard(e)?;
            let ok = e
                .call_method(
                    kb,
                    "showSoftInput",
                    "(Landroid/view/View;I)Z",
                    &[O(&editor.view), I(0)],
                )?
                .z()?;
            if ok || editor.started.elapsed().as_secs() > 1 {
                self.edit.as_mut().unwrap().has_focus = true
            }
        }
        let editor = self.edit.as_mut().unwrap();
        let n = editor.index;
        let action = e.get_field(&editor.listener, "action", "I")?.i()?;
        let input = &editor.view;
        let cursor = e
            .call_method(input, "getSelectionEnd", "()I", &[])?
            .i()?
            .max(0) as usize;
        if cursor != editor.cursor {
            editor.cursor = cursor;
            self.dirty = true
        }
        let editable = e
            .call_method(input, "getText", "()Landroid/text/Editable;", &[])?
            .l()?;
        let raw = e
            .call_method(editable, "toString", "()Ljava/lang/String;", &[])?
            .l()?;
        let value = text(e, raw)?;
        if self.app.fields[n] != value {
            self.app.fields[n] = value.clone();
            let db = &mut self.app.db;
            match &self.app.page {
                Page::Compose if n == 0 => db.session.support.subject = value.clone(),
                Page::Compose => db.session.support.body = value.clone(),
                Page::Ticket(_) => db.session.support.reply = value.clone(),
                Page::TransferList if db.session.services.import.manual.is_none() => {
                    db.transfer.name = value.clone()
                }
                Page::TransferList => db.session.services.import.query = value.clone(),
                Page::Moments(_) => db.session.editor.name = value.clone(),
                Page::Account if !self.app.session.account.is_empty() => {
                    db.session.services.nickname_draft = Some(value.clone())
                }
                _ => (),
            }
            editor.changed = Some(Instant::now());
            self.dirty = true;
        }
        let submit = finish || action != 0;
        if editor
            .changed
            // Global search debounces network calls in Ranking. Update its
            // local results immediately and retire the previous query now.
            .is_some_and(|t| {
                self.app.page == Page::Search
                    || submit
                    || value.is_empty()
                    || t.elapsed().as_millis() >= 250
            })
        {
            editor.changed = None;
            if self.app.page == Page::Search {
                self.app.update_search(value.trim().to_owned());
            } else if self.app.db.session.browse.query.is_some() {
                self.app.db.session.browse.query = Some(value.clone());
            }
            self.dirty = true;
        }
        if submit {
            if self.app.page == Page::Search && !music::search::blank(&value) {
                self.app.db.browse.remember(value.trim());
                self.app.save = true;
            }
            if action == 5 && !finish {
                let next = self
                    .hits
                    .iter()
                    .find(|(_, t)| matches!(t,Target::Edit(i,..) if *i==n+1))
                    .cloned();
                if let Some((frame, Target::Edit(i, name, secret))) = next {
                    return self.edit(e, i, &name, secret, frame);
                }
            }
            self.close_editor(e, true);
            if action != 0
                && !finish
                && self.app.page == Page::Account
                && !self.app.signed()
                && self.app.challenge.is_some()
            {
                self.act(Code(false));
            }
        }
        Ok(())
    }
}
