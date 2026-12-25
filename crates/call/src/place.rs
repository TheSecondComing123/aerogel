//! Where on our screens what we share is, to show there what others draw on it.
use std::sync::{Mutex, Once};


use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject};
use objc2::{AnyThread, Message, define_class, msg_send, sel};
use objc2_core_foundation::{CFArray, CFDictionary, CFRetained, CFString, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowBounds, kCGWindowIsOnscreen,
};
use objc2_foundation::NSError;

#[derive(Clone, Copy)]
enum Picked {
    Window(u32),
    Area(CGRect),
}

static PICKED: Mutex<Option<Picked>> = Mutex::new(None);

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses.
    #[unsafe(super(NSObject))]
    #[name = "AerogelPickerObserver"]
    struct Observer;

    impl Observer {
        #[unsafe(method(contentSharingPicker:didUpdateWithFilter:forStream:))]
        fn picked(&self, _picker: &AnyObject, filter: &AnyObject, _stream: *mut AnyObject) {
            crate::share_sound::picked(filter.retain());
            // SAFETY: that is what the picker hands over.
            crate::share::answer(Some(crate::share::Filter(unsafe { Retained::cast_unchecked(filter.retain()) })));
            // SAFETY: the selectors and types are those of SCContentFilter, SCWindow and SCDisplay.
            let picked = unsafe {
                let mut windows = None;
                let mut displays = None;
                // Since macOS 15.2.
                if msg_send![filter, respondsToSelector: sel!(includedWindows)] {
                    windows = msg_send![filter, includedWindows];
                    displays = msg_send![filter, includedDisplays];
                }
                let only = |list: Option<Retained<AnyObject>>| -> Option<Retained<AnyObject>> {
                    let list = list?;
                    let count: usize = msg_send![&list, count];
                    if count == 1 { msg_send![&list, firstObject] } else { None }
                };
                let style: isize = msg_send![filter, style];
                match (style, only(windows), only(displays)) {
                    (1, Some(window), _) => Picked::Window(msg_send![&window, windowID]),
                    (2, _, Some(display)) => Picked::Area(msg_send![&display, frame]),
                    _ => Picked::Area(msg_send![filter, contentRect]),
                }
            };
            *PICKED.lock().unwrap() = Some(picked);
        }

        #[unsafe(method(contentSharingPicker:didCancelForStream:))]
        fn cancelled(&self, _picker: &AnyObject, _stream: *mut AnyObject) {
            crate::share::answer(None);
        }

        #[unsafe(method(contentSharingPickerStartDidFailWithError:))]
        fn failed(&self, error: &NSError) {
            eprintln!("share: {}", error.localizedDescription());
            crate::share::answer(None);
        }
    }
);

/// Listens to what is picked, for everyone here who wants to know.
pub fn watch() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let Some(class) = AnyClass::get(c"SCContentSharingPicker") else { return };
        // SAFETY: the observer has the methods it is asked for, and it is never freed, as the
        // picker may not keep it.
        unsafe {
            let observer: Retained<Observer> = msg_send![Observer::alloc(), init];
            let picker: Retained<AnyObject> = msg_send![class, sharedPicker];
            let _: () = msg_send![&picker, addObserver: &*observer];
            std::mem::forget(observer);
        }
    });
}

#[cfg(feature = "fake-camera")]
pub fn pretend(area: CGRect) {
    *PICKED.lock().unwrap() = Some(Picked::Area(area));
}

/// Where what we share is now, from the top left of the first screen. None if it can't be seen now, or if we don't know.
pub fn area() -> Option<CGRect> {
    match (*PICKED.lock().unwrap())? {
        Picked::Area(area) => Some(area),
        Picked::Window(id) => {
            let list = CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, id)?;
            // SAFETY: the list holds dictionaries, and the bounds are one too.
            unsafe {
                let list: CFRetained<CFArray<CFDictionary>> = CFRetained::cast_unchecked(list);
                let window = list.get(0)?;
                let key = |key: &'static CFString| window.value((key as *const CFString).cast());
                // Only there if it is.
                if key(kCGWindowIsOnscreen).is_null() {
                    return None;
                }
                let bounds = key(kCGWindowBounds);
                let mut area = CGRect::default();
                let read = CGRectMakeWithDictionaryRepresentation(bounds.cast::<CFDictionary>().as_ref(), &mut area);
                read.then_some(area)
            }
        }
    }
}


#[cfg(test)]
mod tests {
    use objc2_core_foundation::CFNumber;
    use objc2_core_graphics::kCGWindowNumber;

    use super::*;

    #[test]
    fn macos_has_what_we_ask_for() {
        // It is loaded when first needed.
        watch();
        let class = |name| AnyClass::get(name).unwrap();
        let filter = class(c"SCContentFilter");
        filter.verify_sel::<(), isize>(sel!(style)).unwrap();
        filter.verify_sel::<(), CGRect>(sel!(contentRect)).unwrap();
        class(c"SCWindow").verify_sel::<(), u32>(sel!(windowID)).unwrap();
        class(c"SCDisplay").verify_sel::<(), CGRect>(sel!(frame)).unwrap();
    }

    #[test]
    fn finds_a_window() {
        let on_screen = CGWindowListOption::OptionOnScreenOnly;
        let Some(list) = CGWindowListCopyWindowInfo(on_screen, 0) else { return };
        // SAFETY: as in `area`, and the number is one.
        let id = unsafe {
            let list: CFRetained<CFArray<CFDictionary>> = CFRetained::cast_unchecked(list);
            // None where nobody is logged in.
            let Some(window) = list.get(0) else { return };
            let number = window.value((kCGWindowNumber as *const CFString).cast());
            number.cast::<CFNumber>().as_ref().unwrap().as_i64().unwrap() as u32
        };
        *PICKED.lock().unwrap() = Some(Picked::Window(id));
        assert!(area().unwrap().size.width > 0.);
        *PICKED.lock().unwrap() = Some(Picked::Window(u32::MAX));
        assert_eq!(area(), None);
    }
}
