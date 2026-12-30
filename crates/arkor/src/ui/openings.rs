//! Replay the desktop opening using the actual grid and its measured cover slots.
//! No tray, automatic downloads, startup updates or gamepad listener.
use super::Library;
use gpui::{
    App, Bounds, Context, Entity, KeyDownEvent, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, size,
};

struct Preview {
    library: Entity<Library>,
}

impl Preview {
    fn play(&mut self, cx: &mut Context<Self>) {
        self.library.update(cx, |lib, cx| {
            lib.begin_intro();
            cx.notify();
        });
    }
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .capture_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                cx.stop_propagation();
                match e.keystroke.key.as_str() {
                    "escape" => cx.quit(),
                    "space" => this.play(cx),
                    _ => {}
                }
            }))
            .child(self.library.clone())
            .child(
                div()
                    .debug_selector(|| "replay".into())
                    .absolute()
                    .inset_0()
                    .occlude()
                    .cursor_pointer()
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.play(cx)),
                    ),
            )
    }
}

pub(crate) fn preview() -> anyhow::Result<()> {
    gpui::application()
        .with_assets(super::icons::ArkorAssets)
        .run(|cx: &mut App| {
            gpui::init(cx);
            super::style::load_fonts(cx);
            let bounds = Bounds::centered(None, size(px(1200.), px(740.)), cx);
            let opened = gpui::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(1000.), px(640.))),
                    ..Default::default()
                },
                cx,
                |window, cx| {
                    window.set_window_title(
                        "Arkor  ·  Boşluk / tıkla — tekrar oynat     Esc — kapat",
                    );
                    let mut library = Library::new();
                    // Asked for on purpose: it plays with "reduce motion" on, too.
                    library.global.appearance.reduce_motion = false;
                    super::sync_kit_theme(&library.global.appearance, cx);
                    let library = cx.new(|_| library);
                    cx.new(|cx| {
                        let mut preview = Preview { library };
                        preview.play(cx);
                        preview
                    })
                },
            );
            if let Err(err) = opened {
                eprintln!("{err:#}");
                cx.quit();
                return;
            }
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            cx.activate(true);
        });
    Ok(())
}

#[cfg(all(test, debug_assertions))]
#[test]
fn a_click_replays_the_opening() {
    let _lock = super::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _home = super::ui_tests::scratch_home();
    let mut app = gpui_test::TestAppContext::single();
    app.update(gpui::init);
    let (preview, cx) = app.add_window_view(|_, cx| Preview {
        library: cx.new(|_| Library::new()),
    });
    cx.run_until_parked();
    let playing = |p: &Preview, cx: &App| p.library.read(cx).intro.is_some();
    assert!(!preview.read_with(cx, playing));
    let pos = cx.debug_bounds("replay").unwrap().center();
    cx.simulate_click(pos, Default::default());
    assert!(preview.read_with(cx, playing));
}
