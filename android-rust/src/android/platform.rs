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
        let multiline = label == "Сообщение";
        e.call_method(&input, "setSingleLine", "(Z)V", &[Z(!multiline as u8)])?;
        e.call_method(
            &input,
            "setInputType",
            "(I)V",
            &[I(if multiline {
                0x20001
            } else if secret {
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
        let Some(field) = self.app.fields.get_mut(*n) else {
            self.edit = None;
            return Ok(());
        };
        *field = value.clone();
        let db = &mut self.app.db;
        match &self.app.page {
            Page::Compose if *n == 0 => db.session.support.subject = value.clone(),
            Page::Compose => db.session.support.body = value.clone(),
            Page::Ticket(_) => db.session.support.reply = value.clone(),
            Page::TransferList if db.session.services.import.manual.is_none() => {
                db.transfer.name = value.clone()
            }
            Page::TransferList => db.session.services.import.query = value.clone(),
            Page::Moments(_) => db.session.editor.name = value.clone(),
            _ => (),
        }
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
        self.room_depth = 0.;
        for obj in [self.reverb.take(), self.eq.take(), self.player.take()]
            .into_iter()
            .flatten()
        {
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
        if !self.app.autoplay {
            self.app.playing = false;
            return Ok(());
        }
        e.call_method(p, "start", "()V", &[])?;
        self.app.playing = true;
        self.app.live.play();
        self.session_start = now();
        self.heard = 0.;
        self.app.pending.push(Effect::Sound);
        Ok(())
    }
    pub(super) fn apply_acoustic(&mut self, e: &mut JNIEnv, amount: f64) -> Result<()> {
        let Some(p) = &self.player else { return Ok(()) };
        self.room_depth = amount;
        let configured = (|| -> Result<()> {
            if amount > 0. && self.reverb.is_none() {
                let fx =
                    e.new_object("android/media/audiofx/PresetReverb", "(II)V", &[I(0), I(0)])?;
                e.call_method(
                    &fx,
                    "setPreset",
                    "(S)V",
                    &[jni::objects::JValueGen::Short(5)],
                )?;
                if e.call_method(&fx, "setEnabled", "(Z)I", &[Z(1)])?.i()? != 0 {
                    return Err(jni::errors::Error::NullPtr("reverb unavailable"));
                }
                let id = e.call_method(&fx, "getId", "()I", &[])?.i()?;
                e.call_method(p, "attachAuxEffect", "(I)V", &[I(id)])?;
                self.reverb = Some(e.new_global_ref(fx)?);
            }
            if self.reverb.is_some() {
                e.call_method(
                    p,
                    "setAuxEffectSendLevel",
                    "(F)V",
                    &[F(amount as f32 / 100.)],
                )?;
            }
            Ok(())
        })();
        if configured.is_err() {
            clear(e);
            self.toast(e, "На устройстве недоступен эффект Acoustic")?;
        }
        Ok(())
    }
    fn sound(&mut self, e: &mut JNIEnv) -> Result<()> {
        let Some(p) = &self.player else { return Ok(()) };
        let profile = self
            .app
            .db
            .queue
            .current()
            .and_then(|id| self.app.db.sound.get(id))
            .copied()
            .unwrap_or_default();
        let sound = music::preferences::combined(profile, &self.app.db.settings);
        let bands = sound.bands;
        e.call_method(
            p,
            "setVolume",
            "(FF)V",
            &[F(sound.volume as f32), F(sound.volume as f32)],
        )?;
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
        if self.eq.is_none() && bands != [0.; 5] {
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
                    &[Short(i), Short((bands[(i * 5 / n) as usize] * 100.) as i16)],
                )?;
            }
            e.call_method(eq, "setEnabled", "(Z)I", &[Z(1)])?;
        }
        Ok(())
    }
    pub(super) fn effect(&mut self, e: &mut JNIEnv, fx: Effect) -> Result<()> {
        match fx {
            Effect::Http(req) => {
                if matches!(&req.job, Job::Support(_, music::support::Task::Upload(_))) {
                    if let Some(upload) = &self.app.db.session.support.upload {
                        let key = format!("Nightwell-{}-{}", now(), crate::random());
                        let data = upload.multipart(&key);
                        self.task(Work::Upload(req, key, data))
                    } else {
                        self.app.receive(req.job, -1, Value::Null)
                    }
                } else {
                    self.task(Work::Fetch(req))
                }
            }
            Effect::Menu(choices) => self.menu = choices,
            Effect::Widget(quick) => {
                if !media::pin(e, &self.activity, quick)? {
                    self.toast(e, "Добавь виджет через меню главного экрана Android")?
                }
            }
            Effect::Pick(kind) => {
                let mime = match kind {
                    Pick::Avatar => "image/*",
                    Pick::Audio => "audio/*",
                    _ => "*/*",
                };
                self.picker(e, files::Operation::Read(kind), "", mime)?
            }
            Effect::Url(url) => {
                let link = e.new_string(url)?;
                let uri = e
                    .call_static_method(
                        "android/net/Uri",
                        "parse",
                        "(Ljava/lang/String;)Landroid/net/Uri;",
                        &[O(&link)],
                    )?
                    .l()?;
                let key = e.new_string("android.intent.action.VIEW")?;
                let i = e.new_object(
                    "android/content/Intent",
                    "(Ljava/lang/String;Landroid/net/Uri;)V",
                    &[O(&key), O(&uri)],
                )?;
                e.call_method(
                    &self.activity,
                    "startActivity",
                    "(Landroid/content/Intent;)V",
                    &[O(&i)],
                )?;
            }
            Effect::Export(cards) => {
                let data = paint::cards(e, &self.activity, cards)?;
                self.picker(
                    e,
                    files::Operation::Write(data),
                    "Nightwell Music.png",
                    "image/png",
                )?
            }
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
                    self.app.live.play();
                    self.app.pending.push(Effect::Sound)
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
                self.menu = if let Some(id) = self.app.list_target.take() {
                    use music::browse::ListTask;
                    vec![
                        ("Открыть".into(), Go(Page::List(id.clone()))),
                        (
                            "Переименовать".into(),
                            Go(Page::Editor(Some(id.clone()), false)),
                        ),
                        ("Создать копию".into(), Duplicate(id.clone())),
                        ("Твой ритм".into(), ListAction(id.clone(), ListTask::Rhythm)),
                        ("Скачать".into(), ListAction(id.clone(), ListTask::Download)),
                        ("Поделиться ссылкой".into(), ShareHosted(Some(id.clone()))),
                        (
                            "Список треков".into(),
                            ListAction(id.clone(), ListTask::Share),
                        ),
                        ("Удалить плейлист".into(), Go(Page::Editor(Some(id), true))),
                    ]
                } else if self.app.page == Page::Queue {
                    vec![
                        ("Изменить очередь".into(), EditQueue),
                        ("Сохранить в плейлист".into(), Go(Page::SaveQueue)),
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
                };
                if self.app.db.session.browse.actions.selected.is_some()
                    && self.app.page.collection()
                {
                    self.menu.extend(self.app.db.lists.iter().map(|p| {
                        (
                            format!("Добавить в «{}»", p.name),
                            AddSelected(p.id.clone()),
                        )
                    }));
                    self.menu.push(("Завершить выбор".into(), SelectTracks));
                } else if self.app.page == Page::Likes {
                    self.menu
                        .push(("Поделиться ссылкой".into(), ShareHosted(None)))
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
        if self.app.clip_boundary(pos) {
            return Ok(());
        }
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
