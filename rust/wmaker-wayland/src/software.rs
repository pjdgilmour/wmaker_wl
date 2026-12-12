//! Shared, CPU-rendered Wayland output for a virtual display and Linux KMS.
use crate::{CalloopData, WindowMaker};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            damage::OutputDamageTracker,
            element::{
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                surface::render_elements_from_surface_tree,
                Kind,
            },
            pixman::PixmanRenderer,
            Bind, Offscreen,
        },
    },
    input::pointer::{CursorImageStatus, CursorImageSurfaceData},
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{
            timer::{TimeoutAction, Timer},
            EventLoop,
        },
        pixman::Image,
        wayland_server::Resource,
    },
    utils::Transform,
    wayland::compositor::with_states,
};
use std::time::Duration;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub type Canvas = Image<'static, 'static>;

pub trait Target {
    fn mode(&self) -> Mode;
    fn name(&self) -> String;
    fn ready(&self) -> bool {
        true
    }
    /// Return false to retain damage and defer callbacks until the next tick.
    fn present(&mut self, image: &Canvas, changed: bool) -> Result<bool>;
}

pub struct OutputTarget {
    target: Box<dyn Target>,
    dirty: bool,
}

pub struct VirtualOutput {
    index: usize,
    mode: Mode,
}

pub fn virtual_outputs(layout: &str) -> Result<Vec<VirtualOutput>> {
    let mut pixels = 0;
    layout
        .split(',')
        .enumerate()
        .map(|(index, size)| {
            let (w, h) = size
                .split_once('x')
                .ok_or("expected WIDTHxHEIGHT for each virtual output")?;
            let (w, h) = (w.parse::<i32>()?, h.parse::<i32>()?);
            if index >= 8 || !(64..=8192).contains(&w) || !(64..=8192).contains(&h) {
                return Err(
                    "expected up to eight virtual outputs with dimensions in 64..8192".into(),
                );
            }
            pixels += w * h;
            if pixels > 32 * 1024 * 1024 {
                return Err("virtual output pixel budget exceeded".into());
            }
            Ok(VirtualOutput {
                index,
                mode: Mode {
                    size: (w, h).into(),
                    refresh: 60000,
                },
            })
        })
        .collect()
}

impl Target for VirtualOutput {
    fn mode(&self) -> Mode {
        self.mode
    }
    fn name(&self) -> String {
        format!("Virtual-{}", self.index + 1)
    }
    fn present(&mut self, _: &Canvas, _: bool) -> Result<bool> {
        Ok(true)
    }
}

fn arrow() -> MemoryRenderBuffer {
    let mut pixels = [0u8; 16 * 22 * 4];
    for (y, row) in [
        "#",
        "##",
        "#.#",
        "#..#",
        "#...#",
        "#....#",
        "#.....#",
        "#......#",
        "#.......#",
        "#........#",
        "#.........#",
        "#..........#",
        "#...........#",
        "#.......######",
        "#....#..#",
        "#...# #..#",
        "#..#  #..#",
        "#.#    #..#",
        "##     #..#",
        "#       ##",
    ]
    .iter()
    .enumerate()
    {
        for (x, b) in row.bytes().enumerate() {
            if b == b' ' {
                continue;
            }
            let i = (y * 16 + x) * 4;
            pixels[i..i + 3].fill(if b == b'#' { 0 } else { 255 });
            pixels[i + 3] = 255;
        }
    }
    MemoryRenderBuffer::from_slice(
        &pixels,
        Fourcc::Argb8888,
        (16, 22),
        1,
        Transform::Normal,
        None,
    )
}

struct Screen {
    renderer: PixmanRenderer,
    canvas: Canvas,
    output: Output,
    damage: OutputDamageTracker,
    arrow: MemoryRenderBuffer,
}

impl Screen {
    fn draw(&mut self, state: &WindowMaker) -> Result<bool> {
        let geo = state.logical_output(&self.output).unwrap();
        let renderer = &mut self.renderer;
        let mut fb = renderer.bind(&mut self.canvas)?;
        let mut scene = Vec::new();
        let scale = state.preferences.scale;
        let pos = state
            .seat
            .get_pointer()
            .unwrap()
            .current_location()
            .to_i32_floor()
            - geo.loc;
        match &state.cursor {
            CursorImageStatus::Hidden => (),
            CursorImageStatus::Surface(s) if s.is_alive() => {
                let hotspot = with_states(s, |states| {
                    states
                        .data_map
                        .get::<CursorImageSurfaceData>()
                        .map(|d| d.lock().unwrap().hotspot)
                        .unwrap_or_default()
                });
                scene = render_elements_from_surface_tree(
                    renderer,
                    s,
                    (pos - hotspot).to_physical_precise_round(scale),
                    scale,
                    1.0,
                    Kind::Cursor,
                );
            }
            _ => scene.push(
                MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    pos.to_f64().to_physical(scale),
                    &self.arrow,
                    None,
                    None,
                    None,
                    Kind::Cursor,
                )?
                .into(),
            ),
        }
        scene.extend(crate::frame::elements(state, renderer, geo)?);
        // Pixman always draws into the same image, even across KMS flips.
        Ok(self
            .damage
            .render_output(renderer, &mut fb, 1, &scene, state.preferences.background)?
            .damage
            .is_some())
    }
}

pub fn init<T: Target + 'static>(
    events: &mut EventLoop<CalloopData>,
    data: &mut CalloopData,
    targets: Vec<T>,
) -> Result<()> {
    let mut x = 0;
    for target in targets {
        let width: i32 = target
            .mode()
            .size
            .to_f64()
            .to_logical(data.state.preferences.scale)
            .to_i32_round()
            .w;
        init_output(events, data, target, x)?;
        x += width;
    }
    Ok(())
}

fn init_output<T: Target + 'static>(
    events: &mut EventLoop<CalloopData>,
    data: &mut CalloopData,
    target: T,
    x: i32,
) -> Result<()> {
    let mode = target.mode();
    let output = Output::new(
        target.name(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "Window Maker".into(),
            model: "Pixman".into(),
        },
    );
    output.create_global::<WindowMaker>(&data.display_handle);
    output.change_current_state(
        Some(mode),
        Some(Transform::Normal),
        Some(smithay::output::Scale::Fractional(
            data.state.preferences.scale,
        )),
        Some((x, 0).into()),
    );
    output.set_preferred(mode);
    data.state.space.map_output(&output, (x, 0));
    let mut renderer = PixmanRenderer::new()?;
    let mut screen = Screen {
        canvas: renderer.create_buffer(Fourcc::Xrgb8888, (mode.size.w, mode.size.h).into())?,
        renderer,
        damage: OutputDamageTracker::from_output(&output),
        output,
        arrow: arrow(),
    };
    let interval = Duration::from_nanos(1_000_000_000_000 / mode.refresh.max(1000) as u64);
    // Drop the display before calloop tears down its libseat notifier.
    let index = data.targets.len();
    data.targets.push(OutputTarget {
        target: Box::new(target),
        dirty: true,
    });
    events
        .handle()
        .insert_source(Timer::immediate(), move |_, _, data| {
            // Each output consumes damage at its own refresh rate, even if
            // another controller still has a page flip outstanding.
            if std::mem::take(&mut data.state.needs_redraw) {
                for output in &mut data.targets {
                    output.dirty = true;
                }
            }
            let OutputTarget { target, dirty } = &mut data.targets[index];
            if *dirty && target.ready() {
                match screen
                    .draw(&data.state)
                    .and_then(|changed| target.present(&screen.canvas, changed))
                {
                    Ok(true) => {
                        *dirty = false;
                        data.state.finish_frame(&screen.output);
                    }
                    Ok(false) => (),
                    Err(e) => {
                        data.failure =
                            Some(format!("rendering {} failed: {e}", screen.output.name()));
                        data.state.loop_signal.stop();
                        return TimeoutAction::Drop;
                    }
                }
            }
            TimeoutAction::ToDuration(interval)
        })?;
    Ok(())
}
