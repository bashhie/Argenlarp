//! The active F10 painter and input use one client-pixel/reference-space map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Domain(usize),
    Tab(usize),
    Row(usize),
    Close,
    Back,
    Choice(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Rect(pub f32, pub f32, pub f32, pub f32);
impl Rect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.0 && x < self.2 && y >= self.1 && y < self.3
    }
    pub fn feedback(self) -> [f32; 4] {
        [self.0, self.1, self.2 - self.0, self.3 - self.1]
    }
}
pub const TAB_X: f32 = 472.0;
pub const TAB_END: f32 = 1768.0;
pub const CLOSE: Rect = Rect(1600.0, 962.0, 1768.0, 1002.0);
pub const HEADER_CLOSE: Rect = Rect(1570.0, 146.0, 1768.0, 180.0);
pub const BACK: Rect = Rect(1362.0, 354.0, 1756.0, 398.0);
pub const CHOICE_TOP: f32 = 402.0;
pub const CHOICE_STEP: f32 = 40.0;
pub const CHOICE_VISIBLE: usize = 11;
pub fn domain(i: usize) -> Rect {
    let y = 254.0 + i as f32 * 68.0;
    Rect(148.0, y, 436.0, y + 56.0)
}
pub fn tab(i: usize, count: usize) -> Rect {
    let width = (TAB_END - TAB_X) / count.max(1) as f32;
    let x = TAB_X + i as f32 * width;
    Rect(x, 202.0, x + width - 6.0, 244.0)
}
pub fn row(a: f32, b: f32) -> Rect { Rect(482.0, a + 4.0, 1318.0, b - 4.0) }
pub fn choice(i: usize) -> Rect {
    let y = CHOICE_TOP + i as f32 * CHOICE_STEP;
    Rect(1370.0, y, 1748.0, y + 38.0)
}

#[derive(Clone, Copy)]
pub struct Transform { pub scale: f32, pub ox: f32, pub oy: f32 }
impl Transform {
    pub fn new(width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 { return None; }
        let scale = (width as f32 / 1920.0).min(height as f32 / 1080.0);
        Some(Self { scale, ox: (width as f32 - 1920.0 * scale) / 2.0,
            oy: (height as f32 - 1080.0 * scale) / 2.0 })
    }
    pub fn point(self, x: i32, y: i32) -> Option<(f32, f32)> {
        let p = ((x as f32 - self.ox) / self.scale, (y as f32 - self.oy) / self.scale);
        (p.0 >= 0.0 && p.0 < 1920.0 && p.1 >= 0.0 && p.1 < 1080.0).then_some(p)
    }
}
pub fn point(width: i32, height: i32, x: i32, y: i32) -> Option<(f32, f32)> {
    Transform::new(width, height)?.point(x, y)
}
pub fn target(x: f32, y: f32, rows: &[(f32, f32)], tab_count: usize,
    domain_count: usize, choosing: Option<usize>) -> Option<(Hit, Rect)> {
    for rect in [CLOSE, HEADER_CLOSE] {
        if rect.contains(x,y) { return Some((Hit::Close,rect)); }
    }
    if let Some(count) = choosing {
        if BACK.contains(x,y) { return Some((Hit::Back,BACK)); }
        for i in 0..count.min(CHOICE_VISIBLE) {
            let rect=choice(i);
            if rect.contains(x,y) { return Some((Hit::Choice(i),rect)); }
        }
        // An open chooser owns its interaction; clicking underlying rows must
        // not accidentally commit the previous row's pending selection.
        return None;
    }
    for i in 0..domain_count {
        let rect=domain(i);
        if rect.contains(x,y) { return Some((Hit::Domain(i),rect)); }
    }
    for i in 0..tab_count {
        let rect=tab(i,tab_count);
        if rect.contains(x,y) { return Some((Hit::Tab(i),rect)); }
    }
    for (i,&(a,b)) in rows.iter().enumerate() {
        let rect=row(a,b);
        if a>=266.0 && b<=866.0 && rect.contains(x,y) { return Some((Hit::Row(i),rect)); }
    }
    None
}
pub fn hit(width:i32,height:i32,x:i32,y:i32,rows:&[(f32,f32)],tab_count:usize,
    domain_count:usize,choosing:Option<usize>) -> Option<Hit> {
    let (x,y)=point(width,height,x,y)?;
    target(x,y,rows,tab_count,domain_count,choosing).map(|(hit,_)|hit)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn active_painter_centers_hit_at_every_client_shape_and_dpi_scale() {
        for (w,h) in [(640,360),(1280,720),(1600,900),(1920,1080),(2400,1350),(2880,1620),(2560,1080),(1024,768)] {
            let g=Transform::new(w,h).unwrap();
            for (rect,wanted,popup) in [(domain(4),Hit::Domain(4),None),
                (tab(6,7),Hit::Tab(6),None),(row(266.0,342.0),Hit::Row(0),None),
                (choice(2),Hit::Choice(2),Some(5)),(CLOSE,Hit::Close,None),
                (HEADER_CLOSE,Hit::Close,None),(BACK,Hit::Back,Some(5))] {
                let x=(g.ox+(rect.0+rect.2)*0.5*g.scale).round() as i32;
                let y=(g.oy+(rect.1+rect.3)*0.5*g.scale).round() as i32;
                assert_eq!(hit(w,h,x,y,&[(266.0,342.0)],7,6,popup),Some(wanted),"{w}x{h} {wanted:?}");
            }
        }
    }
    #[test]
    fn gaps_old_coordinates_and_modal_underlay_do_not_activate_controls() {
        assert_eq!(hit(1920,1080,300,40,&[],7,6,None),None);
        assert_eq!(hit(1920,1080,300,316,&[],7,6,None),None);
        assert_eq!(hit(1920,1080,1100,300,&[(266.0,342.0)],7,6,Some(3)),None);
        assert_eq!(hit(1920,1080,1400,841,&[],7,6,Some(3)),None);
        assert_eq!(hit(1920,1080,600,300,&[(190.0,266.0)],7,6,None),None);
        assert!(point(2560,1080,1,100).is_none());
        assert!(point(1920,1080,-1,100).is_none());
        assert!(point(0,1080,100,100).is_none());
    }
}
