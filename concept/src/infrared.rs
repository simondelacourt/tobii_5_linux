use gtk::gdk;
use head_camera::Image;

/// Show the device's raw grayscale bytes. No contrast correction or mirroring.
pub fn texture(image: &Image) -> gdk::MemoryTexture {
    let mut rgb = Vec::with_capacity(image.width * image.height * 3);
    for row in image.pixels.chunks_exact(image.stride).take(image.height) {
        for &v in &row[..image.width] {
            rgb.extend([v, v, v]);
        }
    }
    gdk::MemoryTexture::new(
        image.width as i32,
        image.height as i32,
        gdk::MemoryFormat::R8g8b8,
        &gtk::glib::Bytes::from_owned(rgb),
        image.width * 3,
    )
}
