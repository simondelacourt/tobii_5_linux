#[path = "../src/infrared.rs"]
mod infrared;
use gtk::{glib, prelude::*};
use head_camera::Camera;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    gtk::init()?;
    let mut camera = Camera::open()?;
    let frame = Arc::new(Mutex::new(None));
    let inbox = frame.clone();
    let thread = std::thread::spawn(move || {
        while Arc::strong_count(&inbox) > 1 {
            let image = camera.next_image().map(|mut f| {
                f.enhance();
                f
            });
            let failed = image.is_err();
            *inbox.lock().unwrap() = Some(image);
            if failed {
                break;
            }
        }
    });
    let picture = gtk::Picture::new();
    let win = gtk::Window::builder()
        .title("Tobii 5 · Infrared · Auto contrast")
        .default_width(480)
        .default_height(480)
        .child(&picture)
        .build();
    let loop_ = glib::MainLoop::new(None, false);
    let quit = loop_.clone();
    win.connect_close_request(move |_| {
        quit.quit();
        glib::Propagation::Proceed
    });
    let source = glib::timeout_add_local(Duration::from_millis(16), move || {
        if let Some(result) = frame.lock().unwrap().take() {
            match result {
                Ok(image) => picture.set_paintable(Some(&infrared::texture(&image))),
                Err(_) => picture.set_paintable(None::<&gtk::gdk::Paintable>),
            }
        }
        glib::ControlFlow::Continue
    });
    win.present();
    loop_.run();
    source.remove();
    let _ = thread.join();
    Ok(())
}
