//! Pure geometry shared by paint hit testing. Reference space is 1920 x 1080.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Domain(usize),
    Tab(usize),
    Row(usize),
    Previous(usize),
    Next(usize),
    Apply,
    Cancel,
    Close,
    Choice(usize),
    Slider(usize, u16),
}
pub fn point(width: i32, height: i32, x: i32, y: i32) -> Option<(f32, f32)> {
    let k = (width as f32 / 1920.0).min(height as f32 / 1080.0);
    if k <= 0.0 {
        return None;
    }
    let p = (
        (x as f32 - (width as f32 - 1920.0 * k) / 2.0) / k,
        (y as f32 - (height as f32 - 1080.0 * k) / 2.0) / k,
    );
    (p.0 >= 0.0 && p.0 <= 1920.0 && p.1 >= 0.0 && p.1 <= 1080.0).then_some(p)
}
pub const TAB_X: f32 = 472.0;
pub const TAB_END: f32 = 1768.0;
pub fn hit(
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    rows: &[(f32, f32)],
    tab_count: usize,
    choosing: Option<usize>,
) -> Option<Hit> {
    let (x, y) = point(width, height, x, y)?;
    if (148.0..436.0).contains(&x) && (254.0..662.0).contains(&y) {
        let i = ((y - 254.0) / 68.0) as usize;
        if (y - 254.0) % 68.0 < 56.0 {
            return Some(Hit::Domain(i));
        }
    }
    if y >= 202.0 && y < 244.0 && x >= TAB_X && x < TAB_END && tab_count > 0 {
        return Some(Hit::Tab(
            (((x - TAB_X) / (TAB_END - TAB_X)) * tab_count as f32) as usize,
        ));
    }
    if x >= 1570.0 && y >= 146.0 && y < 179.0 {
        return Some(Hit::Close);
    }
    if x >= 1362.0 && x < 1756.0 && y >= 402.0 && y < 842.0 {
        if let Some(count) = choosing {
            let i = ((y - 402.0) / 40.0) as usize;
            return (i < count).then_some(Hit::Choice(i));
        }
    }
    if y >= 962.0 && y < 1002.0 {
        if x >= 1320.0 && x < 1580.0 {
            return Some(Hit::Apply);
        }
        if x >= 1110.0 && x < 1300.0 {
            return Some(Hit::Cancel);
        }
        if x >= 1600.0 && x < 1768.0 {
            return Some(Hit::Close);
        }
    }
    if x >= 482.0 && x < 1318.0 {
        for (i, &(a, b)) in rows.iter().enumerate() {
            if y >= a + 4.0 && y < b - 4.0 && a >= 266.0 && b <= 866.0 {
                return Some(
                    if x >= 990.0 && x <= 1290.0 && y >= a + 40.0 && y <= a + 63.0 {
                        Hit::Slider(
                            i,
                            (((x - 1000.0) / 280.0).clamp(0.0, 1.0) * 65535.0).round() as u16,
                        )
                    } else if x >= 1290.0 {
                        Hit::Next(i)
                    } else if x >= 970.0 && x < 1000.0 {
                        Hit::Previous(i)
                    } else {
                        Hit::Row(i)
                    },
                );
            }
        }
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widescreen_letterbox_and_rows_are_reversible() {
        for (w, h) in [(1280, 720), (1920, 1080), (2560, 1080), (1024, 768)] {
            let k = (w as f32 / 1920.0).min(h as f32 / 1080.0);
            let x = ((w as f32 - 1920.0 * k) / 2.0 + 600.0 * k) as i32;
            let y = ((h as f32 - 1080.0 * k) / 2.0 + 300.0 * k) as i32;
            assert_eq!(
                hit(w, h, x, y, &[(266.0, 342.0)], 3, None),
                Some(Hit::Row(0))
            );
        }
        assert!(point(2560, 1080, 1, 100).is_none());
    }
}
