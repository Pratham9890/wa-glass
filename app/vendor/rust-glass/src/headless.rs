//! Runs an app without a window: scripted input, fixed time steps, pixels
//! back. Use it for tests and to render screenshots.

use crate::app::{App, FrameInfo, FrameTimes, Peaks, run_ui};
use crate::context::Context;
use crate::geometry::{Vec2, vec2};
use crate::gpu::{Gpu, Renderer};
use crate::input::Event;

/// An app host without a window, for tests and screenshots.
///
/// It still needs a GPU. Time only moves when you call [`Headless::step`].
pub struct Headless {
    /// The window state, for reading what widgets did.
    pub ctx: Context,
    gpu: Gpu,
    renderer: Renderer,
    target: wgpu::Texture,
    view: wgpu::TextureView,
    size: (u32, u32),
    ppp: f32,
    time: f64,
    /// Timings of the last frame.
    pub info: FrameInfo,
    peaks: Peaks,
    /// With `RUST_GLASS_CHECK=1` every frame is also drawn in full, and has to
    /// look the same. Says how many frames did not, and the first of them.
    pub check: Option<Check>,
}

/// What [`Headless::check`] found.
#[derive(Clone, Debug, Default)]
pub struct Check {
    /// Frames that were drawn in part.
    pub parts: u32,
    /// Those that looked different in full.
    pub wrong: u32,
    /// How much of the window the parts were, from 0 to 1, all together.
    pub drawn: f64,
    /// The time, how many pixels were off, by how much, and where.
    pub worst: Option<(f64, u32, u8, [u32; 4])>,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

fn target(gpu: &Gpu, width: u32, height: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("headless"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

impl Headless {
    /// Creates a host that renders `width` by `height` pixels at
    /// `pixels_per_point`.
    ///
    /// # Errors
    ///
    /// Returns an error when no graphics adapter is available.
    pub fn new(width: u32, height: u32, pixels_per_point: f32) -> Result<Self, String> {
        let ppp = pixels_per_point;
        let gpu = Gpu::new(Gpu::instance(false), None, true)?;
        let format = FORMAT;
        let renderer = Renderer::new(&gpu, format);
        let mut ctx = Context::new();
        ctx.quality = crate::Quality::Full;
        let target = target(&gpu, width, height);
        Ok(Self {
            ctx,
            gpu,
            renderer,
            view: target.create_view(&Default::default()),
            target,
            size: (width, height),
            ppp,
            time: 0.0,
            info: FrameInfo::default(),
            peaks: Peaks::default(),
            check: std::env::var_os("RUST_GLASS_CHECK").is_some_and(|v| v != "0").then(Check::default),
        })
    }

    /// Returns the name and backend of the GPU in use.
    pub fn describe(&self) -> String {
        self.gpu.describe()
    }

    /// Another size, in pixels.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = (width.max(1), height.max(1));
        self.target = target(&self.gpu, self.size.0, self.size.1);
        self.view = self.target.create_view(&Default::default());
    }

    fn size_points(&self) -> Vec2 {
        vec2(self.size.0 as f32, self.size.1 as f32) / self.ppp
    }

    /// Advances time by `dt` seconds, runs one frame of `app` with `events` and
    /// renders it.
    pub fn step(&mut self, app: &mut dyn App, dt: f64, events: &[Event]) {
        self.time += dt;
        let size = self.size_points();
        let t0 = std::time::Instant::now();
        run_ui(&mut self.ctx, app, &self.info, size, self.ppp, self.time, events);
        self.info.ui_ms = t0.elapsed().as_secs_f32() * 1000.0;
        for u in self.ctx.uploads.drain(..) {
            self.renderer.add_image(u.w, u.h, &u.rgba, u.mips, &u.small);
        }
        for p in self.ctx.patches.drain(..) {
            self.renderer.update_image(&p);
        }
        self.renderer.upload_atlas(&mut self.ctx.text);
        for id in self.ctx.removed_images.drain(..) {
            self.renderer.remove_image(id);
        }
        for c in &self.ctx.host_commands.clone() {
            if let crate::context::HostCommand::Side(on) = c {
                self.ctx.window_side = *on;
                self.ctx.request_repaint();
            }
        }
        self.ctx.host_commands.retain(|c| !matches!(c, crate::context::HostCommand::Side(_)));
        let view = &self.view;
        let t1 = std::time::Instant::now();
        let size = [self.size.0 as f32, self.size.1 as f32];
        let desk = self.ctx.window_desk.filter(|_| self.ctx.window_side);
        self.renderer.desk = desk.map(|d| d.0);
        // Cut out as on a real desktop, so pictures show what can be seen.
        let place = desk.map(|(_, at)| crate::gpu::Place {
            window: size,
            at: [0.0; 2],
            size,
            radius: [0.0; 2],
            body: [0.0, 0.0, size[0], size[1]],
            power: 2.0,
            shadow: 0.0,
            soft: 1.0,
            drop: 0.0,
            desk: [at[0], at[1], 1.0, 0.0],
        });
        self.renderer.render(&self.ctx.paint.data, view, self.size.0, self.size.1, place.as_ref());
        self.info.encode_ms = t1.elapsed().as_secs_f32() * 1000.0;
        let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let stats = self.renderer.poll_stats();
        self.ctx.apply_stats(stats);
        self.info.gpu = self.renderer.frame_stats;
        if self.check.is_some() && self.last_frame_partial() {
            self.compare(place.as_ref());
        }
        let last = FrameTimes {
            ui_ms: self.info.ui_ms,
            encode_ms: self.info.encode_ms,
            gpu_ms: self.info.gpu.gpu_ms_last,
            interval_ms: (dt * 1000.0) as f32,
        };
        self.info.last = last;
        self.info.peak = self.peaks.add(self.time, last);
    }

    /// Draws the last frame again in full, and notes what is different.
    fn compare(&mut self, place: Option<&crate::gpu::Place>) {
        let part = self.pixels();
        self.renderer.forget();
        self.renderer.render(&self.ctx.paint.data, &self.view, self.size.0, self.size.1, place);
        let whole = self.pixels();
        let (mut off, mut most, mut at) = (0, 0, [u32::MAX, u32::MAX, 0, 0]);
        for (i, (a, b)) in part.chunks_exact(4).zip(whole.chunks_exact(4)).enumerate() {
            let by = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            // Less than this nobody can see: blur is rounded in other places.
            if by > 3 {
                let (x, y) = (i as u32 % self.size.0, i as u32 / self.size.0);
                (off, most) = (off + 1, by.max(most));
                at = [at[0].min(x), at[1].min(y), at[2].max(x), at[3].max(y)];
            }
        }
        let Some(c) = &mut self.check else { return };
        c.parts += 1;
        c.drawn += self.info.gpu.redrawn_px as f64 / (self.size.0 as f64 * self.size.1 as f64);
        if off > 0 {
            c.wrong += 1;
            if c.worst.is_none_or(|w| off > w.1) {
                c.worst = Some((self.time, off, most, at));
            }
        }
    }

    /// Runs frames of 1/60 second until nothing animates any more, for at most
    /// `max` seconds. Frames asked for later with
    /// [`Context::request_repaint_after`](crate::Context::request_repaint_after)
    /// count too, as long as they fall before the end.
    pub fn settle(&mut self, app: &mut dyn App, max: f64) {
        let end = self.time + max;
        let mut quiet = 0;
        while self.time < end && quiet < 6 {
            self.step(app, 1.0 / 60.0, &[]);
            let waiting = self.ctx.repaint_deadline().is_some_and(|at| at <= end);
            quiet = if self.ctx.wants_repaint() || waiting { 0 } else { quiet + 1 };
        }
    }

    /// Draws every frame in full when `on`, instead of only the part that
    /// changed. Use it to time how long a whole frame takes.
    pub fn set_full_redraw(&mut self, on: bool) {
        self.renderer.set_full_redraw(on);
    }

    /// Draws the inside of large blurred glass at half resolution when `on`,
    /// the default. Turn it off to compare with a frame drawn at full
    /// resolution everywhere.
    pub fn set_half_resolution(&mut self, on: bool) {
        self.renderer.set_half_resolution(on);
    }

    /// Returns `true` if the last frame was drawn only in part, because the
    /// rest did not change.
    pub fn last_frame_partial(&self) -> bool {
        let (w, h) = (self.size.0.next_multiple_of(32) as u64, self.size.1.next_multiple_of(32) as u64);
        self.info.gpu.redrawn_px < w * h
    }

    /// Returns the pixels of the last frame, row by row, in RGBA order with 8
    /// bits per channel.
    pub fn pixels(&self) -> Vec<u8> {
        let (w, h) = self.size;
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buf = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pixels"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.gpu.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        if let Ok(view) = buf.slice(..).get_mapped_range() {
            for y in 0..h {
                let a = (y * row) as usize;
                out.extend_from_slice(&view[a..a + (w * 4) as usize]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    struct Page {
        junk: bool,
    }

    impl App for Page {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            let layer = ctx.layer(Id::new("page"), Order::Content);
            let words = self.junk.then(|| ctx.text.layout(&"█▓@#MW".repeat(30), &TextStyle::new(37.0)));
            let mut p = ctx.painter(layer, Rect::EVERYTHING);
            p.fill(Rect::from_min_size(Vec2::ZERO, vec2(300.0, 200.0)), 0.0, Color::BLACK);
            if let Some(l) = words {
                (0..5).for_each(|n| p.text(vec2(n as f32 * -900.0, n as f32 * 38.0), &l, Color::WHITE));
                return;
            }
            // Sizes that do not fit the pixels are the ones that show it.
            for (n, icon) in [Icon::Close, Icon::Minus, Icon::ChevronLeft, Icon::Aside, Icon::Gear].into_iter().enumerate() {
                for (row, size) in [13.0, 17.0, 18.6, 21.0, 25.0].into_iter().enumerate() {
                    p.icon(vec2(30.3 + 50.0 * n as f32, 20.7 + 36.0 * row as f32), size, icon, Color::WHITE);
                }
            }
        }
    }

    /// Icons look the same after the atlas was full of other things.
    #[test]
    fn nothing_old_is_seen_beside_icons() {
        let Ok(mut fresh) = Headless::new(300, 200, 1.0) else { return };
        fresh.step(&mut Page { junk: false }, 0.1, &[]);
        let Ok(mut used) = Headless::new(300, 200, 1.0) else { return };
        // Another scale starts the atlas over.
        used.ppp = 1.5;
        used.step(&mut Page { junk: true }, 0.1, &[]);
        used.ppp = 1.0;
        used.step(&mut Page { junk: false }, 0.1, &[]);
        let (a, b) = (fresh.pixels(), used.pixels());
        assert!(a.iter().any(|v| *v > 200 && *v < 255) || a.contains(&255));
        assert_eq!(a.iter().zip(&b).filter(|(a, b)| a.abs_diff(**b) > 1).count(), 0);
    }
}
