use super::*;
use music::ui::{Action::*, Page};
impl Native {
    pub(super) fn edit(
        &mut self,
        e: &mut JNIEnv,
        n: usize,
        label: &str,
        secret: bool,
    ) -> Result<()> {
        let context = self.activity.as_obj();
        let input = e.new_object(
            "android/widget/EditText",
            "(Landroid/content/Context;)V",
            &[O(context)],
        )?;
        e.call_method(&input, "setSingleLine", "(Z)V", &[Z(1)])?;
        e.call_method(
            &input,
            "setInputType",
            "(I)V",
            &[I(if secret {
                129
            } else if label.contains("почта") {
                33
            } else {
                1
            })],
        )?;
        let value = e.new_string(self.app.input(n))?;
        e.call_method(
            &input,
            "setText",
            "(Ljava/lang/CharSequence;)V",
            &[O(&value)],
        )?;
        let b = e.new_object(
            "android/app/AlertDialog$Builder",
            "(Landroid/content/Context;)V",
            &[O(context)],
        )?;
        let title = e.new_string(label)?;
        let ok = e.new_string("Готово")?;
        e.call_method(
            &b,
            "setTitle",
            "(Ljava/lang/CharSequence;)Landroid/app/AlertDialog$Builder;",
            &[O(&title)],
        )?;
        e.call_method(
            &b,
            "setView",
            "(Landroid/view/View;)Landroid/app/AlertDialog$Builder;",
            &[O(&input)],
        )?;
        e.call_method(&b,"setPositiveButton","(Ljava/lang/CharSequence;Landroid/content/DialogInterface$OnClickListener;)Landroid/app/AlertDialog$Builder;",&[O(&ok),O(&JObject::null())])?;
        let d = e
            .call_method(&b, "show", "()Landroid/app/AlertDialog;", &[])?
            .l()?;
        let w = e
            .call_method(&d, "getWindow", "()Landroid/view/Window;", &[])?
            .l()?;
        e.call_method(w, "setSoftInputMode", "(I)V", &[I(5)])?;
        e.call_method(&input, "requestFocus", "()Z", &[])?;
        self.edit = Some((e.new_global_ref(d)?, e.new_global_ref(input)?, n));
        Ok(())
    }
    pub(super) fn poll_dialog(&mut self, e: &mut JNIEnv) -> Result<()> {
        let Some((d, input, n)) = &self.edit else {
            return Ok(());
        };
        if e.call_method(d, "isShowing", "()Z", &[])?.z()? {
            return Ok(());
        }
        let editable = e
            .call_method(input, "getText", "()Landroid/text/Editable;", &[])?
            .l()?;
        let value = e
            .call_method(editable, "toString", "()Ljava/lang/String;", &[])?
            .l()?;
        let value = text(e, value)?;
        self.app.fields[*n] = value.clone();
        if self.app.page == Page::Account && self.app.signed() {
            self.app.db.session.services.nickname_draft = Some(value)
        }
        self.edit = None;
        self.dirty = true;
        if self.app.page == Page::Search {
            self.act(Find)
        } else if self.app.db.session.browse.query.is_some() {
            self.act(ApplySearch)
        }
        Ok(())
    }
    pub(super) fn toast(&self, e: &mut JNIEnv, value: &str) -> Result<()> {
        let s = e.new_string(value)?;
        let t = e
            .call_static_method(
                "android/widget/Toast",
                "makeText",
                "(Landroid/content/Context;Ljava/lang/CharSequence;I)Landroid/widget/Toast;",
                &[O(self.activity.as_obj()), O(&s), I(0)],
            )?
            .l()?;
        e.call_method(t, "show", "()V", &[])?;
        Ok(())
    }
    fn share(&self, e: &mut JNIEnv, s: String) -> Result<()> {
        let action = e.new_string("android.intent.action.SEND")?;
        let i = e.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[O(&action)],
        )?;
        let mime = e.new_string("text/plain")?;
        let k = e.new_string("android.intent.extra.TEXT")?;
        let v = e.new_string(s)?;
        e.call_method(
            &i,
            "setType",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[O(&mime)],
        )?;
        e.call_method(
            &i,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[O(&k), O(&v)],
        )?;
        let chooser = e
            .call_static_method(
                "android/content/Intent",
                "createChooser",
                "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                &[O(&i), O(&JObject::null())],
            )?
            .l()?;
        e.call_method(
            &self.activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[O(&chooser)],
        )?;
        Ok(())
    }
    pub(super) fn stop(&mut self, e: &mut JNIEnv) {
        for obj in [self.eq.take(), self.player.take()].into_iter().flatten() {
            let _ = e.call_method(&obj, "release", "()V", &[]);
            clear(e)
        }
    }
    pub(super) fn ready(&mut self, e: &mut JNIEnv) -> Result<()> {
        let Some(p) = &self.player else { return Ok(()) };
        self.app.duration = e.call_method(p, "getDuration", "()I", &[])?.i()?.max(0) as f64 / 1000.;
        let ms = (self.app.db.queue.position * 1000.) as i32;
        if ms > 0 {
            e.call_method(p, "seekTo", "(I)V", &[I(ms)])?;
        }
        e.call_method(p, "start", "()V", &[])?;
        self.app.playing = true;
        self.app.live.play();
        self.session_start = now();
        self.heard = 0.;
        self.app.pending.push(Effect::Sound);
        Ok(())
    }
    fn sound(&mut self, e: &mut JNIEnv) -> Result<()> {
        let Some(p) = &self.player else { return Ok(()) };
        let bands = self.app.db.settings.bands;
        if let Some(id) = self.app.db.queue.current() {
            let s = self
                .app
                .db
                .sound
                .get(id)
                .copied()
                .unwrap_or_default()
                .safe();
            let params = e
                .call_method(
                    p,
                    "getPlaybackParams",
                    "()Landroid/media/PlaybackParams;",
                    &[],
                )?
                .l()?;
            for (name, value) in [
                ("setSpeed", if s.enabled { s.speed } else { 1. }),
                (
                    "setPitch",
                    if s.enabled {
                        2f64.powf(s.pitch / 12.)
                    } else {
                        1.
                    },
                ),
            ] {
                e.call_method(
                    &params,
                    name,
                    "(F)Landroid/media/PlaybackParams;",
                    &[F(value as f32)],
                )?;
            }
            if self.app.playing {
                e.call_method(
                    p,
                    "setPlaybackParams",
                    "(Landroid/media/PlaybackParams;)V",
                    &[O(&params)],
                )?;
            }
        }
        if self.eq.is_none() && bands != [0; 5] {
            let id = e.call_method(p, "getAudioSessionId", "()I", &[])?.i()?;
            let eq = e.new_object("android/media/audiofx/Equalizer", "(II)V", &[I(0), I(id)])?;
            self.eq = Some(e.new_global_ref(eq)?);
        }
        if let Some(eq) = &self.eq {
            use jni::objects::JValueGen::Short;
            let n = e.call_method(eq, "getNumberOfBands", "()S", &[])?.s()?;
            for i in 0..n {
                e.call_method(
                    eq,
                    "setBandLevel",
                    "(SS)V",
                    &[Short(i), Short(bands[(i * 5 / n) as usize] as i16 * 100)],
                )?;
            }
            e.call_method(eq, "setEnabled", "(Z)I", &[Z(1)])?;
        }
        Ok(())
    }
    pub(super) fn effect(&mut self, e: &mut JNIEnv, fx: Effect) -> Result<()> {
        match fx {
            Effect::Http(req) => self.task(Work::Fetch(req)),
            Effect::Play => {
                self.stop(e);
                let db = &self.app.db;
                if let Some(id) = db.queue.current() {
                    let route = music::stream::Route::first(
                        db.tracks.get(id),
                        db.settings.quality,
                        db.session.quality_available,
                    );
                    self.task(Work::Audio(self.app.gen, id.to_owned(), route))
                }
            }
            Effect::Stop => self.stop(e),
            Effect::Pause => {
                if let Some(p) = &self.player {
                    e.call_method(p, "pause", "()V", &[])?;
                }
            }
            Effect::Resume => {
                if let Some(p) = &self.player {
                    e.call_method(p, "start", "()V", &[])?;
                    self.app.playing = true;
                    self.app.live.play()
                } else {
                    self.app.start()
                }
            }
            Effect::Seek(t) => {
                if let Some(p) = &self.player {
                    e.call_method(p, "seekTo", "(I)V", &[I((t * 1000.) as i32)])?;
                }
            }
            Effect::Alert(s) => self.toast(e, &s)?,
            Effect::Share(s) => self.share(e, s)?,
            Effect::Sound => {
                let _ = self.sound(e);
                clear(e)
            }
            Effect::Sort => {
                self.menu = vec![
                    ("Исходный порядок".into(), Sort(browse::Order::Original)),
                    ("По названию".into(), Sort(browse::Order::Title)),
                    ("По исполнителю".into(), Sort(browse::Order::Artist)),
                ]
            }
            Effect::Options => {
                self.menu = if self.app.page == Page::Queue {
                    vec![
                        ("Изменить очередь".into(), EditQueue),
                        ("Очистить".into(), Go(Page::ClearQueue)),
                    ]
                } else if self.app.db.session.browse.actions.selected.is_some() {
                    vec![
                        ("Воспроизвести".into(), PlaySelected(false)),
                        ("Скачать".into(), DownloadSelected),
                        ("Выбрать все".into(), ToggleVisible),
                    ]
                } else {
                    vec![
                        ("Выбрать треки".into(), SelectTracks),
                        ("Скачать всё".into(), DownloadAll),
                        ("Перемешать".into(), ShuffleAll),
                        ("Поделиться".into(), ShareCollection),
                    ]
                }
            }
        }
        Ok(())
    }
    pub(super) fn poll_player(&mut self, e: &mut JNIEnv) -> Result<()> {
        if !self.app.playing {
            return Ok(());
        }
        let Some(p) = &self.player else { return Ok(()) };
        let pos = e.call_method(p, "getCurrentPosition", "()I", &[])?.i()? as f64 / 1000.;
        let db = &mut self.app.db;
        let delta = pos - db.queue.position;
        db.queue.position = pos;
        if (0.0..1.5).contains(&delta) {
            self.heard += delta;
        }
        if self.heard >= 5. {
            if let Some(id) = db.queue.current() {
                db.browse
                    .listen(id, &self.session_start.to_string(), now(), self.heard);
                if let Some(t) = db.tracks.get(id) {
                    db.profile.learn(t, self.heard, false, db.queue.wave, now())
                }
            }
            self.heard = 0.;
            self.app.save = true;
        }
        if !e.call_method(p, "isPlaying", "()Z", &[])?.z()?
            && self.app.duration > 0.
            && pos + 0.6 >= self.app.duration
        {
            self.app.step(true)
        }
        Ok(())
    }
}
