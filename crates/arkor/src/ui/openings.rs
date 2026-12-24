//! Replay the desktop opening using the actual grid and its measured cover slots.
//! No tray, automatic downloads, startup updates or gamepad listener.
use super::{Library, intro::layout::STUDIES};
use gpui::{
    App, Bounds, Context, Entity, KeyDownEvent, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, size,
};
use std::time::Duration;

struct Preview {
    library: Entity<Library>,
    index: usize,
    automatic: bool,
    timer: Option<gpui::Task<()>>,
}

impl Preview {
    fn play(&mut self, index: usize, automatic: bool, cx: &mut Context<Self>) {
        self.index = index % STUDIES.len();
        self.automatic = automatic;
        self.library.update(cx, |lib, cx| {
            lib.begin_intro(STUDIES[self.index].0);
            cx.notify();
        });
        self.timer = automatic.then(|| {
            let executor = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                loop {
                    executor.timer(Duration::from_millis(200)).await;
                    let done = this.update(cx, |this, cx| this.library.read(cx).intro.is_none());
                    match done {
                        Ok(true) => break,
                        Ok(false) => continue,
                        Err(_) => return,
                    }
                }
                executor.timer(Duration::from_millis(650)).await;
                let _ = this.update(cx, |this, cx| this.play(this.index + 1, true, cx));
            })
        });
        cx.notify();
    }
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs = div()
            .absolute()
            .top(px(9.))
            .left_0()
            .right_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .text_size(px(12.))
            .text_color(gpui::white());
        for (index, (_, name)) in STUDIES.iter().enumerate() {
            tabs = tabs.child(
                div()
                    .debug_selector(|| format!("study-{index}"))
                    .px(px(9.))
                    .py(px(6.))
                    .rounded_md()
                    .cursor_pointer()
                    .bg(gpui::rgb(if index == self.index {
                        0x6948c6
                    } else {
                        0x23232f
                    }))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.play(index, false, cx)
                        }),
                    )
                    .child(format!("{}  {name}", index + 1)),
            );
        }
        tabs = tabs.child(
            div()
                .px(px(10.))
                .py(px(6.))
                .rounded_md()
                .cursor_pointer()
                .bg(gpui::rgb(if self.automatic { 0x335765 } else { 0x23232f }))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        if this.automatic {
                            this.automatic = false;
                            this.timer = None;
                            cx.notify();
                        } else {
                            this.play(this.index, true, cx)
                        }
                    }),
                )
                .child(if self.automatic {
                    "Durdur"
                } else {
                    "Sırayla izle"
                }),
        );
        div()
            .relative()
            .size_full()
            .capture_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                cx.stop_propagation();
                match e.keystroke.key.as_str() {
                    "escape" => cx.quit(),
                    "space" => this.play(this.index, false, cx),
                    "right" => this.play(this.index + 1, false, cx),
                    "left" => this.play(this.index + STUDIES.len() - 1, false, cx),
                    key => {
                        if let Ok(n @ 1..=9) = key.parse::<usize>() {
                            this.play(n - 1, false, cx)
                        }
                    }
                }
            }))
            .child(self.library.clone())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .cursor_pointer()
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.play(this.index, false, cx)),
                    ),
            )
            .child(tabs)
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
                    // Only an explicit preview can play motion when disabled. Don't autoplay then.
                    let autoplay = !library.global.appearance.reduce_motion;
                    library.global.appearance.reduce_motion = false;
                    super::sync_kit_theme(&library.global.appearance, cx);

                    let view = cx.new(|_| library);
                    cx.new(|cx| {
                        let mut preview = Preview {
                            library: view,
                            index: 0,
                            automatic: false,
                            timer: None,
                        };
                        preview.play(0, autoplay, cx);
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
fn intro_preview_click_selects_and_arrows_wrap() {
    let _lock = super::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _home = super::ui_tests::scratch_home();
    let mut app = gpui_test::TestAppContext::single();
    app.update(gpui::init);
    let (preview, cx) = app.add_window_view(|_, cx| {
        let view = cx.new(|_| Library::new());
        Preview {
            library: view,
            index: 0,
            automatic: false,
            timer: None,
        }
    });
    cx.run_until_parked();
    let pos = cx.debug_bounds("study-8").unwrap().center();
    cx.simulate_mouse_move(pos, None, Default::default());
    cx.simulate_click(pos, Default::default());
    cx.run_until_parked();
    assert_eq!(preview.read_with(cx, |v, _| v.index), 8);
    cx.simulate_keystrokes("right");
    assert_eq!(preview.read_with(cx, |v, _| v.index), 0);
    cx.simulate_keystrokes("left");
    assert_eq!(preview.read_with(cx, |v, _| v.index), 8);
}
