//! What the app and the site have to agree on. The site runs it as web/src/lib/rules.wasm, which
//! scripts/rules.sh makes.
pub mod rich;

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;

    thread_local! {
        static TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static ANSWER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }

    /// Where the page puts the text it asks about.
    #[unsafe(no_mangle)]
    extern "C" fn room(len: usize) -> *mut u8 {
        TEXT.with_borrow_mut(|text| {
            text.clear();
            text.resize(len, 0);
            text.as_mut_ptr()
        })
    }

    /// Where the answer is, until the next question. How long it is comes first.
    #[unsafe(no_mangle)]
    extern "C" fn rich() -> *const u8 {
        let packed = TEXT.with_borrow(|text| crate::rich::parse(&String::from_utf8_lossy(text)).pack());
        ANSWER.with_borrow_mut(|answer| {
            *answer = (packed.len() as u32).to_le_bytes().to_vec();
            answer.extend(packed);
            answer.as_ptr()
        })
    }
}
