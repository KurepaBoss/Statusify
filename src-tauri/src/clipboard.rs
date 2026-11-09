//! Copying an image to the clipboard on Linux.
//!
//! The pages copy their images (a lyric card, the Wrapped card) with the web
//! clipboard API, which WebKitGTK only half supports: text works, an image
//! does not reliably arrive. GTK's own clipboard does, on X11 and on Wayland.

use gtk::prelude::*;
use tauri::AppHandle;

/// Put a PNG on the clipboard. The image stays available while the app runs
/// (a clipboard manager keeps it afterwards, where there is one).
pub fn copy_png(app: &AppHandle, png: Vec<u8>) -> Result<(), String> {
    crate::layer::on_main(app, move || {
        let loader = gtk::gdk_pixbuf::PixbufLoader::with_type("png").map_err(|e| e.to_string())?;
        loader.write(&png).map_err(|e| e.to_string())?;
        loader.close().map_err(|e| e.to_string())?;
        let image = loader.pixbuf().ok_or("the image could not be read")?;
        let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
        clipboard.set_image(&image);
        clipboard.store();
        Ok(())
    })
    .unwrap_or_else(|| Err("the clipboard did not answer".into()))
}
