//! Native library of the WindSurf Android app (`libwindsurf_core.so`).
//!
//! JNI entry points for `io.github.lorenzomontorsi.windsurf.NativeBridge`.
//! The logic lives in plain Rust modules so it can be unit-tested on the host.

pub mod extract;
pub mod pad;
pub mod probe;

#[cfg(target_os = "android")]
mod jni_api {
    use std::fs::File;
    use std::io::{Read, Seek, SeekFrom};
    use std::os::fd::FromRawFd;
    use std::path::PathBuf;

    use jni::objects::{JClass, JObject, JString, JValue};
    use jni::sys::{jboolean, jint, jlong, jstring, JNI_FALSE, JNI_TRUE};
    use jni::JNIEnv;
    use pad_proto::PadState;

    use crate::{extract, pad, probe};

    fn jstr(env: &mut JNIEnv, s: &JString) -> Option<String> {
        env.get_string(s).ok().map(|s| s.into())
    }

    /// Takes ownership of `fd` (pass `ParcelFileDescriptor.detachFd()`).
    fn file_window(fd: jint, offset: jlong, length: jlong) -> std::io::Result<Box<dyn Read>> {
        // SAFETY: the caller hands the descriptor over to us.
        let mut f = unsafe { File::from_raw_fd(fd) };
        f.seek(SeekFrom::Start(offset.max(0) as u64))?;
        Ok(if length >= 0 { Box::new(f.take(length as u64)) } else { Box::new(f) })
    }

    /// `String extractRuntime(int fd, long offset, long length, String dest, ProgressListener l)`
    /// Returns null on success, or an error message.
    #[no_mangle]
    pub extern "system" fn Java_io_github_lorenzomontorsi_windsurf_NativeBridge_extractRuntime<'l>(
        mut env: JNIEnv<'l>,
        _class: JClass<'l>,
        fd: jint,
        offset: jlong,
        length: jlong,
        dest: JString<'l>,
        listener: JObject<'l>,
    ) -> jstring {
        let result = (|| -> Result<(), String> {
            let dest = PathBuf::from(jstr(&mut env, &dest).ok_or("bad destination")?);
            let input = std::io::BufReader::with_capacity(1 << 20, file_window(fd, offset, length).map_err(|e| e.to_string())?);
            extract::extract_tar_zst(input, &dest, |done| {
                if !listener.is_null() {
                    let _ = env.call_method(&listener, "onProgress", "(J)V", &[JValue::Long(done as i64)]);
                    let _ = env.exception_clear();
                }
            })
            .map(|_| ())
            .map_err(|e| e.to_string())
        })();
        match result {
            Ok(()) => std::ptr::null_mut(),
            Err(msg) => env.new_string(msg).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut()),
        }
    }

    /// `int probeFile(int fd)`: see `probe::FileKind`. Takes ownership of `fd`.
    #[no_mangle]
    pub extern "system" fn Java_io_github_lorenzomontorsi_windsurf_NativeBridge_probeFile<'l>(
        _env: JNIEnv<'l>,
        _class: JClass<'l>,
        fd: jint,
    ) -> jint {
        // SAFETY: the caller hands the descriptor over to us.
        let f = unsafe { File::from_raw_fd(fd) };
        probe::probe(f).map(|k| k as jint).unwrap_or(0)
    }

    /// `boolean padOpen(String path)`
    #[no_mangle]
    pub extern "system" fn Java_io_github_lorenzomontorsi_windsurf_NativeBridge_padOpen<'l>(
        mut env: JNIEnv<'l>,
        _class: JClass<'l>,
        path: JString<'l>,
    ) -> jboolean {
        let Some(path) = jstr(&mut env, &path) else { return JNI_FALSE };
        match pad::PadWriter::open(std::path::Path::new(&path)) {
            Ok(w) => {
                *pad::PAD.lock().unwrap() = Some(w);
                JNI_TRUE
            }
            Err(_) => JNI_FALSE,
        }
    }

    /// `void padSet(int index, boolean connected, int buttons, int lt, int rt, int lx, int ly, int rx, int ry)`
    #[no_mangle]
    #[allow(clippy::too_many_arguments)]
    pub extern "system" fn Java_io_github_lorenzomontorsi_windsurf_NativeBridge_padSet<'l>(
        _env: JNIEnv<'l>,
        _class: JClass<'l>,
        index: jint,
        connected: jboolean,
        buttons: jint,
        lt: jint,
        rt: jint,
        lx: jint,
        ly: jint,
        rx: jint,
        ry: jint,
    ) {
        let c16 = |v: jint| v.clamp(-32768, 32767) as i16;
        let c8 = |v: jint| v.clamp(0, 255) as u8;
        let state = PadState {
            connected: connected != JNI_FALSE,
            buttons: buttons as u32 & 0xffff,
            left_trigger: c8(lt),
            right_trigger: c8(rt),
            lx: c16(lx),
            ly: c16(ly),
            rx: c16(rx),
            ry: c16(ry),
        };
        if let Some(w) = pad::PAD.lock().unwrap().as_ref() {
            w.set(index.max(0) as usize, &state);
        }
    }

    /// `int padRumble(int index)`: (low << 16) | high, each 0..65535.
    #[no_mangle]
    pub extern "system" fn Java_io_github_lorenzomontorsi_windsurf_NativeBridge_padRumble<'l>(
        _env: JNIEnv<'l>,
        _class: JClass<'l>,
        index: jint,
    ) -> jint {
        match pad::PAD.lock().unwrap().as_ref() {
            Some(w) => {
                let (lo, hi) = w.rumble(index.max(0) as usize);
                ((lo as u32) << 16 | hi as u32) as jint
            }
            None => 0,
        }
    }
}
