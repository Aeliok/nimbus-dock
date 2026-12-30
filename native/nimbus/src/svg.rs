//! Just enough SVG for Nimbus's own icons: paths, rounded rectangles, circles

#[derive(Debug, PartialEq)]
pub enum Seg {
    Move((f32, f32)),
    Line((f32, f32)),
    Cubic((f32, f32), (f32, f32), (f32, f32)),
    Arc { rx: f32, ry: f32, rot: f32, large: bool, sweep: bool, to: (f32, f32) },
    Close,
}
#[derive(Debug)]
pub enum Kind {
    Path(Vec<Seg>),
    Rect { x: f32, y: f32, w: f32, h: f32, r: f32 },
    Circle { x: f32, y: f32, r: f32 },
}
#[derive(Debug)]
pub struct Elem {
    pub kind: Kind,
    pub fill: bool,
    pub opacity: f32,
    pub shift: (f32, f32),
}

pub fn parse(s: &str) -> Vec<Elem> {
    s.split('<').filter(|t| !t.trim().is_empty()).filter_map(elem).collect()
}
fn elem(t: &str) -> Option<Elem> {
    // the value of an attribute: what follows ` name="`
    let get = |k: &str| {
        let i = t.find(&format!(" {k}=\""))? + k.len() + 3;
        Some(&t[i..i + t[i..].find('"')?])
    };
    let num = |k: &str| get(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let kind = match t.split(' ').next()? {
        "path" => Kind::Path(path(get("d")?)),
        "rect" => Kind::Rect { x: num("x"), y: num("y"), w: num("width"), h: num("height"), r: num("rx") },
        "circle" => Kind::Circle { x: num("cx"), y: num("cy"), r: num("r") },
        _ => return None,
    };
    let shift = get("transform").and_then(|v| v.strip_prefix("translate(")).map_or((0.0, 0.0), |v| {
        let mut n = Nums::new(v.trim_end_matches(')'));
        (n.num().unwrap_or(0.0), n.num().unwrap_or(0.0))
    });
    Some(Elem { kind, fill: get("fill").is_some_and(|f| f != "none"), opacity: get("opacity").and_then(|v| v.parse().ok()).unwrap_or(1.0), shift })
}

struct Nums<'a> {
    s: &'a [u8],
    i: usize,
}
impl<'a> Nums<'a> {
    fn new(s: &'a str) -> Self {
        Nums { s: s.as_bytes(), i: 0 }
    }
    fn skip(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b',' | b'\n') {
            self.i += 1;
        }
    }
    fn command(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.s.get(self.i)?;
        c.is_ascii_alphabetic().then(|| {
            self.i += 1;
            c
        })
    }
    fn num(&mut self) -> Option<f32> {
        self.skip();
        let from = self.i;
        let mut dot = false;
        while let Some(&c) = self.s.get(self.i) {
            match c {
                b'0'..=b'9' => {}
                b'-' | b'+' if self.i == from => {}
                b'.' if !dot => dot = true,
                _ => break,
            }
            self.i += 1;
        }
        std::str::from_utf8(&self.s[from..self.i]).ok()?.parse().ok()
    }
    /// 0 or 1, often written with no space after it
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = *self.s.get(self.i)?;
        self.i += 1;
        Some(c == b'1')
    }
}

fn path(d: &str) -> Vec<Seg> {
    let mut n = Nums::new(d);
    let mut out = Vec::new();
    let (mut p, mut start, mut ctl) = ((0.0f32, 0.0f32), (0.0, 0.0), None::<(f32, f32)>);
    let mut cmd = b'M';
    loop {
        if let Some(c) = n.command() {
            cmd = c;
        } else {
            n.skip();
            if n.i >= n.s.len() {
                break;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        let o = if rel { p } else { (0.0, 0.0) };
        let mut last = None;
        macro_rules! pt {
            () => {
                match (n.num(), n.num()) {
                    (Some(x), Some(y)) => (x + o.0, y + o.1),
                    _ => return out,
                }
            };
        }
        match cmd.to_ascii_uppercase() {
            b'M' => {
                p = pt!();
                start = p;
                out.push(Seg::Move(p));
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                p = pt!();
                out.push(Seg::Line(p));
            }
            b'H' => {
                let Some(x) = n.num() else { break };
                p.0 = x + o.0;
                out.push(Seg::Line(p));
            }
            b'V' => {
                let Some(y) = n.num() else { break };
                p.1 = y + o.1;
                out.push(Seg::Line(p));
            }
            b'C' => {
                let (a, b, c) = (pt!(), pt!(), pt!());
                out.push(Seg::Cubic(a, b, c));
                last = Some(b);
                p = c;
            }
            b'S' => {
                let a = ctl.map_or(p, |c| (2.0 * p.0 - c.0, 2.0 * p.1 - c.1));
                let (b, c) = (pt!(), pt!());
                out.push(Seg::Cubic(a, b, c));
                last = Some(b);
                p = c;
            }
            b'Q' => {
                // the same curve, written as a cubic one
                let (q, c) = (pt!(), pt!());
                let to = |e: (f32, f32)| (e.0 + (q.0 - e.0) * 2.0 / 3.0, e.1 + (q.1 - e.1) * 2.0 / 3.0);
                out.push(Seg::Cubic(to(p), to(c), c));
                p = c;
            }
            b'A' => {
                let (Some(rx), Some(ry), Some(rot), Some(large), Some(sweep)) = (n.num(), n.num(), n.num(), n.flag(), n.flag()) else { break };
                p = pt!();
                out.push(Seg::Arc { rx, ry, rot, large, sweep, to: p });
            }
            b'Z' => {
                out.push(Seg::Close);
                p = start;
            }
            _ => break,
        }
        ctl = last;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_icon_is_understood() {
        for (n, s) in crate::icons_data::ICONS.iter().chain(crate::icons_circum::CIRCUM) {
            assert!(!s.split(" d=\"").skip(1).any(|d| d[..d.find('"').unwrap()].contains(['T', 't', 'e', 'E'])), "{n}: a curve that isn't known");
            let e = parse(s);
            assert_eq!(e.len(), s.matches("<path").count() + s.matches("<rect").count() + s.matches("<circle").count(), "{n}");
            for x in e {
                if let Kind::Path(p) = x.kind {
                    assert!(p.len() > 1 && matches!(p[0], Seg::Move(_)), "{n}");
                    for q in p {
                        if let Seg::Move(a) | Seg::Line(a) | Seg::Cubic(_, _, a) | Seg::Arc { to: a, .. } = q {
                            assert!((-1.0..=25.0).contains(&a.0) && (-1.0..=25.0).contains(&a.1), "{n} {a:?}");
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn numbers_run_together() {
        assert_eq!(path("M1.5.5l-2-3a.9.9 0 0110 1"), vec![
            Seg::Move((1.5, 0.5)),
            Seg::Line((-0.5, -2.5)),
            Seg::Arc { rx: 0.9, ry: 0.9, rot: 0.0, large: false, sweep: true, to: (9.5, -1.5) },
        ]);
    }
}
