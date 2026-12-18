// Both JNI entry points are called with the current thread's JNIEnv and
// Java int[] references. No references or pinned Java storage survive a call.
use jni_sys::{jclass, jint, jintArray, jlong, JNIEnv};
use std::ptr::null_mut;

unsafe fn map_indices(
    env: *mut JNIEnv,
    input: jintArray,
    f: impl FnOnce(&[i32]) -> Vec<i32>,
) -> jintArray {
    if input.is_null() {
        return null_mut();
    }
    let jni = &**env;
    let len = (jni.GetArrayLength.unwrap())(env, input);
    let mut data = vec![0; len as usize];
    if len > 0 {
        (jni.GetIntArrayRegion.unwrap())(env, input, 0, len, data.as_mut_ptr());
        if (jni.ExceptionCheck.unwrap())(env) != 0 {
            return null_mut();
        }
    }
    let result = f(&data);
    // Both algorithms return at most one index per input element.
    let count = result.len() as jint;
    let out = (jni.NewIntArray.unwrap())(env, count);
    if !out.is_null() && count > 0 {
        (jni.SetIntArrayRegion.unwrap())(env, out, 0, count, result.as_ptr());
    }
    out
}

#[no_mangle]
unsafe extern "system" fn Java_fun_nightwell_music_RustCore_rank(
    env: *mut JNIEnv,
    _: jclass,
    keys: jintArray,
    limit: jint,
) -> jintArray {
    map_indices(env, keys, |data| super::rank(data, limit))
}

#[no_mangle]
unsafe extern "system" fn Java_fun_nightwell_music_RustCore_shuffle(
    env: *mut JNIEnv,
    _: jclass,
    artists: jintArray,
    current: jint,
    seed: jlong,
) -> jintArray {
    map_indices(env, artists, |data| super::shuffle(data, current, seed))
}
