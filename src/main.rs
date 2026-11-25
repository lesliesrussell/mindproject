//! mind — a keyboard-driven mind map.
//!
//! Usage: `mind [path/to/map.mind]`

mod app;
mod doc;
mod keys;
mod layout;
mod search;
mod view;

use gpui::{prelude::*, px, size, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions};

fn main() {
    let arg = std::env::args().nth(1);
    if matches!(arg.as_deref(), Some("-h" | "--help")) {
        println!("mind — keyboard-driven mind maps\n\nUsage: mind [FILE.mind]\n\nWith no file, starts an untitled map. Press ? in the app for every key.");
        return;
    }
    Application::new().run(move |cx| {
        view::load_fonts(cx);
        let mut app = app::App::new(app::default_config_dir());
        if let Some(a) = &arg {
            app.open_initial(&app::expand_path(a));
        }
        let (w, h) = std::env::var("MIND_WINDOW")
            .ok()
            .and_then(|s| {
                let (a, b) = s.split_once('x')?;
                Some((a.parse().ok()?, b.parse().ok()?))
            })
            .unwrap_or((1280.0, 800.0));
        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some("mind".into()), ..Default::default() }),
                window_min_size: Some(size(px(640.), px(420.))),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| view::MindView::new(app, window, cx)),
        )
        .expect("open window");
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
