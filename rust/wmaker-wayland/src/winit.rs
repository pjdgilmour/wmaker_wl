use std::{cell::RefCell, rc::Rc, time::Duration};

use smithay::{
    backend::{
        renderer::{damage::OutputDamageTracker, gles::GlesRenderer},
        winit::{self, WinitEvent, WinitGraphicsBackend},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::{
        timer::{TimeoutAction, Timer},
        EventLoop,
    },
    utils::Transform,
};

use crate::{CalloopData, WindowMaker};

pub fn init_winit(
    event_loop: &mut EventLoop<CalloopData>,
    data: &mut CalloopData,
) -> Result<(), Box<dyn std::error::Error>> {
    let display_handle = &mut data.display_handle;
    let state = &mut data.state;

    let (backend, winit) = winit::init()?;

    backend.window().set_title("Window Maker — Wayland");
    let mode = Mode {
        size: backend.window_size(),
        refresh: 60_000,
    };

    let output = Output::new(
        "winit".to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "Smithay".into(),
            model: "Winit".into(),
        },
    );
    let _global = output.create_global::<WindowMaker>(display_handle);
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        None,
        Some((0, 0).into()),
    );
    output.set_preferred(mode);

    state.space.map_output(&output, (0, 0));

    let mut damage_tracker = OutputDamageTracker::from_output(&output);

    let backend = Rc::new(RefCell::new(backend));
    let repaint = backend.clone();
    let frame_interval = Duration::from_micros(16_667);
    event_loop
        .handle()
        .insert_source(Timer::immediate(), move |_, _, data| {
            if std::mem::take(&mut data.state.needs_redraw) {
                repaint.borrow().window().request_redraw();
            }
            TimeoutAction::ToDuration(frame_interval)
        })?;

    event_loop
        .handle()
        .insert_source(winit, move |event, _, data| {
            let state = &mut data.state;

            match event {
                WinitEvent::Resized { size, .. } => {
                    output.change_current_state(
                        Some(Mode {
                            size,
                            refresh: 60_000,
                        }),
                        None,
                        None,
                        None,
                    );
                    state.output_resized(size.to_logical(1));
                    state.needs_redraw = true;
                }
                WinitEvent::Input(event) => {
                    state.process_input_event(event);
                    state.needs_redraw = true;
                }
                WinitEvent::Redraw => {
                    if let Err(error) = render_frame(
                        &mut backend.borrow_mut(),
                        state,
                        &output,
                        &mut damage_tracker,
                    ) {
                        eprintln!("Could not render Window Maker output: {error}");
                        state.loop_signal.stop();
                        return;
                    }
                    state.space.elements().for_each(|window| {
                        window.send_frame(
                            &output,
                            state.start_time.elapsed(),
                            Some(Duration::ZERO),
                            |_, _| Some(output.clone()),
                        )
                    });

                    state.space.refresh();
                    for space in &mut state.inactive {
                        space.refresh();
                    }
                    state.popups.cleanup();
                }
                WinitEvent::CloseRequested => {
                    state.loop_signal.stop();
                }
                _ => (),
            };
        })?;

    Ok(())
}

fn render_frame(
    backend: &mut WinitGraphicsBackend<GlesRenderer>,
    state: &WindowMaker,
    output: &Output,
    tracker: &mut OutputDamageTracker,
) -> Result<(), Box<dyn std::error::Error>> {
    let age = backend.buffer_age().unwrap_or(0);
    let damage = {
        let (renderer, mut framebuffer) = backend.bind()?;
        let logical = state
            .space
            .output_geometry(output)
            .expect("mapped backend output");
        let elements = crate::frame::elements(state, renderer, logical)?;
        tracker
            .render_output(
                renderer,
                &mut framebuffer,
                age,
                &elements,
                state.preferences.background,
            )?
            .damage
    };
    if let Some(damage) = damage {
        backend.submit(Some(damage))?;
    }
    Ok(())
}
