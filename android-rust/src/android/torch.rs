//! Only the active MediaPlayer session is analyzed. Android gates Visualizer
//! behind RECORD_AUDIO even though this feature never opens an audio input.
use super::*;
use jni::objects::JObjectArray;
use music::beat::{Gate, Mode, Onset};
use std::sync::{
    atomic::{AtomicBool, Ordering::*},
    Mutex,
};
use std::{thread, time::Duration};

const PERMISSION: &str = "android.permission.RECORD_AUDIO";
static GATE: Mutex<Option<Gate>> = Mutex::new(None);

fn granted(e: &mut JNIEnv, activity: &GlobalRef) -> Result<bool> {
    let name = e.new_string(PERMISSION)?;
    Ok(e.call_method(
        activity,
        "checkSelfPermission",
        "(Ljava/lang/String;)I",
        &[O(&name)],
    )?
    .i()?
        == 0)
}
#[derive(Default)]
pub(super) struct Lamp {
    prompt: Option<String>,
    worker: Option<Arc<AtomicBool>>,
    failed: Arc<AtomicBool>,
    active_mode: Arc<AtomicBool>,
    denied: bool,
}
impl Lamp {
    pub fn stop(&mut self) {
        if let Some(stop) = self.worker.take() {
            stop.store(true, Release)
        }
        self.denied = false;
    }
}
impl Drop for Lamp {
    fn drop(&mut self) {
        self.stop()
    }
}
impl Native {
    pub(super) fn lamp_permission(&mut self, e: &mut JNIEnv) -> Result<()> {
        if granted(e, &self.activity)? {
            return Ok(());
        }
        self.app.db.session.editor.profile.beat_flash = false;
        let Page::Sound(id) = &self.app.page else {
            return Ok(());
        };
        let name = e.new_string(PERMISSION)?;
        let list = e.new_object_array(1, "java/lang/String", &name)?;
        e.call_method(
            &self.activity,
            "requestPermissions",
            "([Ljava/lang/String;I)V",
            &[O(&list), I(991)],
        )?;
        self.lamp.prompt = Some(id.clone());
        Ok(())
    }
    pub(super) fn check_lamp_permission(&mut self, e: &mut JNIEnv) -> Result<()> {
        let Some(id) = self.lamp.prompt.take() else {
            return Ok(());
        };
        if self.app.page == Page::Sound(id) {
            let ok = granted(e, &self.activity)?;
            self.app.db.session.editor.profile.beat_flash = ok;
            self.layout = None;
            self.dirty = true;
            if !ok {
                self.toast(
                    e,
                    "Для работы фонарика в такт разреши анализ звука в настройках Android",
                )?
            }
        }
        Ok(())
    }
    pub(super) fn sync_lamp(&mut self, e: &mut JNIEnv) -> Result<()> {
        let mode = self
            .app
            .db
            .queue
            .current()
            .and_then(|id| self.app.db.sound.get(id))
            .filter(|p| p.enabled && p.beat_flash)
            .map(|p| p.flash_mode);
        if !self.active
            || !self.app.playing
            || self.app.loading
            || self.player.is_none()
            || mode.is_none()
        {
            self.lamp.stop();
            return Ok(());
        }
        // A saved mode change must reach the running session without
        // tearing down the Visualizer or losing the cross-track rate limit.
        self.lamp
            .active_mode
            .store(mode == Some(Mode::Active), Relaxed);
        if self.lamp.failed.swap(false, AcqRel) {
            self.toast(e, "Фонарик или анализ звука недоступен на этом устройстве")?;
        }
        if self.lamp.worker.is_some() || self.lamp.denied {
            return Ok(());
        }
        self.lamp.denied = true;
        if !granted(e, &self.activity)? {
            return self.toast(e, "Включи «Фонарик в такт» заново и разреши анализ звука");
        }
        let id = e
            .call_method(
                self.player.as_ref().unwrap(),
                "getAudioSessionId",
                "()I",
                &[],
            )?
            .i()?;
        // Never attach to session 0 (the global output mix).
        if id <= 0 {
            return Ok(());
        }
        let vm = e.get_java_vm()?;
        let activity = self.activity.clone();
        let stop = Arc::new(AtomicBool::new(false));
        self.lamp.worker = Some(stop.clone());
        let failed = self.lamp.failed.clone();
        let active_mode = self.lamp.active_mode.clone();
        let _ = thread::Builder::new()
            .name("Nightwell lamp".into())
            .spawn(move || {
                let result = vm.attach_current_thread().and_then(|mut env| {
                    let r = monitor(&mut env, &activity, id, &stop, &active_mode);
                    clear(&mut env);
                    r
                });
                if result.is_err() && !stop.load(Acquire) {
                    failed.store(true, Release);
                }
            })
            .map_err(|_| self.lamp.failed.store(true, Release));
        Ok(())
    }
}

fn flash_camera<'a>(e: &mut JNIEnv<'a>, manager: &JObject) -> Result<JObject<'a>> {
    let ids = JObjectArray::from(
        e.call_method(manager, "getCameraIdList", "()[Ljava/lang/String;", &[])?
            .l()?,
    );
    let key = e
        .get_static_field(
            "android/hardware/camera2/CameraCharacteristics",
            "FLASH_INFO_AVAILABLE",
            "Landroid/hardware/camera2/CameraCharacteristics$Key;",
        )?
        .l()?;
    for i in 0..e.get_array_length(&ids)? {
        let id = e.get_object_array_element(&ids, i)?;
        let props = e
            .call_method(
                manager,
                "getCameraCharacteristics",
                "(Ljava/lang/String;)Landroid/hardware/camera2/CameraCharacteristics;",
                &[O(&id)],
            )?
            .l()?;
        let has = e
            .call_method(
                &props,
                "get",
                "(Landroid/hardware/camera2/CameraCharacteristics$Key;)Ljava/lang/Object;",
                &[O(&key)],
            )?
            .l()?;
        if !has.is_null() && e.call_method(&has, "booleanValue", "()Z", &[])?.z()? {
            return Ok(id);
        }
    }
    Err(jni::errors::Error::NullPtr("no LED"))
}
fn monitor(
    e: &mut JNIEnv,
    activity: &GlobalRef,
    session: i32,
    stop: &AtomicBool,
    active_mode: &AtomicBool,
) -> Result<()> {
    let service = e.new_string("camera")?;
    let manager = e
        .call_method(
            activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[O(&service)],
        )?
        .l()?;
    let camera = flash_camera(e, &manager)?;
    let vis = e.new_object("android/media/audiofx/Visualizer", "(I)V", &[I(session)])?;
    let result = (|| -> Result<()> {
        for (method, sig, arg) in [
            ("setCaptureSize", "(I)I", I(1024)),
            ("setScalingMode", "(I)I", I(1)), // SCALING_MODE_AS_PLAYED
            ("setEnabled", "(Z)I", Z(1)),
        ] {
            if e.call_method(&vis, method, sig, &[arg])?.i()? != 0 {
                return Err(jni::errors::Error::NullPtr("visualizer setup"));
            }
        }
        let rate = e.call_method(&vis, "getSamplingRate", "()I", &[])?.i()? as f32 / 1000.;
        let bytes = e.new_byte_array(1024)?;
        let mut data = [0i8; 1024];
        let mut detector = Onset::default();
        let mut errors = 0;
        while !stop.load(Acquire) {
            thread::sleep(Duration::from_millis(32));
            if e.call_method(&vis, "getFft", "([B)I", &[O(&bytes)])?.i()? != 0 {
                errors += 1;
                if errors > 12 {
                    return Err(jni::errors::Error::NullPtr("FFT unavailable"));
                }
                continue;
            }
            errors = 0;
            e.get_byte_array_region(&bytes, 0, &mut data)?;
            let mode = if active_mode.load(Relaxed) {
                Mode::Active
            } else {
                Mode::Standard
            };
            if !detector.hit(crate::spatial::beat_power(&data, rate), 0.032, mode) {
                continue;
            }
            // Serialize on/off across quick skips. Only the worker touches the camera.
            let mut gate = GATE.lock().unwrap_or_else(|p| p.into_inner());
            if stop.load(Acquire)
                || !gate
                    .get_or_insert_with(Gate::default)
                    .allow(Instant::now(), mode)
            {
                continue;
            }
            e.call_method(
                &manager,
                "setTorchMode",
                "(Ljava/lang/String;Z)V",
                &[O(&camera), Z(1)],
            )?;
            for _ in 0..6 {
                thread::sleep(Duration::from_millis(mode.pulse_ms() / 6));
                if stop.load(Acquire) {
                    break;
                }
            }
            for attempt in 0..3 {
                if e.call_method(
                    &manager,
                    "setTorchMode",
                    "(Ljava/lang/String;Z)V",
                    &[O(&camera), Z(0)],
                )
                .is_ok()
                {
                    break;
                }
                clear(e);
                if attempt == 2 {
                    return Err(jni::errors::Error::NullPtr("torch unavailable"));
                }
                thread::sleep(Duration::from_millis(20));
            }
        }
        Ok(())
    })();
    clear(e);
    let _ = e.call_method(&vis, "release", "()V", &[]);
    clear(e);
    result
}
