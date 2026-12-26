//! Random trees of keyed columns, a responsive panel and lists against a direct model.
use std::collections::HashMap;
use windows_ui_next::{Event::*, *};
#[derive(Clone, Debug, Default)]
struct Page {
    order: Vec<u64>,
    counts: HashMap<u64, usize>,
    flip: i32,
    header: bool,
    sent: Vec<(u64, u64)>,
    ids: Vec<u64>,
}
enum M {
    Set(Box<dyn FnOnce(&mut Page)>),
    Hit(u64, u64),
}
impl Component for Page {
    type Message = M;
    fn update(&mut self, m: M, _: &mut Context<Self>) {
        match m {
            M::Set(f) => f(self),
            M::Hit(a, b) => self.sent.push((a, b)),
        }
    }
    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let mut c = column();
        if self.header {
            c = c.child(
                button("h")
                    .on_click(cx.callback(|()| M::Hit(99, 0)))
                    .key(1000u64),
            );
        }
        c.child(
            cx.responsive(|p, size, cx| {
                let mut order = p.order.clone();
                if size.x as i32 >= p.flip {
                    order.reverse();
                }
                column()
                    .children(order.into_iter().map(|k| {
                        column()
                            .child(
                                cx.list(p.counts[&k].min(p.ids.len()), 40.0, move |p, i, cx| {
                                    let id = p.ids[i];
                                    button(format!("{k}:{id}"))
                                        .key(id)
                                        .on_click(cx.callback(move |()| M::Hit(k, id)))
                                })
                                .height(Length::Fixed(80.0))
                                .key(7u64),
                            )
                            .key(k)
                    }))
                    .into()
            })
            .height(Length::Fixed(300.0))
            .key(5u64),
        )
        .into()
    }
}
#[derive(Default)]
struct Model {
    offsets: HashMap<u64, i64>,
    born: HashMap<u64, u64>,
    clock: u64,
    width: i32,
    height: i32,
    page: i64,
}
type Life = (u64, u64, u64);
struct Shot {
    rows: Vec<(Life, i32, i32)>,
    lists: Vec<((u64, u64), i32, i32)>,
    height: i32,
}
impl Model {
    fn frame(&mut self, p: &Page) -> (Vec<((u64, u64), i32, i32)>, Vec<(u64, i32, i32)>) {
        let extent = 20 + if p.header { 52 } else { 0 } + 300 + 8 + 12;
        self.page = self.page.clamp(0, (extent - self.height as i64).max(0));
        let mut order = p.order.clone();
        if self.width - 40 >= p.flip {
            order.reverse();
        }
        let mut y = 20 - self.page as i32;
        let (mut rows, mut lists) = (vec![], vec![]);
        if p.header {
            rows.push(((99, 0), y, y + 44));
            y += 52;
        }
        self.offsets.retain(|k, _| p.order.contains(k));
        self.born.retain(|k, _| p.order.contains(k));
        for k in order {
            let n = p.counts[&k].min(p.ids.len());
            if !self.born.contains_key(&k) {
                self.clock += 1;
                self.born.insert(k, self.clock);
            }
            let o = self.offsets.entry(k).or_default();
            *o = (*o).clamp(0, (n as i64 * 40 - 80).max(0));
            lists.push((k, y, y + 80));
            for (i, &id) in p.ids.iter().take(n).enumerate() {
                let t = y + i as i32 * 40 - *o as i32;
                let (a, b) = (t.max(y), (t + 40).min(y + 80));
                if a < b {
                    rows.push(((k, id), a, b));
                }
            }
            y += 88;
        }
        let h = self.height;
        rows.retain(|r| r.2 > 0 && r.1 < h);
        lists.retain(|r| r.2 > 0 && r.1 < h);
        (rows, lists)
    }
}
#[test]
fn random_nested_trees_match_the_model() {
    let mut clicks = 0;
    for seed in 1..=3000u64 {
        let mut st = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut rnd = |n: u64| {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            st % n
        };
        let mut ui = Driver::new(Page {
            order: vec![1, 2, 3],
            counts: (0..6).map(|k| (k, 6)).collect(),
            flip: 280,
            header: true,
            ids: (0..8).collect(),
            ..Default::default()
        });
        let mut m = Model {
            width: 300,
            height: 260,
            ..Default::default()
        };
        ui.dispatch(Resize(300, 260));
        let mut lives: HashMap<(u64, u64), u64> = HashMap::new();
        let mut next = 0;
        let mut shot = Shot {
            rows: vec![],
            lists: vec![],
            height: 0,
        };
        let mut press: Option<Life> = None;
        let mut last = 0;
        let mut focus: Option<Life> = None;
        // realized = rows built for a list viewport, whether or not the page clips them.
        let sync =
            |m: &mut Model, p: &Page, lives: &mut HashMap<(u64, u64), u64>, next: &mut u64| {
                let h = m.height;
                let rows = {
                    m.frame(p);
                    let page = m.page;
                    m.height = 100_000;
                    m.page = 0;
                    let r = m.frame(p).0;
                    m.height = h;
                    m.page = page;
                    r
                };
                let keys: Vec<_> = rows.iter().map(|r| r.0).collect();
                lives.retain(|k, _| keys.contains(k));
                for k in keys {
                    lives.entry(k).or_insert_with(|| {
                        *next += 1;
                        *next
                    });
                }
                rows
            };
        sync(&mut m, ui.component(), &mut lives, &mut next);
        for step in 0..60 {
            let ctx = format!("seed {seed} step {step}");
            let mut y = rnd(260) as i32;
            let action = rnd(12).min(9);
            // This list has no key lookup. An offscreen item can only be recognized at
            // its last index. Submitted hits still expire when it leaves the viewport.
            let position = |p: &Page, (k, id, _): Life| {
                p.order
                    .contains(&k)
                    .then(|| p.ids.iter().take(p.counts[&k]).position(|&i| i == id))
                    .flatten()
            };
            let prior = focus.and_then(|f| position(ui.component(), f));
            let follow = focus.filter(|f| {
                matches!(action, 5..=7)
                    && m.frame(ui.component()).0.iter().any(|r| r.0 == (f.0, f.1))
            });
            if action >= 8 && last > 0 {
                y = last;
            }
            let hit = |shot: &Shot, m: &Model| {
                if y < shot.height && y < m.height {
                    shot.rows
                        .iter()
                        .find(|r| (r.1..r.2).contains(&y))
                        .map(|r| r.0)
                } else {
                    None
                }
            };
            match if action == 9 { 1 } else { action } {
                0 => {
                    last = y;
                    let h = hit(&shot, &m);
                    let alive = h.filter(|l| lives.get(&(l.0, l.1)) == Some(&l.2));
                    press = alive;
                    if y < m.height && (h.is_none() || alive.is_some()) {
                        focus = alive;
                    }
                    ui.dispatch(Down(50, y));
                }
                1 => {
                    let h = hit(&shot, &m);
                    let want: Vec<_> = press
                        .take()
                        .filter(|p| Some(*p) == h)
                        .map(|p| (p.0, p.1))
                        .into_iter()
                        .collect();
                    let n = ui.component().sent.len();
                    ui.dispatch(Up(50, y));
                    assert_eq!(ui.component().sent[n..], want, "{ctx}");
                    clicks += want.len();
                }
                2 | 3 => {
                    let d = rnd(200) as i32 - 100;
                    let l = if y < shot.height {
                        shot.lists
                            .iter()
                            .find(|r| (r.1..r.2).contains(&y))
                            .map(|r| r.0)
                    } else {
                        None
                    };
                    match l {
                        // The page takes a wheel that the list under it cannot use.
                        Some((k, born))
                            if m.born.get(&k) == Some(&born) && {
                                let n = ui.component().counts[&k].min(ui.component().ids.len());
                                let o = m.offsets[&k];
                                (o + d as i64).clamp(0, (n as i64 * 40 - 80).max(0)) != o
                            } =>
                        {
                            *m.offsets.get_mut(&k).unwrap() += d as i64;
                        }
                        _ => m.page += d as i64,
                    }
                    ui.dispatch(Wheel(50, y, d));
                }
                4 => {
                    let (w, h) = (260 + rnd(120) as i32, 100 + rnd(160) as i32);
                    // Focus reveal on resize is covered separately.
                    ui.dispatch(Down(5, 5));
                    press = None;
                    focus = None;
                    m.width = w;
                    m.height = h;
                    ui.dispatch(Resize(w as u32, h as u32));
                }
                5 => {
                    let mut o: Vec<u64> = (0..6).filter(|_| rnd(2) == 0).take(3).collect();
                    if rnd(2) == 0 {
                        o.reverse();
                    }
                    ui.update(M::Set(Box::new(move |p| p.order = o)));
                }
                6 => {
                    let (k, n) = (rnd(6), rnd(9) as usize);
                    ui.update(M::Set(Box::new(move |p| {
                        p.counts.insert(k, n);
                    })));
                }
                7 => {
                    let mut ids: Vec<u64> = (0..8).collect();
                    for i in (1..8).rev() {
                        ids.swap(i, rnd(i as u64 + 1) as usize);
                    }
                    let hd = rnd(2) == 0;
                    ui.update(M::Set(Box::new(move |p| {
                        p.ids = ids;
                        p.header = hd;
                    })));
                }
                _ => {
                    ui.render(|_| Ok::<_, ()>(true)).unwrap();
                    let (r, l) = m.frame(ui.component());
                    shot = Shot {
                        rows: r
                            .into_iter()
                            .map(|(k, a, b)| ((k.0, k.1, lives[&k]), a, b))
                            .collect(),
                        lists: l
                            .into_iter()
                            .map(|(k, a, b)| ((k, m.born[&k]), a, b))
                            .collect(),
                        height: m.height,
                    };
                }
            }
            let realized = sync(&mut m, ui.component(), &mut lives, &mut next);
            press = press.filter(|p| lives.get(&(p.0, p.1)) == Some(&p.2));
            focus = focus.and_then(|p| {
                let life = lives.get(&(p.0, p.1)).copied();
                if life.is_some() || (prior.is_some() && position(ui.component(), p) == prior) {
                    Some((p.0, p.1, life.unwrap_or(p.2)))
                } else {
                    None
                }
            });
            if let Some((k, id, _)) =
                follow.filter(|f| Some(*f) == focus && lives.contains_key(&(f.0, f.1)))
            {
                let (_, mut top, mut bottom) =
                    realized.into_iter().find(|r| r.0 == (k, id)).unwrap();
                if bottom <= m.page as i32 || top >= m.page as i32 + m.height {
                    // Fit the item in its list first, then fit that rectangle in the page.
                    if let Some(offset) = m.offsets.get_mut(&k) {
                        let item =
                            ui.component().ids.iter().position(|&i| i == id).unwrap() as i64 * 40;
                        let list = top - (item - *offset).max(0) as i32;
                        *offset = (*offset).clamp(item - 40, item);
                        top = list + (item - *offset) as i32;
                        bottom = top + 40;
                    }
                    m.page = m.page.clamp((bottom - m.height) as i64, top as i64);
                    sync(&mut m, ui.component(), &mut lives, &mut next);
                    press = press.filter(|p| lives.get(&(p.0, p.1)) == Some(&p.2));
                }
            }
            let (rows, _) = m.frame(ui.component());
            let name = |k: (u64, u64)| {
                if k.0 == 99 {
                    "h".into()
                } else {
                    format!("{}:{}", k.0, k.1)
                }
            };
            let want: Vec<_> = rows
                .iter()
                .map(|r| {
                    (
                        name(r.0),
                        r.1,
                        r.2,
                        press.is_some_and(|p| (p.0, p.1) == r.0),
                        focus.is_some_and(|p| (p.0, p.1) == r.0),
                    )
                })
                .collect();
            let got: Vec<_> = ui
                .rows()
                .map(|r| {
                    (
                        r.text.to_string(),
                        r.top.max(if r.clip.1 == i32::MAX {
                            i32::MIN
                        } else {
                            r.clip.0
                        }),
                        (r.top + r.height).min(r.clip.1),
                        r.pressed,
                        r.focused,
                    )
                })
                .collect();
            assert_eq!(got, want, "{ctx}");
        }
    }
    println!("{clicks} clicks");
    assert!(clicks > 1000);
}
