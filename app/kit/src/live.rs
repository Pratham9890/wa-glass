//! Pictures that are seen right now: the camera, and H.264 for calls, coded
//! and read picture by picture with what comes with Windows.

use std::mem::ManuallyDrop;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::core::{GUID, Interface, PWSTR, VARIANT};

use crate::film::{Picture, Reader, TICKS, Win, pair, ready};
use crate::sound::{Com, Device};

// ----- the camera -----

fn sources(id: Option<&str>) -> Win<Vec<(IMFActivate, Device)>> {
    ready();
    unsafe {
        let mut a = None;
        MFCreateAttributes(&mut a, 1)?;
        let a = a.expect("attributes");
        a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        let (mut list, mut count) = (std::ptr::null_mut::<Option<IMFActivate>>(), 0);
        MFEnumDeviceSources(&a, &mut list, &mut count)?;
        let mut out = Vec::new();
        for n in 0..count as usize {
            let Some(d) = std::ptr::read(list.add(n)) else { continue };
            let word = |key: &GUID| {
                let (mut p, mut len) = (PWSTR::null(), 0);
                if d.GetAllocatedString(key, &mut p, &mut len).is_err() {
                    return String::new();
                }
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            };
            let device = Device { id: word(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK), name: word(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME) };
            if id.is_none_or(|i| i == device.id) {
                out.push((d, device));
            }
        }
        CoTaskMemFree(Some(list as *const _));
        Ok(out)
    }
}

/// Every camera. Takes a moment, not for `frame`.
pub fn cameras() -> Vec<Device> {
    let _com = Com::new();
    sources(None).unwrap_or_default().into_iter().map(|s| s.1).collect()
}

/// Watches until it is dropped.
pub struct Camera {
    stop: Arc<AtomicBool>,
}

impl Camera {
    /// `id`: one of [`cameras`], empty for the first one. `wide`: about how
    /// wide the pictures should be. `got` hears every picture.
    pub fn start(id: &str, wide: u32, mut got: impl FnMut(Picture) + Send + 'static, failed: impl FnOnce(String) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (over, id) = (stop.clone(), id.to_string());
        let mut run = move || -> Result<(), String> {
            let _com = Com::new();
            let mut all = sources(Some(&id).filter(|i| !i.is_empty()).map(|i| i.as_str())).unwrap_or_default();
            // One that was chosen may have been pulled out since.
            if all.is_empty() && !id.is_empty() {
                all = sources(None).unwrap_or_default();
            }
            let (camera, _) = all.into_iter().next().ok_or("No camera found")?;
            let used = |e: windows::core::Error| match e.code().0 as u32 {
                0x8007_0005 => "Windows is blocking the camera for this app. Allow it in Windows Settings, Privacy & security.".to_string(),
                0xC00D_3704 | 0xC00D_3EA3 => "Another program is using the camera".to_string(),
                _ => "The camera can't be used right now".to_string(),
            };
            let source: IMFMediaSource = unsafe { camera.ActivateObject() }.map_err(used)?;
            let watch = || -> Win<()> {
                let mut r = Reader::source(&source, wide)?;
                while !over.load(SeqCst) {
                    if let Some(p) = r.seen_now()? {
                        got(p);
                    }
                }
                Ok(())
            };
            let mut watch = watch;
            let done = watch();
            unsafe {
                let _ = source.Shutdown();
                let _ = camera.ShutdownObject();
            }
            done.map_err(used)
        };
        let _ = std::thread::Builder::new().name("camera".into()).spawn(move || {
            if let Err(e) = run() {
                failed(e);
            }
        });
        Self { stop }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
    }
}

/// Like [`fit`], and as large as that also if the picture is smaller.
pub fn fill(p: &Picture, wide: u32, high: u32, mirror: bool) -> Picture {
    cut(p, wide, high, mirror, f32::MAX)
}

/// The middle of a picture in another shape, at most `wide` by `high`, both
/// even. With `mirror` left and right are swapped.
pub fn fit(p: &Picture, wide: u32, high: u32, mirror: bool) -> Picture {
    cut(p, wide, high, mirror, 1.0)
}

fn cut(p: &Picture, wide: u32, high: u32, mirror: bool, grow: f32) -> Picture {
    let (w, h) = (p.width.max(1), p.height.max(1));
    let shape = wide as f32 / high as f32;
    let (cw, ch) = if w as f32 / h as f32 > shape { ((h as f32 * shape) as u32, h) } else { (w, (w as f32 / shape) as u32) };
    let (cw, ch) = (cw.clamp(1, w), ch.clamp(1, h));
    let (ox, oy) = ((w - cw) / 2, (h - ch) / 2);
    let scale = (wide as f32 / cw as f32).min(grow);
    let even = |v: u32| (((v as f32 * scale) / 2.0).round() as u32 * 2).max(2);
    let (tw, th) = (even(cw), even(ch));
    let mut rgba = vec![255u8; (tw * th * 4) as usize];
    // The mean of four places is soft enough without ringing.
    let columns: Vec<(usize, usize)> = (0..tw)
        .map(|x| {
            let x = if mirror { tw - 1 - x } else { x };
            let at = |f: f32| ((ox + ((x as f32 + f) * cw as f32 / tw as f32) as u32).min(w - 1) * 4) as usize;
            (at(0.25), at(0.75))
        })
        .collect();
    for y in 0..th {
        let at = |f: f32| ((oy + ((y as f32 + f) * ch as f32 / th as f32) as u32).min(h - 1) * w * 4) as usize;
        let (a, b) = (&p.rgba[at(0.25)..], &p.rgba[at(0.75)..]);
        let line = &mut rgba[(y * tw * 4) as usize..((y + 1) * tw * 4) as usize];
        for (o, (l, r)) in line.chunks_exact_mut(4).zip(&columns) {
            for c in 0..3 {
                o[c] = ((a[l + c] as u32 + a[r + c] as u32 + b[l + c] as u32 + b[r + c] as u32) / 4) as u8;
            }
        }
    }
    Picture { width: tw, height: th, rgba }
}

/// Turned by quarters with the clock.
pub fn turned(p: Picture, quarters: u8) -> Picture {
    let q = quarters % 4;
    if q == 0 {
        return p;
    }
    let (w, h) = (p.width as usize, p.height as usize);
    let (tw, th) = if q == 2 { (w, h) } else { (h, w) };
    let mut rgba = vec![255u8; tw * th * 4];
    for (i, from) in p.rgba.chunks_exact(4).enumerate() {
        let (x, y) = (i % w, i / w);
        let (tx, ty) = match q {
            1 => (h - 1 - y, x),
            2 => (w - 1 - x, h - 1 - y),
            _ => (y, w - 1 - x),
        };
        rgba[(ty * tw + tx) * 4..][..4].copy_from_slice(from);
    }
    Picture { width: tw as u32, height: th as u32, rgba }
}

// ----- colors, as video keeps them -----

/// Light for every pixel, color for every four.
fn to_nv12(p: &Picture) -> Vec<u8> {
    let (w, h) = (p.width as usize, p.height as usize);
    let mut out = vec![0u8; w * h * 3 / 2];
    let (light, color) = out.split_at_mut(w * h);
    for (o, c) in light.iter_mut().zip(p.rgba.chunks_exact(4)) {
        *o = ((66 * c[0] as i32 + 129 * c[1] as i32 + 25 * c[2] as i32 + 128) / 256 + 16) as u8;
    }
    for y in 0..h / 2 {
        let (a, b) = (&p.rgba[y * 2 * w * 4..][..w * 4], &p.rgba[(y * 2 + 1) * w * 4..][..w * 4]);
        for ((o, a), b) in color[y * w..][..w].chunks_exact_mut(2).zip(a.chunks_exact(8)).zip(b.chunks_exact(8)) {
            let s = |c: usize| (a[c] as i32 + a[c + 4] as i32 + b[c] as i32 + b[c + 4] as i32) / 4;
            let (r, g, b) = (s(0), s(1), s(2));
            o[0] = ((-38 * r - 74 * g + 112 * b + 128) / 256 + 128).clamp(0, 255) as u8;
            o[1] = ((112 * r - 94 * g - 18 * b + 128) / 256 + 128).clamp(0, 255) as u8;
        }
    }
    out
}

/// `line` bytes a row, the colors start after `rows` rows. Only the first
/// `w` by `h` are seen.
fn from_nv12(data: &[u8], line: usize, rows: usize, w: usize, h: usize) -> Option<Picture> {
    if line < w || data.len() < line * rows + line * (h / 2) {
        return None;
    }
    let mut rgba = vec![255u8; w * h * 4];
    for (y, out) in rgba.chunks_exact_mut(w * 4).enumerate() {
        let light = &data[y * line..][..w];
        let color = &data[line * rows + (y / 2) * line..][..w];
        for ((o, l), c) in out.chunks_exact_mut(8).zip(light.chunks_exact(2)).zip(color.chunks_exact(2)) {
            let (u, v) = (c[0] as i32 - 128, c[1] as i32 - 128);
            let (r, g, b) = (409 * v + 128, -100 * u - 208 * v + 128, 516 * u + 128);
            for (o, l) in o.chunks_exact_mut(4).zip(l) {
                let l = 298 * (*l as i32 - 16);
                o[0] = ((l + r) >> 8).clamp(0, 255) as u8;
                o[1] = ((l + g) >> 8).clamp(0, 255) as u8;
                o[2] = ((l + b) >> 8).clamp(0, 255) as u8;
            }
        }
    }
    Some(Picture { width: w as u32, height: h as u32, rgba })
}

// ----- H.264 -----

fn sample(data: &[u8], at: f64, long: f64) -> Win<IMFSample> {
    unsafe {
        let b = MFCreateMemoryBuffer(data.len() as u32)?;
        let mut p = std::ptr::null_mut();
        b.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        b.Unlock()?;
        b.SetCurrentLength(data.len() as u32)?;
        let s = MFCreateSample()?;
        s.AddBuffer(&b)?;
        s.SetSampleTime((at * TICKS) as i64)?;
        s.SetSampleDuration((long * TICKS) as i64)?;
        Ok(s)
    }
}

fn bytes(s: &IMFSample) -> Win<Vec<u8>> {
    unsafe {
        let b = s.ConvertToContiguousBuffer()?;
        let (mut p, mut len) = (std::ptr::null_mut(), 0);
        b.Lock(&mut p, None, Some(&mut len))?;
        let out = std::slice::from_raw_parts(p, len as usize).to_vec();
        b.Unlock()?;
        Ok(out)
    }
}

/// What comes out of a coder: a piece, nothing yet, or its form changed.
enum Out {
    Piece(IMFSample),
    Nothing,
    Changed,
}

fn out(t: &IMFTransform) -> Win<Out> {
    unsafe {
        let info = t.GetOutputStreamInfo(0)?;
        let own = info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32 != 0;
        let given = if own {
            None
        } else {
            let s = MFCreateSample()?;
            s.AddBuffer(&MFCreateMemoryBuffer(info.cbSize.max(1 << 16))?)?;
            Some(s)
        };
        let mut b = [MFT_OUTPUT_DATA_BUFFER { dwStreamID: 0, pSample: ManuallyDrop::new(given), dwStatus: 0, pEvents: ManuallyDrop::new(None) }];
        let mut status = 0;
        let done = t.ProcessOutput(0, &mut b, &mut status);
        let [b] = b;
        drop(ManuallyDrop::into_inner(b.pEvents));
        let s = ManuallyDrop::into_inner(b.pSample);
        match done {
            Ok(()) => Ok(s.map_or(Out::Nothing, Out::Piece)),
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(Out::Nothing),
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => Ok(Out::Changed),
            Err(e) => Err(e),
        }
    }
}

/// Makes H.264 out of pictures, one piece for each. Stays on its thread.
pub struct Coder {
    t: IMFTransform,
    api: Option<ICodecAPI>,
    size: (u32, u32),
    /// The names of the picture, repeated in front of every whole one.
    head: Vec<u8>,
    _com: Com,
}

impl Coder {
    /// `bits`: how many a second, `rate`: how many pictures a second.
    pub fn new(width: u32, height: u32, rate: u32, bits: u32) -> Result<Self, String> {
        let com = Com::new();
        ready();
        let make = || -> Win<(IMFTransform, Option<ICodecAPI>)> {
            unsafe {
                let t: IMFTransform = CoCreateInstance(&CLSID_MSH264EncoderMFT, None, CLSCTX_INPROC_SERVER)?;
                let api = t.cast::<ICodecAPI>().ok();
                if let Some(a) = &api {
                    // No picture waits for a later one.
                    let _ = a.SetValue(&CODECAPI_AVLowLatencyMode, &VARIANT::from(true));
                    let _ = a.SetValue(&CODECAPI_AVEncCommonRateControlMode, &VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32));
                    let _ = a.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bits));
                    let _ = a.SetValue(&CODECAPI_AVEncMPVGOPSize, &VARIANT::from(rate * 4));
                    let _ = a.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &VARIANT::from(0u32));
                }
                let kind = |sub: &GUID| -> Win<IMFMediaType> {
                    let t = MFCreateMediaType()?;
                    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                    t.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
                    t.SetUINT64(&MF_MT_FRAME_RATE, pair(rate, 1))?;
                    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                    Ok(t)
                };
                let out = kind(&MFVideoFormat_H264)?;
                out.SetUINT32(&MF_MT_AVG_BITRATE, bits)?;
                out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_ConstrainedBase.0 as u32)?;
                if t.SetOutputType(0, &out, 0).is_err() {
                    out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base.0 as u32)?;
                    t.SetOutputType(0, &out, 0)?;
                }
                t.SetInputType(0, &kind(&MFVideoFormat_NV12)?, 0)?;
                t.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
                t.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
                Ok((t, api))
            }
        };
        let (t, api) = make().map_err(|_| "Windows can't encode this video".to_string())?;
        Ok(Self { t, api, size: (width, height), head: Vec::new(), _com: com })
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The next picture is a whole one that stands for itself.
    pub fn whole(&self) {
        if let Some(a) = &self.api {
            unsafe {
                let _ = a.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32));
            }
        }
    }

    /// So many bits a second from the next picture on. Not every coder can
    /// change that while it runs, then only a new one helps.
    pub fn bits(&self, bits: u32) -> Result<(), String> {
        let no = || "Windows can't change the video quality".to_string();
        let a = self.api.as_ref().ok_or_else(no)?;
        unsafe { a.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bits)) }.map_err(|_| no())
    }

    /// The code of one picture, with start codes. Empty if it was left out.
    pub fn code(&mut self, p: &Picture, at: f64, long: f64) -> Result<Vec<u8>, String> {
        if (p.width, p.height) != self.size {
            return Err("This picture has another size".into());
        }
        let go = || -> Win<Vec<u8>> {
            let mut all = Vec::new();
            unsafe { self.t.ProcessInput(0, &sample(&to_nv12(p), at, long)?, 0)? };
            while let Out::Piece(s) = out(&self.t)? {
                all.extend(bytes(&s)?);
            }
            Ok(all)
        };
        let code = go().map_err(|_| "Windows stopped encoding the video".to_string())?;
        let kinds = parts(&code);
        let names: Vec<u8> = kinds.iter().filter(|k| k.0 == 7 || k.0 == 8).flat_map(|k| code[k.1.clone()].to_vec()).collect();
        if !names.is_empty() {
            self.head = names;
        } else if kinds.iter().any(|k| k.0 == 5) {
            return Ok([&self.head[..], &code[..]].concat());
        }
        Ok(code)
    }
}

/// The parts of a piece of H.264: what each one is, and where it lies with
/// its start code.
pub fn parts(code: &[u8]) -> Vec<(u8, std::ops::Range<usize>)> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 < code.len() {
        if code[i] == 0 && code[i + 1] == 0 && code[i + 2] == 1 {
            // Four bytes, if there is one more zero.
            let from = if i > 0 && code[i - 1] == 0 { i - 1 } else { i };
            starts.push((code[i + 3] & 31, from));
            i += 3;
        } else {
            i += 1;
        }
    }
    let ends: Vec<usize> = starts.iter().skip(1).map(|s| s.1).chain([code.len()]).collect();
    starts.into_iter().zip(ends).map(|((k, a), b)| (k, a..b)).collect()
}

/// Makes pictures out of H.264. Stays on its thread.
pub struct Seer {
    t: IMFTransform,
    /// How they lie in memory: a row, how many rows, and what is seen.
    form: Option<(usize, usize, usize, usize)>,
    _com: Com,
}

impl Seer {
    pub fn new() -> Result<Self, String> {
        let com = Com::new();
        ready();
        let make = || -> Win<IMFTransform> {
            unsafe {
                let t: IMFTransform = CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
                if let Ok(a) = t.GetAttributes() {
                    let _ = a.SetUINT32(&MF_LOW_LATENCY, 1);
                }
                let i = MFCreateMediaType()?;
                i.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                i.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
                i.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_MixedInterlaceOrProgressive.0 as u32)?;
                t.SetInputType(0, &i, 0)?;
                t.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
                Ok(t)
            }
        };
        Ok(Self { t: make().map_err(|_| "Windows can't read this video".to_string())?, form: None, _com: com })
    }

    /// Asks for NV12 and remembers how it will lie in memory.
    fn shape(&mut self) -> Win<()> {
        unsafe {
            for n in 0.. {
                let t = self.t.GetOutputAvailableType(0, n)?;
                if t.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_NV12 {
                    continue;
                }
                self.t.SetOutputType(0, &t, 0)?;
                let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
                let (w, h) = ((size >> 32) as usize, size as u32 as usize);
                let line = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(w, |s| s as i32 as usize).max(w);
                // Heights come in sixteens, what is seen may be less.
                let mut a = MFVideoArea::default();
                let room = std::slice::from_raw_parts_mut(&mut a as *mut _ as *mut u8, size_of::<MFVideoArea>());
                let (sw, sh) = match t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, room, None) {
                    Ok(()) if a.Area.cx > 0 && a.Area.cy > 0 => (a.Area.cx as usize, a.Area.cy as usize),
                    _ => (w, h),
                };
                self.form = Some((line, h, sw.min(w) & !1, sh.min(h) & !1));
                return Ok(());
            }
            Ok(())
        }
    }

    /// The pictures this piece completes, the last one is the newest.
    pub fn see(&mut self, code: &[u8], at: f64) -> Result<Vec<Picture>, String> {
        let mut go = || -> Win<Vec<Picture>> {
            let mut all = Vec::new();
            let s = sample(code, at, 0.0)?;
            unsafe {
                if self.t.ProcessInput(0, &s, 0).is_err() {
                    // It is full: first what is in it.
                    while let Out::Piece(_) = out(&self.t)? {}
                    self.t.ProcessInput(0, &s, 0)?;
                }
            }
            loop {
                if self.form.is_none() {
                    // It may not know the size before the first picture.
                    let _ = self.shape();
                }
                match out(&self.t) {
                    Ok(Out::Piece(s)) => {
                        let Some((line, rows, w, h)) = self.form else { continue };
                        all.extend(from_nv12(&bytes(&s)?, line, rows, w, h));
                    }
                    Ok(Out::Changed) => self.shape()?,
                    Ok(Out::Nothing) => return Ok(all),
                    Err(e) if e.code() == MF_E_TRANSFORM_TYPE_NOT_SET => return Ok(all),
                    Err(e) => return Err(e),
                }
            }
        };
        go().map_err(|_| "This video can't be read".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Red at the left, blue at the right, and a white bar that wanders.
    fn scene(w: u32, h: u32, n: u32) -> Picture {
        let bar = n * 4 % w;
        let rgba = (0..w * h)
            .flat_map(|i| {
                let x = i % w;
                if (bar..bar + 8).contains(&x) { [255, 255, 255, 255] } else if x < w / 2 { [200, 30, 30, 255] } else { [30, 30, 200, 255] }
            })
            .collect();
        Picture { width: w, height: h, rgba }
    }

    #[test]
    fn coded_and_seen_again_at_once() {
        // 180 is not a multiple of 16: the lines below must not be seen.
        let (w, h) = (320, 180);
        let mut c = Coder::new(w, h, 20, 600_000).unwrap();
        let mut s = Seer::new().unwrap();
        let mut seen = 0;
        for n in 0..40 {
            if n == 25 {
                c.whole();
            }
            let code = c.code(&scene(w, h, n), n as f64 / 20.0, 0.05).unwrap();
            let kinds: Vec<u8> = parts(&code).iter().map(|p| p.0).collect();
            assert!(!kinds.is_empty(), "every picture gives a piece at once");
            assert_eq!(kinds.contains(&5), n == 0 || n == 25, "{n}: {kinds:?}");
            if kinds.contains(&5) {
                assert!(kinds.contains(&7) && kinds.contains(&8), "{kinds:?}");
                // Constrained baseline, as WhatsApp wants it.
                let names = parts(&code).into_iter().find(|p| p.0 == 7).unwrap().1;
                let at = names.start + code[names.clone()].iter().position(|b| *b == 1).unwrap() + 2;
                assert_eq!(code[at], 66);
            }
            for p in s.see(&code, n as f64 / 20.0).unwrap() {
                seen += 1;
                assert_eq!((p.width, p.height), (w, h));
                let at = |x: u32, y: u32| &p.rgba[((y * w + x) * 4) as usize..][..3];
                let (l, r) = (at(w / 2 - 10, h - 2), at(w - 4, h - 2));
                if !(130..175).contains(&(n * 4 % w)) {
                    assert!(l[0] > 150 && l[2] < 90, "{l:?}");
                }
                if n * 4 % w < w - 20 {
                    assert!(r[2] > 150 && r[0] < 90, "{r:?}");
                }
            }
        }
        // Nothing waits in the pipe.
        assert!(seen >= 39, "{seen}");
        assert!(c.code(&scene(100, 100, 0), 3.0, 0.05).is_err());
    }

    /// Fewer bits while it runs make smaller pieces, without a new whole picture.
    #[test]
    fn bits_change_while_it_runs() {
        let (w, h) = (320, 180);
        // Noise that never rests, so it takes all it is given.
        let noise = |n: u32| {
            let mut v = n.wrapping_mul(2_654_435_761) | 1;
            let rgba = (0..w * h)
                .flat_map(|_| {
                    v ^= v << 13;
                    v ^= v >> 17;
                    v ^= v << 5;
                    [v as u8, (v >> 8) as u8, (v >> 16) as u8, 255]
                })
                .collect();
            Picture { width: w, height: h, rgba }
        };
        let mut c = Coder::new(w, h, 20, 1_200_000).unwrap();
        let mut sum = [0usize; 2];
        for n in 0..120 {
            if n == 60 {
                c.bits(200_000).unwrap();
            }
            let code = c.code(&noise(n), n as f64 / 20.0, 0.05).unwrap();
            assert!(n != 60 || parts(&code).iter().all(|p| p.0 != 5));
            // The second after each change is not counted.
            if n % 60 >= 25 && n != 80 {
                sum[n as usize / 60] += code.len();
            }
        }
        assert!(sum[1] * 2 < sum[0], "{sum:?}");
    }

    #[test]
    fn a_picture_in_another_shape() {
        let p = scene(400, 200, 50);
        let q = fit(&p, 100, 100, false);
        assert_eq!((q.width, q.height), (100, 100));
        assert_eq!((&q.rgba[..3], &q.rgba[99 * 4..99 * 4 + 3]), (&[200, 30, 30][..], &[30, 30, 200][..]));
        let m = fit(&p, 100, 100, true);
        assert_eq!(&m.rgba[..3], &[30, 30, 200]);
        let t = turned(q.clone(), 1);
        assert_eq!((&t.rgba[..3], &t.rgba[99 * 100 * 4..][..3]), (&[200, 30, 30][..], &[30, 30, 200][..]));
        assert_eq!(turned(t, 3).rgba, q.rgba);
        // Never larger than it is.
        assert_eq!(fit(&p, 1280, 640, false).width, 400);
        let f = fill(&p, 480, 480, false);
        assert_eq!((f.width, f.height), (480, 480));
    }
}
