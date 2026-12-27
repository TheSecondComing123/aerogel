//! What the app and the site have to agree on. The site runs it as web/src/lib/rules.wasm, which
//! scripts/rules.sh makes.
pub mod rich;
pub mod spare;

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;

    thread_local! {
        static TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static ANSWER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        /// For what we hear, and for what we send.
        static SPARE: RefCell<[crate::spare::Spare; 2]> = RefCell::default();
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
    fn answer(ask: impl FnOnce(&str) -> Vec<u8>) -> *const u8 {
        let packed = TEXT.with_borrow(|text| ask(&String::from_utf8_lossy(text)));
        ANSWER.with_borrow_mut(|answer| {
            *answer = (packed.len() as u32).to_le_bytes().to_vec();
            answer.extend(packed);
            answer.as_ptr()
        })
    }

    #[unsafe(no_mangle)]
    extern "C" fn rich() -> *const u8 {
        answer(|text| crate::rich::parse(text).pack())
    }

    /// Another call, maybe on another line.
    #[unsafe(no_mangle)]
    extern "C" fn anew() {
        SPARE.take();
    }

    #[unsafe(no_mangle)]
    extern "C" fn spare(now: f64, sending: usize) -> *const u8 {
        answer(|text| SPARE.with_borrow_mut(|spare| spare[sending & 1].read(now, text)).into_bytes())
    }
}
