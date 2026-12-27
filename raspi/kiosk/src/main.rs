//! The dashboard on a screen plugged into the Pi, drawn by the processor straight to the screen:
//! no browser, no desktop. It talks to aeri-headless on the same machine as the web page does
//! (raspi/web), whose look it follows. Signing in to accounts stays on the web page.
//!
//! It needs no password: the player lets it in by a key in its own data folder, which only the
//! player's user can read. `AERI_PORT` and `YTM_DATA_DIR` as the player's.

mod api;
mod app;
mod covers;
mod icons;
mod lists;
mod pages;
mod screen;
mod settings;
mod walk;

use slint::platform::WindowEvent;
use slint::{ComponentHandle as _, SharedString, Timer};

use app::with;

slint::include_modules!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    screen::wait();
    let ui = Kiosk::new()?;
    let g = ui.global::<G>();
    g.set_gpu(cfg!(feature = "gpu") && !std::env::var("SLINT_BACKEND").is_ok_and(|b| b.ends_with("software")));
    g.on_tap(|list, row, cell| with(|a| a.tap(list as usize, row as usize, cell as usize)));
    g.on_pressed(|| with(app::App::by_hand));
    g.on_whole(|| with(app::App::whole));
    g.on_play(|list, row, cell| with(|a| a.play_card(list as usize, row as usize, cell as usize)));
    g.on_more(|list, row, cell, x, y| with(|a| a.more(list as usize, row as usize, cell as usize, x, y)));
    g.on_rate(|list, row, cell, rating| with(|a| a.rate_cell(list as usize, row as usize, cell as usize, &rating)));
    g.on_here(|layer, list, value, x, y, w, h| with(|a| a.here(walk::Spot { layer, list, value, x, y, w, h })));
    g.on_arrow(|row, way| with(|a| a.arrow(row as usize, way)));
    g.on_scrolled(|list, y, h| {
        // Also told while a list is being made, which is no time to change its rows.
        Timer::single_shot(Default::default(), move || with(|a| a.scrolled(list as usize, y, h)));
    });
    g.on_set(|row, cell, x, y| with(|a| a.set(row as usize, cell as usize, x, y)));
    g.on_slide(|row, cell, at, done| with(|a| a.slide(row as usize, cell as usize, at, done)));
    g.on_key({
        let ui = ui.as_weak();
        // As if typed, so that the caret and a selection work as with a real keyboard.
        move |text: SharedString| {
            if let Some(ui) = ui.upgrade().filter(|_| !text.is_empty()) {
                ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                ui.window().dispatch_event(WindowEvent::KeyReleased { text });
            }
        }
    });
    g.on_drag(|list, row, y, how, x| with(|a| a.drag(list as usize, row as usize, y, how, x)));
    g.on_frame(|y, h| with(|a| a.frame(y, h)));
    g.on_found(|| with(app::App::found));
    g.on_find_here(|| with(app::App::keyboard));
    g.on_unqueue(|row| with(|a| a.unqueue(row as usize)));
    g.on_done(|| with(app::App::find_done));
    ui.on_lyric(|what| with(|a| a.lyric(&what)));
    ui.on_wake(|| with(app::App::saver_off));
    ui.on_pick(|what| with(|a| a.pick(&what)));
    ui.on_let_go(|| {
        let mut done = false;
        with(|a| done = a.let_go());
        done
    });
    ui.on_mixes(|x, y| with(|a| a.mixes(x, y)));
    ui.on_queue_select(|| with(app::App::queue_select));
    ui.on_queue_save(|| with(app::App::queue_save));
    ui.on_new_playlist(|| with(|a| a.new_playlist(Vec::new())));
    ui.on_go(|tab| with(|a| a.go(&tab)));
    ui.on_go_category(|name| with(|a| a.category(&name)));
    ui.on_back(|| with(app::App::back));
    ui.on_forward(|| with(app::App::forward));
    ui.on_reload(|| with(app::App::refresh));
    ui.on_walk(|way| with(|a| a.walk(&way)));
    ui.on_toggle(|| with(app::App::toggle));
    ui.on_send(|path| with(|a| a.transport(&path)));
    ui.on_rate(|rating| with(|a| a.rate_current(&rating)));
    ui.on_seek(|to| with(|a| a.seek(f64::from(to))));
    ui.on_sing_from(|line| with(|a| a.sing_from(line)));
    ui.on_set_volume(|to| with(|a| a.volume(to)));
    ui.on_mute(|| with(app::App::mute));
    ui.on_song_menu(|x, y| with(|a| a.current_menu(x, y)));
    ui.on_pane_closed(|| with(app::App::pane_closed));
    ui.on_song_page(|kind| with(|a| a.song_page(&kind)));
    ui.on_outputs(|x, y| with(|a| a.outputs(x, y)));
    ui.on_versions(|x, y| with(|a| a.versions(x, y)));
    ui.on_clear_queue(|| with(app::App::clear_queue));
    ui.on_toggle_autoplay(|| with(app::App::autoplay));
    ui.on_choose(|i| with(|a| a.choose(i as usize)));
    ui.on_typed(|| with(app::App::typed));
    ui.on_submit(|| with(app::App::submit));
    ui.on_type_here(|| with(|a| a.keyboard()));
    ui.on_resized(|| with(app::App::resized));
    ui.on_fit_by(|what| with(|a| a.fit_by(&what)));
    ui.on_panels(|| with(app::App::panels));
    app::start(&ui);
    ui.run()?;
    Ok(())
}
