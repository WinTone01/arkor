//! Cover pictures, with animated ones (WebP, GIF) streamed: the first frame is decoded at
//! once, the following ones a few at a time while the cover is on screen. A long animation
//! therefore costs a handful of frames of memory, not all of them (gpui's own `img` decodes
//! every frame up front and keeps each one in video memory: over a gigabyte for a
//! half-minute cover).

use std::collections::{HashMap, VecDeque};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use gpui::{App, Bounds, Canvas, Pixels, RenderImage, Window, canvas, point, px, size};
use image::codecs::{gif::GifDecoder, webp::WebPDecoder};
use image::{AnimationDecoder, Frame, ImageFormat, RgbaImage};

/// Wider covers are scaled down to this while decoding.
const MAX_WIDTH: u32 = 640;

/// How a picture is decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Size {
    Cover,
    /// Filling the screen.
    Wide,
    /// Only its colours: tiny and blurred, to be stretched over the screen.
    Blur,
}
/// Frames decoded ahead of the one shown.
const AHEAD: usize = 3;
/// A cover that was not drawn for this long stops decoding.
const IDLE: Duration = Duration::from_millis(1200);
/// Covers that may play at the same time; further ones show their first frame.
const MAX_PLAYING: usize = 16;

static PLAYING: AtomicUsize = AtomicUsize::new(0);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
type Pictures = HashMap<(PathBuf, Size), Arc<Art>>;
static ART: LazyLock<Mutex<Pictures>> = LazyLock::new(Default::default);
/// First frames are decoded by a few threads, in the order they are asked for.
/// A first frame to decode, and where it goes.
type Job = (PathBuf, Size, Arc<Art>);
static LOADER: LazyLock<Mutex<Sender<Job>>> = LazyLock::new(|| {
    let (tx, rx) = channel::<Job>();
    let rx = Arc::new(Mutex::new(rx));
    for _ in 0..4 {
        let rx = rx.clone();
        std::thread::spawn(move || {
            loop {
                let job = rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                let Ok((path, size, art)) = job else { return };
                let first = first_frame(&path, size);
                let mut inner = art.lock();
                match first {
                    Some((image, animated)) => {
                        inner.still = Some(image);
                        inner.animated = animated;
                    }
                    None => inner.failed = true,
                }
            }
        });
    }
    Mutex::new(tx)
});

#[derive(Default)]
struct Inner {
    still: Option<Arc<RenderImage>>,
    failed: bool,
    animated: bool,
    /// A thread is decoding frames.
    playing: bool,
    queue: VecDeque<(Arc<RenderImage>, Duration)>,
    current: Option<Arc<RenderImage>>,
    next_at: Option<Instant>,
    /// The frame before `current`; an element drawn earlier may still show it.
    last: Option<Arc<RenderImage>>,
}

#[derive(Default)]
struct Art {
    inner: Mutex<Inner>,
    /// When it was last drawn (milliseconds since `START`).
    drawn: AtomicU64,
}

impl Art {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn idle(&self) -> bool {
        let now = START.elapsed().as_millis() as u64;
        now.saturating_sub(self.drawn.load(Ordering::Relaxed)) > IDLE.as_millis() as u64
    }
}

fn art(path: &Path, size: Size) -> Arc<Art> {
    let mut map = ART.lock().unwrap_or_else(|e| e.into_inner());
    let key = (path.to_path_buf(), size);
    if let Some(a) = map.get(&key) {
        return a.clone();
    }
    let a = Arc::new(Art::default());
    map.insert(key, a.clone());
    let _ = LOADER.lock().unwrap_or_else(|e| e.into_inner()).send((
        path.to_path_buf(),
        size,
        a.clone(),
    ));
    a
}

/// Starts loading `path` and tells whether its picture is there (or will never be).
pub(super) fn ready(path: &Path) -> bool {
    let a = art(path, Size::Cover);
    let inner = a.lock();
    inner.still.is_some() || inner.failed
}

/// The file at `path` was replaced or removed: read it again.
pub(super) fn forget(path: &Path) {
    ART.lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(p, _), _| p != path);
}

/// When more than `keep` pictures of files under `folder` are loaded, drops those that were
/// not drawn for some seconds (a long store list would otherwise keep them all).
pub(super) fn trim(folder: &str, keep: usize, window: &mut Window) {
    let now = START.elapsed().as_millis() as u64;
    let mut map = ART.lock().unwrap_or_else(|e| e.into_inner());
    let mine = |(p, s): &(PathBuf, Size)| *s == Size::Cover && p.to_string_lossy().contains(folder);
    if map.keys().filter(|k| mine(k)).count() <= keep {
        return;
    }
    let mut gone = Vec::new();
    map.retain(|key, art| {
        let old = now.saturating_sub(art.drawn.load(Ordering::Relaxed)) > 4000;
        if !old || !mine(key) {
            return true;
        }
        let inner = art.lock();
        if inner.playing || inner.still.is_none() {
            return true;
        }
        gone.extend(inner.still.clone());
        gone.extend(inner.current.clone());
        gone.extend(inner.last.clone());
        false
    });
    drop(map);
    for image in gone {
        let _ = window.drop_image(image);
    }
}

/// Drops screen-filling pictures that are no longer shown (each takes some megabytes).
pub(super) fn trim_wide(window: &mut Window) {
    let now = START.elapsed().as_millis() as u64;
    let mut gone = Vec::new();
    ART.lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(_, size), art| {
            let old = now.saturating_sub(art.drawn.load(Ordering::Relaxed)) > 8000;
            if *size != Size::Wide || !old {
                return true;
            }
            match &art.lock().still {
                Some(still) => gone.push(still.clone()),
                None => return true,
            }
            false
        });
    for image in gone {
        let _ = window.drop_image(image);
    }
}

/// Whether any cover is moving (the window then needs to redraw).
pub(super) fn any_playing() -> bool {
    PLAYING.load(Ordering::Relaxed) > 0
}

/// Scales down and turns RGBA into the BGRA gpui draws.
fn to_image(mut buf: RgbaImage, size: Size) -> Arc<RenderImage> {
    let max = match size {
        Size::Cover => MAX_WIDTH,
        Size::Wide => 1920,
        Size::Blur => 64,
    };
    if buf.width() > max {
        let h = (u64::from(buf.height()) * u64::from(max) / u64::from(buf.width())) as u32;
        buf = image::imageops::thumbnail(&buf, max, h.max(1));
    }
    if size == Size::Blur {
        buf = image::imageops::blur(&buf, 4.);
    }
    for p in buf.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(buf)]))
}

/// An animation frame made opaque: some animated covers leave parts of their frames see-through,
/// and whatever is behind the cover (a glow, the background) then shows in the picture.
fn opaque(mut buf: RgbaImage) -> RgbaImage {
    for p in buf.as_chunks_mut::<4>().0 {
        let a = u16::from(p[3]);
        if a < 255 {
            for c in &mut p[..3] {
                *c = (u16::from(*c) * a / 255) as u8;
            }
            p[3] = 255;
        }
    }
    buf
}

/// The frames of an animation, decoded as they are asked for; `None` for a still picture.
fn frames<'a>(bytes: &'a [u8], format: ImageFormat) -> Option<image::Frames<'a>> {
    match format {
        ImageFormat::WebP => {
            let d = WebPDecoder::new(Cursor::new(bytes)).ok()?;
            d.has_animation().then(|| d.into_frames())
        }
        ImageFormat::Gif => Some(GifDecoder::new(Cursor::new(bytes)).ok()?.into_frames()),
        _ => None,
    }
}

/// The picture to show first, and whether more frames follow.
fn first_frame(path: &Path, size: Size) -> Option<(Arc<RenderImage>, bool)> {
    let bytes = std::fs::read(path).ok()?;
    let format = image::guess_format(&bytes).ok()?;
    if let Some(mut frames) = frames(&bytes, format) {
        let first = frames.next()?.ok()?;
        return Some((to_image(opaque(first.into_buffer()), size), true));
    }
    let picture = image::load_from_memory_with_format(&bytes, format).ok()?;
    Some((to_image(picture.into_rgba8(), size), false))
}

/// Decodes frames into the queue until the cover is no longer drawn.
fn play(path: PathBuf, art: Arc<Art>) {
    struct Playing(Arc<Art>);
    impl Drop for Playing {
        fn drop(&mut self) {
            let mut inner = self.0.lock();
            inner.playing = false;
            inner.queue.clear();
            inner.next_at = None;
            PLAYING.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let _playing = Playing(art.clone());
    let still = || art.lock().animated = false;
    let Ok(bytes) = std::fs::read(&path) else {
        return still();
    };
    let Ok(format) = image::guess_format(&bytes) else {
        return still();
    };
    loop {
        let Some(frames) = frames(&bytes, format) else {
            return still();
        };
        let mut count = 0;
        for frame in frames {
            // A damaged frame ends this round; the next one starts over.
            let Ok(frame) = frame else { break };
            count += 1;
            let (n, d) = frame.delay().numer_denom_ms();
            let delay = match n / d.max(1) {
                0..=10 => 100,
                ms => ms,
            };
            let image = to_image(opaque(frame.into_buffer()), Size::Cover);
            loop {
                if art.idle() {
                    return;
                }
                let mut inner = art.lock();
                if inner.queue.len() < AHEAD {
                    inner
                        .queue
                        .push_back((image, Duration::from_millis(delay.into())));
                    break;
                }
                drop(inner);
                std::thread::sleep(Duration::from_millis(6));
            }
        }
        if count < 2 {
            return still();
        }
    }
}

impl Inner {
    /// Moves to the frame due at `now`; returns the frames that are done with.
    fn advance(&mut self, now: Instant) -> Vec<Arc<RenderImage>> {
        let mut done = Vec::new();
        while self.next_at.is_none_or(|t| now >= t) {
            let Some((frame, delay)) = self.queue.pop_front() else {
                break;
            };
            // Keep the rhythm of the animation; after a pause start counting afresh.
            let base = self
                .next_at
                .filter(|t| now.saturating_duration_since(*t) < Duration::from_millis(200))
                .unwrap_or(now);
            self.next_at = Some(base + delay);
            let before = self.current.replace(frame);
            done.extend(std::mem::replace(&mut self.last, before));
        }
        done
    }
}

/// Where a picture of `w`×`h` is drawn so that it covers `bounds` (its overflow is cut off).
fn cover_fit(bounds: Bounds<Pixels>, w: f32, h: f32) -> Bounds<Pixels> {
    let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    if w <= 0. || h <= 0. || bw <= 0. || bh <= 0. {
        return bounds;
    }
    let k = (bw / w).max(bh / h);
    let (iw, ih) = (w * k, h * k);
    Bounds::new(
        point(
            bounds.origin.x - px((iw - bw) / 2.),
            bounds.origin.y - px((ih - bh) / 2.),
        ),
        size(px(iw), px(ih)),
    )
}

/// Draws the cover at `path`. `squeeze` draws the whole picture into `bounds` even when that
/// narrows it (a card turned sideways) instead of cutting it to fit.
pub(super) fn paint(
    path: &Path,
    bounds: Bounds<Pixels>,
    radius: f32,
    animate: bool,
    squeeze: bool,
    window: &mut Window,
) {
    if !window.content_mask().bounds.intersects(&bounds) {
        return;
    }
    let art = art(path, Size::Cover);
    art.drawn
        .store(START.elapsed().as_millis() as u64, Ordering::Relaxed);
    let mut inner = art.lock();
    let Some(still) = inner.still.clone() else {
        if !inner.failed {
            window.request_animation_frame();
        }
        return;
    };
    let mut done = Vec::new();
    if inner.animated && animate {
        if !inner.playing && PLAYING.load(Ordering::Relaxed) < MAX_PLAYING {
            inner.playing = true;
            PLAYING.fetch_add(1, Ordering::Relaxed);
            let (path, art) = (path.to_path_buf(), art.clone());
            std::thread::spawn(move || play(path, art));
        }
        done = inner.advance(Instant::now());
    }
    let image = inner.current.clone().unwrap_or(still);
    drop(inner);
    // Frames already shown leave video memory once this frame no longer uses them.
    for old in done {
        window.on_next_frame(move |window, _| {
            let _ = window.drop_image(old);
        });
    }
    let px_size = image.size(0);
    let place = if squeeze {
        bounds
    } else {
        cover_fit(bounds, px_size.width.0 as f32, px_size.height.0 as f32)
    };
    let _ = window.paint_image(bounds, place, px(radius).into(), image, 0, false);
}

/// A picture behind everything: fills its element, still.
pub(super) fn backdrop(path: PathBuf, size: Size, radius: f32) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, _, window: &mut Window, _: &mut App| {
            let art = art(&path, size);
            art.drawn
                .store(START.elapsed().as_millis() as u64, Ordering::Relaxed);
            let inner = art.lock();
            let Some(image) = inner.still.clone() else {
                if !inner.failed {
                    window.request_animation_frame();
                }
                return;
            };
            drop(inner);
            let s = image.size(0);
            let place = cover_fit(bounds, s.width.0 as f32, s.height.0 as f32);
            let _ = window.paint_image(bounds, place, px(radius).into(), image, 0, false);
        },
    )
}

/// A wide picture behind a screen, as wide as it and not cut: a store's hero (about 3:1) is
/// not blown up to the screen's height; its lower edge melts into `room` instead.
pub(super) fn hero(path: PathBuf, room: gpui::Hsla) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, _, window: &mut Window, _: &mut App| {
            let art = art(&path, Size::Wide);
            art.drawn
                .store(START.elapsed().as_millis() as u64, Ordering::Relaxed);
            let inner = art.lock();
            let Some(image) = inner.still.clone() else {
                if !inner.failed {
                    window.request_animation_frame();
                }
                return;
            };
            drop(inner);
            let s = image.size(0);
            let (iw, ih) = (s.width.0 as f32, s.height.0 as f32);
            let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let tall = if iw > 0. { ih * bw / iw } else { bh };
            // As tall as the screen at its full width: it fills it like before.
            if tall >= bh * 0.98 {
                let place = cover_fit(bounds, iw, ih);
                let _ = window.paint_image(bounds, place, px(0.).into(), image, 0, false);
                return;
            }
            let place = Bounds::new(bounds.origin, size(px(bw), px(tall)));
            let _ = window.paint_image(place, place, px(0.).into(), image, 0, false);
            // Its lower part fades into the room, and the room goes on under it.
            let from = tall * 0.55;
            window.paint_quad(gpui::fill(
                Bounds::new(
                    point(bounds.origin.x, bounds.origin.y + px(from)),
                    size(px(bw), px(tall - from + 1.)),
                ),
                gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(room.opacity(0.), 0.),
                    gpui::linear_color_stop(room, 1.),
                ),
            ));
            window.paint_quad(gpui::fill(
                Bounds::new(
                    point(bounds.origin.x, bounds.origin.y + px(tall)),
                    size(px(bw), px(bh - tall)),
                ),
                room,
            ));
        },
    )
}

/// Whether the backdrop `path` is decoded (or never will be); starts loading it.
pub(super) fn backdrop_ready(path: &Path, size: Size) -> bool {
    let a = art(path, size);
    a.drawn
        .store(START.elapsed().as_millis() as u64, Ordering::Relaxed);
    let inner = a.lock();
    inner.still.is_some() || inner.failed
}

/// A cover as an element; give it a size.
pub(super) fn cover(path: PathBuf, radius: f32, animate: bool) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, _, window: &mut Window, _: &mut App| {
            let animate = animate && window.is_window_active();
            paint(&path, bounds, radius, animate, false, window);
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_covers_and_keeps_proportions() {
        let b = Bounds::new(point(px(10.), px(20.)), size(px(100.), px(150.)));
        assert_eq!(cover_fit(b, 480., 720.), b, "2:3 fills exactly");
        let wide = cover_fit(b, 300., 150.);
        assert_eq!(wide.size, size(px(300.), px(150.)));
        assert_eq!(wide.origin.x, px(-90.), "centred");
    }

    #[test]
    fn frames_advance_in_rhythm_and_free_the_old_ones() {
        let frame = || to_image(RgbaImage::new(2, 3), Size::Cover);
        let ms = Duration::from_millis;
        let mut inner = Inner::default();
        for _ in 0..3 {
            inner.queue.push_back((frame(), ms(40)));
        }
        let t = Instant::now();
        assert!(inner.advance(t).is_empty(), "the first frame replaces none");
        assert!(inner.advance(t + ms(20)).is_empty(), "not due yet");
        assert!(
            inner.advance(t + ms(45)).is_empty(),
            "the one before is kept"
        );
        assert_eq!(
            inner.next_at,
            Some(t + ms(80)),
            "a late draw does not drift"
        );
        assert_eq!(inner.advance(t + ms(81)).len(), 1);
        assert!(
            inner.advance(t + ms(500)).is_empty(),
            "an empty queue keeps the frame"
        );
        assert!(inner.current.is_some());
    }

    #[test]
    fn a_still_picture_loads_and_a_missing_one_is_not_waited_for() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cover.png");
        RgbaImage::new(1200, 1800).save(&path).unwrap();
        let (image, animated) = first_frame(&path, Size::Cover).unwrap();
        assert!(!animated);
        assert_eq!(image.size(0).width.0, MAX_WIDTH as i32, "scaled down");
        assert!(first_frame(&tmp.path().join("none.png"), Size::Cover).is_none());
    }
}
