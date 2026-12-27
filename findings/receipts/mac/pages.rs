use std::{collections::HashMap,path::PathBuf}; struct Keep{drawings:bool} struct Folder{path:PathBuf,keep:Keep,drawings:usize,pages:HashMap<Option<String>,usize>}
impl Folder{
    pub fn page(&mut self, on: &Option<String>) -> Option<PathBuf> {
        let next = self.pages.values().copied().max().unwrap_or(0).max(self.drawings) + 1;
        let page = *self.pages.entry(on.clone()).or_insert(next);
        self.keep.drawings.then(|| self.path.join(format!("drawings/{page}.png")))
    }
    pub fn turn_page(&mut self, on: &Option<String>) {
        self.pages.remove(on);
    }
    pub fn count_pages(&mut self) {
        self.drawings = std::fs::read_dir(self.path.join("drawings")).map_or(0, |pages| pages.count());
    }
}
fn main(){
 let dir=std::env::temp_dir().join("aerogel-pages-receipt"); let _=std::fs::remove_dir_all(&dir); std::fs::create_dir_all(dir.join("drawings")).unwrap();
 let mut f=Folder{path:dir,keep:Keep{drawings:true},drawings:0,pages:HashMap::new()};
 let (a,b)=(Some("ana".to_string()),Some("ben".to_string()));
 f.page(&a); // line on Ana's screen, undone before the 700 ms save
 let p=f.page(&b).unwrap(); std::fs::write(&p,"first drawing").unwrap(); f.count_pages();
 println!("saved {}", p.display());
 f.turn_page(&a); f.turn_page(&b); // Undo on Ana's, then clear on Ben's
 let q=f.page(&b).unwrap(); println!("next page {}  overwrites: {}", q.display(), q.exists());
}
