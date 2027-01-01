use super::*;
use music::dsp::{RoomKind, RoomMix};
use music::ui::{Action::*, Page};
impl Native {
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
    pub(super) fn ready(&mut self, e: &mut JNIEnv) -> Result<()> {
        let Some(p) = &self.player else { return Ok(()) };
        self.app.clock = timeline::Clock::start(self.app.db.queue.position, Instant::now());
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
        self.app.pending.push(Effect::Sound);
        Ok(())
    }
    // Android vendors may provide only one of the two auxiliary reverb engines.
    // Configure and attach before retaining the effect, so failed attempts do
    // not leak an audio engine or prevent a second attempt.
    fn attach_reverb(
        e: &mut JNIEnv,
        player: &GlobalRef,
        preset: bool,
        concert: bool,
        short: bool,
    ) -> Result<GlobalRef> {
        use jni::objects::JValueGen::Short;
        let class = if preset {
            "android/media/audiofx/PresetReverb"
        } else {
            "android/media/audiofx/EnvironmentalReverb"
        };
        let fx = e.new_object(class, "(II)V", &[I(0), I(0)])?;
        let result = (|| -> Result<GlobalRef> {
            if preset {
                // Medium hall approximates the shorter decay on devices
                // without independent early reflection controls.
                let hall = if short { 1 } else if concert { 4 } else { 5 };
                e.call_method(&fx, "setPreset", "(S)V", &[Short(hall)])?;
            } else {
                // Millibels and milliseconds per EnvironmentalReverb.
                for (method, level) in [
                    ("setRoomLevel", if short { -110 } else if concert { -100 } else { -400 }),
                    ("setRoomHFLevel", if short { -310 } else if concert { -720 } else { -700 }),
                    ("setReverbLevel", if short { -380 } else if concert { -270 } else { -250 }),
                    ("setDiffusion", if concert { 1000 } else { 900 }),
                    ("setDensity", if concert { 1000 } else { 950 }),
                ] {
                    e.call_method(&fx, method, "(S)V", &[Short(level)])?;
                }
                let decay = if short { 320 } else if concert { 2100 } else { 1700 };
                e.call_method(&fx, "setDecayTime", "(I)V", &[I(decay)])?;
                if concert || short {
                    // Early reflection controls are optional on vendor DSPs.
                    for (method, signature, value) in [
                        ("setReflectionsLevel", "(S)V", Short(-65)),
                        ("setReflectionsDelay", "(I)V", I(8)),
                        ("setReverbDelay", "(I)V", I(if short { 12 } else { 35 })),
                        ("setDecayHFRatio", "(S)V", Short(485)),
                    ] {
                        if e.call_method(&fx, method, signature, &[value]).is_err() {
                            clear(e);
                        }
                    }
                }
            }
            if e.call_method(&fx, "setEnabled", "(Z)I", &[Z(1)])?.i()? != 0 {
                return Err(jni::errors::Error::NullPtr("reverb unavailable"));
            }
            let id = e.call_method(&fx, "getId", "()I", &[])?.i()?;
            let active = e.new_global_ref(&fx)?;
            e.call_method(player, "attachAuxEffect", "(I)V", &[I(id)])?;
            Ok(active)
        })();
        if result.is_err() {
            clear(e);
            let _ = e.call_method(&fx, "release", "()V", &[]);
            clear(e);
        }
        result
    }
    pub(super) fn apply_room(&mut self, e: &mut JNIEnv, room: RoomMix) -> Result<()> {
        let Some(p) = &self.player else { return Ok(()) };
        let target = self.app.track_volume();
        let gain = target * self.mix.gain;
        // Attenuate before raising the effect send, and restore only
        // after detaching it so disabling the room cannot cause a burst.
        let restore = target > self.mix.volume;
        if !restore {
            e.call_method(p, "setVolume", "(FF)V", &[F(gain), F(gain)])?;
        }
        self.mix.volume = target;
        let result = self.update_room(e, room);
        if restore {
            if let Some(p) = &self.player {
                e.call_method(p, "setVolume", "(FF)V", &[F(gain), F(gain)])?;
            }
        }
        result
    }
    fn update_room(&mut self, e: &mut JNIEnv, room: RoomMix) -> Result<()> {
        let previous = std::mem::replace(&mut self.room_mix, room);
        // Preview the stage EQ immediately and restore the saved bands when
        // leaving Concert. An unsupported EQ must not stop reverb attachment.
        if room.kind == RoomKind::Concert || previous.kind == RoomKind::Concert {
            if self.equalize(e, room).is_err() {
                clear(e);
            }
        }
        let stage = self.output_stage();
        let Some(p) = &self.player else { return Ok(()) };
        let short = stage.short(room);
        let changed = self.stage.short(previous) != short;
        self.stage = stage;
        if (room.depth == 0. && !short) || changed || previous.kind != room.kind {
            if let Some(fx) = self.reverb.take() {
                let _ = e.call_method(p, "attachAuxEffect", "(I)V", &[I(0)]);
                clear(e);
                mix::release(e, fx);
            }
        }
        if room.depth == 0. && !short {
            return Ok(());
        }
        if self.reverb.is_none() {
            if !changed && previous.kind == room.kind && previous.depth > 0. {
                return Ok(());
            }
            let concert = !short && room.kind == RoomKind::Concert;
            let preset = !short && !concert;
            self.reverb = Self::attach_reverb(e, p, preset, concert, short)
                .or_else(|_| {
                    clear(e);
                    Self::attach_reverb(e, p, !preset, concert, short)
                })
                .ok();
        }
        let send = stage.send(room);
        if self.reverb.is_none()
            || e.call_method(
                p,
                "setAuxEffectSendLevel",
                "(F)V",
                &[F(send)],
            )
            .is_err()
        {
            clear(e);
            if let Some(fx) = self.reverb.take() {
                mix::release(e, fx);
            }
            if !short || !stage.virtualized {
                self.toast(e, "На устройстве недоступен пространственный звук")?;
            }
        }
        Ok(())
    }
    // A session insert works for both streaming and local MediaPlayer
    // decoders. Let Android choose binaural or transaural rendering.
    fn attach_virtualizer(e: &mut JNIEnv, player: &GlobalRef) -> Result<GlobalRef> {
        use jni::objects::JValueGen::Short;
        let session = e.call_method(player, "getAudioSessionId", "()I", &[])?.i()?;
        if session <= 0 {
            return Err(jni::errors::Error::NullPtr("missing audio session"));
        }
        let fx = e.new_object("android/media/audiofx/Virtualizer", "(II)V", &[I(0), I(session)])?;
        let result = (|| {
            if e.call_method(&fx, "getStrengthSupported", "()Z", &[])?.z()? {
                e.call_method(&fx, "setStrength", "(S)V", &[Short(1000)])?;
            }
            if e.call_method(&fx, "setEnabled", "(Z)I", &[Z(1)])?.i()? != 0
                || e.call_method(&fx, "getVirtualizationMode", "()I", &[])?.i()? == 0
            {
                return Err(jni::errors::Error::NullPtr("inactive virtualizer"));
            }
            e.new_global_ref(&fx)
        })();
        if result.is_err() {
            clear(e);
            let _ = e.call_method(&fx, "release", "()V", &[]);
            clear(e);
        }
        result
    }
    fn output_stage(&self) -> crate::spatial::Stage {
        crate::spatial::Stage {
            enabled: self.app.db.settings.spatial_audio,
            virtualized: self.virtualizer.is_some(),
        }
    }
    fn spatial_audio(&mut self, e: &mut JNIEnv) -> Result<()> {
        let Some(player) = &self.player else { return Ok(()) };
        let enabled = self.app.db.settings.spatial_audio;
        if !enabled {
            if let Some(fx) = self.virtualizer.take() {
                mix::release(e, fx);
            }
        } else if self.virtualizer.is_none() {
            self.virtualizer = Self::attach_virtualizer(e, player).ok();
            clear(e);
        }
        let room = self.app.room_mix();
        if self.stage != self.output_stage() {
            self.apply_room(e, room)?;
        }
        Ok(())
    }
    fn sound(&mut self, e: &mut JNIEnv) -> Result<()> {
        let Some(p) = &self.player else { return Ok(()) };
        self.mix.volume = self.app.track_volume();
        let volume = self.mix.volume * self.mix.gain;
        e.call_method(p, "setVolume", "(FF)V", &[F(volume), F(volume)])?;
        let s = self.app.active_sound().safe();
        // A vendor can reject PlaybackParams but still support the session EQ.
        // setPlaybackParams with a nonzero speed also resumes paused players.
        let rate_failed = self.app.playing && Self::playback_params(e, p, s).is_err();
        if rate_failed {
            clear(e);
        }
        let eq_failed = self.equalize(e, self.app.room_mix()).is_err();
        if eq_failed {
            clear(e);
        }
        if self.app.editing_current_sound() {
            if rate_failed {
                self.toast(e, "Android не применил скорость или тональность")?;
            } else if eq_failed {
                self.toast(e, "Android не применил эквалайзер")?;
            }
        }
        Ok(())
    }
    fn playback_params(e: &mut JNIEnv, p: &GlobalRef, s: music::dsp::SoundProfile) -> Result<()> {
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
        e.call_method(
            p,
            "setPlaybackParams",
            "(Landroid/media/PlaybackParams;)V",
            &[O(&params)],
        )?;
        Ok(())
    }
    fn equalize(&mut self, e: &mut JNIEnv, room: RoomMix) -> Result<()> {
        let Some(p) = &self.player else { return Ok(()) };
        let profile = self.app.active_sound();
        let bands = room.stage_bands(music::preferences::combined(profile, &self.app.db.settings).bands);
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
            if e.call_method(eq, "setEnabled", "(Z)I", &[Z(1)])?.i()? != 0 {
                return Err(jni::errors::Error::NullPtr("equalizer unavailable"));
            }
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
            Effect::Play(g) => self.play_request(e, g)?,
            Effect::Stop => self.stop(e),
            Effect::LampPermission => self.lamp_permission(e)?,
            Effect::Pause => {
                self.lamp.stop();
                self.mix.watch.reset_wait();
                self.interrupt_transition(e);
                if let Some(p) = &self.player {
                    e.call_method(p, "pause", "()V", &[])?;
                }
            }
            Effect::Resume => {
                self.clear_completion(e)?;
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
                self.interrupt_transition(e);
                self.reset_buffer_on_seek(e)?;
                if let Some(p) = &self.player {
                    e.call_method(p, "seekTo", "(I)V", &[I(self.app.clock.seek(t))])?;
                }
            }
            Effect::Alert(s) => self.toast(e, &s)?,
            Effect::Share(s) => self.share(e, s)?,
            Effect::Sound => {
                let _ = self.spatial_audio(e);
                clear(e);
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
        self.refresh_duration(e);
        let Some(p) = &self.player else { return Ok(()) };
        let pos = e
            .call_method(p, "getCurrentPosition", "()I", &[])?
            .i()?
            .max(0) as f64
            / 1000.;
        let pos = self.app.clock.sample(pos, Instant::now());
        if self.app.clip_boundary(pos) {
            return Ok(());
        }
        let db = &mut self.app.db;
        let delta = pos - db.queue.position;
        db.queue.position = pos;
        if self.app.heard(delta) {
            // A position checkpoint is a few bytes. Avoid serializing the
            // entire catalog on the playback thread every five seconds.
            self.profile_dirty = true;
            // The looper coalesces checkpoints and defers writes during gestures.
            self.app.position_dirty = true;
        }
        self.check_successor(e, pos, delta)
    }
}
