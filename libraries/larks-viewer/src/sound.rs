//! A way out for sound: ALSA's default, which PipeWire takes. The library is
//! opened when something plays, so the app starts without one.

use std::ffi::{CStr, c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::io;

type Pcm = *mut c_void;

/// How much sound waits to be heard at most, in microseconds.
const LATENCY: c_uint = 100_000;
const PLAYBACK: c_int = 0;
const S16_LE: c_int = 2;
const INTERLEAVED: c_int = 3;

struct Library {
    open: unsafe extern "C" fn(*mut Pcm, *const c_char, c_int, c_int) -> c_int,
    set: unsafe extern "C" fn(Pcm, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int,
    write: unsafe extern "C" fn(Pcm, *const c_void, c_ulong) -> c_long,
    delay: unsafe extern "C" fn(Pcm, *mut c_long) -> c_int,
    recover: unsafe extern "C" fn(Pcm, c_int, c_int) -> c_int,
    start: unsafe extern "C" fn(Pcm) -> c_int,
    close: unsafe extern "C" fn(Pcm) -> c_int,
}

fn library() -> io::Result<&'static Library> {
    static LIBRARY: std::sync::OnceLock<Option<Library>> = std::sync::OnceLock::new();
    LIBRARY
        .get_or_init(|| {
            // SAFETY: ALSA's own library, which stays open; each function is
            // taken as its header declares it.
            unsafe {
                let handle = libc::dlopen(c"libasound.so.2".as_ptr(), libc::RTLD_NOW);
                if handle.is_null() {
                    return None;
                }
                let find = |name: &CStr| {
                    let found = libc::dlsym(handle, name.as_ptr());
                    (!found.is_null()).then_some(found)
                };
                Some(Library {
                    open: std::mem::transmute::<*mut c_void, _>(find(c"snd_pcm_open")?),
                    set: std::mem::transmute::<*mut c_void, _>(find(c"snd_pcm_set_params")?),
                    write: std::mem::transmute::<*mut c_void, _>(find(c"snd_pcm_writei")?),
                    delay: std::mem::transmute::<*mut c_void, _>(find(c"snd_pcm_delay")?),
                    recover: std::mem::transmute::<*mut c_void, _>(find(c"snd_pcm_recover")?),
                    start: std::mem::transmute::<*mut c_void, _>(find(c"snd_pcm_start")?),
                    close: std::mem::transmute::<*mut c_void, _>(find(c"snd_pcm_close")?),
                })
            }
        })
        .as_ref()
        .ok_or_else(|| io::Error::other("ALSA is not installed"))
}

/// Two channels of 16 bits.
pub struct Sound {
    library: &'static Library,
    pcm: Pcm,
    started: bool,
}

fn check(code: c_long) -> io::Result<c_long> {
    if code < 0 { Err(io::Error::from_raw_os_error(-code as i32)) } else { Ok(code) }
}

impl Sound {
    pub fn open(rate: u32) -> io::Result<Self> {
        let library = library()?;
        let mut pcm = std::ptr::null_mut();
        // SAFETY: `pcm` is written on success, and closed by `drop`.
        unsafe {
            check((library.open)(&mut pcm, c"default".as_ptr(), PLAYBACK, 0).into())?;
            let sound = Self { library, pcm, started: false };
            check((library.set)(pcm, S16_LE, INTERLEAVED, 2, rate, 1, LATENCY).into())?;
            Ok(sound)
        }
    }

    /// Hands over whole samples; waits while enough of them wait.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut left = bytes;
        while left.len() >= 4 {
            // SAFETY: an open PCM and as many samples as `left` holds.
            let wrote = unsafe { (self.library.write)(self.pcm, left.as_ptr().cast(), (left.len() / 4) as c_ulong) };
            if wrote < 0 {
                // It ran dry, as after a pause, or the phone slept.
                // SAFETY: an open PCM.
                check(unsafe { (self.library.recover)(self.pcm, wrote as c_int, 1) }.into())?;
                self.started = false;
            } else {
                left = &left[wrote as usize * 4..];
            }
        }
        if !self.started {
            // ALSA waits for a full buffer, which a short sound never makes.
            // SAFETY: an open PCM; one that runs already refuses.
            unsafe { (self.library.start)(self.pcm) };
            self.started = true;
        }
        Ok(())
    }

    /// Samples handed over and not heard yet, on their way to the ears too.
    pub fn waiting(&mut self) -> u64 {
        let mut delay = 0;
        // SAFETY: an open PCM and a place for the answer.
        let code = unsafe { (self.library.delay)(self.pcm, &mut delay) };
        if code < 0 { 0 } else { u64::try_from(delay).unwrap_or(0) }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        // SAFETY: opened by `open` and not used again.
        unsafe { (self.library.close)(self.pcm) };
    }
}
