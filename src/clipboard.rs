//! The system's clipboard.

/// The clipboard, reached the first time something is copied. (Kept: what is copied on Linux is there for as long as
/// this is.)
#[derive(Default)]
pub struct Clipboard {
    #[cfg(desktop)]
    inner: std::cell::RefCell<Option<arboard::Clipboard>>,
}

impl Clipboard {
    pub fn text(&self, text: &str) -> Result<(), String> {
        #[cfg(desktop)]
        return self.with(|c| c.set_text(text));
        #[cfg(phone)]
        return crate::files::phone::copy_text(text);
        #[cfg(web)]
        return web::text(text);
    }

    /// `text`, and `html` where the clipboard keeps both: pasted where formatting goes, it comes with it.
    pub fn rich_text(&self, text: &str, html: &str) -> Result<(), String> {
        #[cfg(desktop)]
        return self.with(|c| c.set_html(html, Some(text)));
        #[cfg(not(desktop))]
        {
            let _ = html;
            self.text(text)
        }
    }

    /// (With the feature `pictures`.) A picture `width` wide: its pixels by rows, each red, green, blue and alpha. (On Android the app needs a
    /// `FileProvider` named `<package>.files`, of the cache folder's `tayne/clipboard`.)
    #[cfg(feature = "pictures")]
    pub fn picture(&self, width: u32, rgba: Vec<u8>) -> Result<(), String> {
        let height = (rgba.len() / 4).checked_div(width as usize).unwrap_or(0);
        #[cfg(desktop)]
        return self.with(|c| {
            c.set_image(arboard::ImageData {
                width: width as usize,
                height,
                bytes: rgba.into(),
            })
        });
        #[cfg(not(desktop))]
        {
            let png = png(width, height as u32, &rgba).map_err(|e| e.to_string())?;
            #[cfg(phone)]
            return crate::files::phone::copy_png(&png);
            #[cfg(web)]
            return web::png(&png);
        }
    }

    #[cfg(desktop)]
    fn with(&self, put: impl FnOnce(&mut arboard::Clipboard) -> Result<(), arboard::Error>) -> Result<(), String> {
        let mut inner = self.inner.borrow_mut();
        let clipboard = match &mut *inner {
            Some(clipboard) => clipboard,
            none => none.insert(arboard::Clipboard::new().map_err(|e| e.to_string())?),
        };
        put(clipboard).map_err(|e| e.to_string())
    }
}

#[cfg(all(feature = "pictures", not(desktop)))]
fn png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(out)
}

/// A page's. What becomes of a copy is a promise, so a refusal is logged.
#[cfg(web)]
mod web {
    use wasm_bindgen::JsCast;
    #[cfg(feature = "pictures")]
    use wasm_bindgen::JsValue;

    fn clipboard() -> Result<web_sys::Clipboard, String> {
        let navigator = web_sys::window().ok_or("the page has no window")?.navigator();
        // (Only a secure page has one.)
        match js_sys::Reflect::get(&navigator, &"clipboard".into()) {
            Ok(clipboard) if !clipboard.is_undefined() => Ok(clipboard.unchecked_into()),
            _ => Err("the page has no clipboard".into()),
        }
    }

    pub fn text(text: &str) -> Result<(), String> {
        let written = clipboard()?.write_text(text);
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(why) = written.await {
                log::warn!("copying to the clipboard: {why:?}");
            }
        });
        Ok(())
    }

    #[cfg(feature = "pictures")]
    pub fn png(png: &[u8]) -> Result<(), String> {
        let clipboard = clipboard()?;
        let written = item(png).map(|item| clipboard.write(&js_sys::Array::of1(&item).unchecked_into()));
        let written = written.map_err(|why| format!("{why:?}"))?;
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(why) = written.await {
                log::warn!("copying a picture to the clipboard: {why:?}");
            }
        });
        Ok(())
    }

    /// (`ClipboardItem` is made by name: a browser may have none.)
    #[cfg(feature = "pictures")]
    fn item(png: &[u8]) -> Result<JsValue, JsValue> {
        let options = web_sys::BlobPropertyBag::new();
        options.set_type("image/png");
        let bytes = js_sys::Uint8Array::new_with_length(png.len() as u32);
        bytes.copy_from(png);
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&js_sys::Array::of1(&bytes), &options)?;
        let kinds = js_sys::Object::new();
        js_sys::Reflect::set(&kinds, &"image/png".into(), &blob)?;
        let window = web_sys::window().ok_or("the page has no window")?;
        let made: js_sys::Function = js_sys::Reflect::get(&window, &"ClipboardItem".into())?.dyn_into()?;
        js_sys::Reflect::construct(&made, &js_sys::Array::of1(&kinds))
    }
}
