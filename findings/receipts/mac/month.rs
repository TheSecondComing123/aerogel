const HOUR:u64=1;#[derive(Clone,Copy,Debug,PartialEq,Default)] enum Repeat{#[default]Never,Daily,Weekly,Monthly}
type Local=(i64,i64);
pub fn civil(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let march = (5 * day + 2) / 153;
    let month = if march < 10 { march + 3 } else { march - 9 };
    (era * 400 + year + i64::from(month <= 2), month, day - (153 * march + 2) / 5 + 1)
}
fn day_and_minute(minutes: i64) -> Local {
    (minutes.div_euclid(1440), minutes.rem_euclid(1440))
}
pub fn date_words(day: i64) -> String {
    let (_, month, day) = civil(day);
    let months = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    format!("{day} {}", months[month as usize - 1])
}
fn clock(minute: i64) -> String {
    let (hour, half) = (minute / 60, if minute < 720 { "am" } else { "pm" });
    format!("{}:{:02} {half}", (hour + 11) % 12 + 1, minute % 60)
}
// stand-in for NSTimeZone: a fixed offset in minutes
fn clock_in(zone:&i64, minutes:i64)->i64{minutes+zone}
#[derive(Clone)] struct When{day:i64,minute:i64,lasts:u64,repeat:Repeat,until:Option<i64>,zone:Option<i64>}
impl When{
 fn on_the_clock_in(&self, here:&i64, now:i64)->Self{ let Some(zone)=self.zone.filter(|z| z!=here) else {return self.clone()};
        let day = self.next(day_and_minute(clock_in(&zone, now))).unwrap_or(self.day);
        let there = day * 1440 + self.minute;
        let ahead = clock_in(&zone, there) - there;
        let (moved, minute) = day_and_minute(clock_in(here, there - ahead));
        let shift = moved - day;
  Self{day:self.day+shift,minute,until:self.until.map(|u|u+shift),zone:Some(*here),..self.clone()} }
    fn on(&self, day: i64) -> bool {
        let regular = match self.repeat {
            Repeat::Never => day == self.day,
            Repeat::Daily => true,
            Repeat::Weekly => (day - self.day) % 7 == 0,
            // A month without that day is left out, as calendars do.
            Repeat::Monthly => civil(day).2 == civil(self.day).2,
        };
        regular && day >= self.day && self.until.is_none_or(|until| day <= until)
    }
    fn days(&self, day: i64) -> impl Iterator<Item = i64> {
        let from = day.max(self.day);
        // The 31st can be two months away.
        (from..from + 800).filter(|&day| self.on(day))
    }
    fn next(&self, (today, minute): Local) -> Option<i64> {
        // One may go on past midnight.
        self.days(today - 1).find(|day| (day - today) * 1440 + self.minute + self.lasts as i64 > minute)
    }
}
fn main(){
 // made in Shanghai (+8): monthly on 1 March 2027 (day 20878) at 09:00; viewed in New York (-5)
 let w=When{day:20878,minute:540,lasts:30,repeat:Repeat::Monthly,until:None,zone:Some(480)};
 let now=(20878-10)*1440;
 let h=w.on_the_clock_in(&-300,now);
 println!("app says: day {} of every month at {}", civil(h.day).2, clock(h.minute));
 let mut t=now;
 for _ in 0..4 {
   let real=w.next(day_and_minute(t+480)).unwrap()*1440+w.minute-480; // the real instant
   let (rd,rm)=day_and_minute(real-300);
   let ny=w.on_the_clock_in(&-300,t);
   let shown=ny.next(day_and_minute(t-300)).unwrap();
   println!("really {} {}  | app shows {} {}", date_words(rd), clock(rm), date_words(shown), clock(ny.minute));
   t=real+1440*2;
 }
}
