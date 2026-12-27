use std::time::Duration; struct Phrase{text:String,late:bool}
const STAY: f32 = 1.5;
const A_WORD: f32 = 0.33;
const LATE: f64 = 4.5;
pub fn spoken(phrase: &Phrase) -> (Duration, Duration) {
    let ago = if phrase.late { 20. } else { LATE as f32 };
    (Duration::from_secs_f32(A_WORD * phrase.text.split_whitespace().count() as f32), Duration::from_secs_f32(ago))
}
fn long(phrase: &Phrase) -> Duration {
    Duration::from_secs_f32(1. + (A_WORD * phrase.text.split_whitespace().count() as f32).max(STAY))
}
fn main(){ for t in ["今天我们要讨论一下下周的钢琴课时间安排，还有你上次问我的那首曲子应该怎么练习。","we will talk about next week's piano lesson and how to practise that piece you asked about"] {
 let p=Phrase{text:t.into(),late:false}; println!("chars={} recorded_cue={:?} on_screen={:?}", t.chars().count(), spoken(&p).0, long(&p)); } }
