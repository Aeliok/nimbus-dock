//! Math and conversions typed in the search
use std::f64::consts::PI;

const FUNCS: [&str; 9] = ["sqrt", "radq", "sin", "cos", "tan", "log", "ln", "abs", "round"];

struct P<'a> {
    s: &'a [u8],
    i: usize,
}
impl P<'_> {
    fn peek(&mut self) -> u8 {
        while self.s.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
        self.s.get(self.i).copied().unwrap_or(0)
    }
    fn take(&mut self, w: &str) -> bool {
        let yes = self.s[self.i.min(self.s.len())..].starts_with(w.as_bytes());
        if yes {
            self.i += w.len();
        }
        yes
    }
    fn close(&mut self, v: f64) -> Option<f64> {
        (self.peek() == b')').then(|| {
            self.i += 1;
            v
        })
    }
    fn num(&mut self) -> Option<f64> {
        let c = self.peek();
        if self.take("pi") {
            return Some(PI);
        }
        if c.is_ascii_digit() || c == b'.' {
            let from = self.i;
            while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                self.i += 1;
            }
            return std::str::from_utf8(&self.s[from..self.i]).ok()?.parse().ok();
        }
        if let Some(f) = FUNCS.into_iter().find(|f| self.take(f)) {
            if self.peek() != b'(' {
                return None;
            }
            self.i += 1;
            let v = self.add()?;
            let v = self.close(v)?;
            let r = v * PI / 180.0;
            return Some(match f {
                "sqrt" | "radq" => v.sqrt(),
                "sin" => r.sin(),
                "cos" => r.cos(),
                "tan" => r.tan(),
                "log" => v.log10(),
                "ln" => v.ln(),
                "abs" => v.abs(),
                _ => (v + 0.5).floor(),
            });
        }
        match c {
            b'(' => {
                self.i += 1;
                let v = self.add()?;
                self.close(v)
            }
            b'-' => {
                self.i += 1;
                Some(-self.pow()?)
            }
            _ => None,
        }
    }
    fn unary(&mut self) -> Option<f64> {
        let v = self.num()?;
        if self.peek() == b'%' {
            self.i += 1;
            return Some(v / 100.0);
        }
        Some(v)
    }
    fn pow(&mut self) -> Option<f64> {
        let v = self.unary()?;
        if self.peek() == b'^' {
            self.i += 1;
            return Some(v.powf(self.pow()?));
        }
        Some(v)
    }
    fn mul(&mut self) -> Option<f64> {
        let mut v = self.pow()?;
        loop {
            match self.peek() {
                b'*' => {
                    self.i += 1;
                    v *= self.pow()?
                }
                b'/' => {
                    self.i += 1;
                    v /= self.pow()?
                }
                _ => return Some(v),
            }
        }
    }
    fn add(&mut self) -> Option<f64> {
        let mut v = self.mul()?;
        loop {
            match self.peek() {
                b'+' => {
                    self.i += 1;
                    v += self.mul()?
                }
                b'-' => {
                    self.i += 1;
                    v -= self.mul()?
                }
                _ => return Some(v),
            }
        }
    }
}
/// + - * / ^ % ( ) and functions; `None` when it isn't math
pub fn calc(e: &str) -> Option<f64> {
    if e.len() > 200 {
        return None;
    }
    let s = e.replace(',', ".").replace('×', "*").replace('÷', "/").to_lowercase();
    if !s.contains(['+', '-', '*', '/', '^', '%', '(']) || !s.contains(|c: char| c.is_ascii_digit()) && !s.contains("pi") {
        return None;
    }
    let mut p = P { s: s.as_bytes(), i: 0 };
    let v = p.add()?;
    (p.peek() == 0 && p.i >= p.s.len() && v.is_finite() && s.trim().parse::<f64>().is_err()).then_some(v)
}
fn round(v: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    let r = (v * k).round() / k;
    if r.is_finite() { r } else { v }
}
pub fn show(v: f64) -> String {
    if v.abs() >= 1e15 || (v.abs() < 1e-6 && v != 0.0) {
        return format!("{v:.6e}").replace('e', "e+").replace("e+-", "e-");
    }
    format!("{}", round(v, 10) + 0.0)
}

const UNITS: [&[(&str, f64)]; 6] = [
    &[("mm", 0.001), ("cm", 0.01), ("m", 1.0), ("km", 1000.0), ("in", 0.0254), ("inches", 0.0254), ("ft", 0.3048), ("feet", 0.3048), ("yd", 0.9144), ("mi", 1609.344), ("miles", 1609.344)],
    &[("mg", 1e-6), ("g", 0.001), ("kg", 1.0), ("t", 1000.0), ("oz", 0.0283495), ("lb", 0.453592), ("lbs", 0.453592), ("pounds", 0.453592)],
    &[("b", 1.0), ("kb", 1024.0), ("mb", 1048576.0), ("gb", 1073741824.0), ("tb", 1099511627776.0)],
    &[("ml", 0.001), ("cl", 0.01), ("l", 1.0), ("gal", 3.78541), ("gallons", 3.78541)],
    &[("km/h", 1.0), ("kmh", 1.0), ("mph", 1.609344), ("m/s", 3.6), ("knots", 1.852)],
    &[("s", 1.0), ("sec", 1.0), ("min", 60.0), ("h", 3600.0), ("hours", 3600.0), ("days", 86400.0)],
];
#[derive(Debug, PartialEq)]
pub enum Conv {
    Text(String),
    /// an amount of money, from a currency to another
    Money(f64, String, String),
}
/// "10 km to mi", "70 kg to lb", "30 c to f", "5 gb to mb", "10 usd to eur"
pub fn convert(q: &str) -> Option<Conv> {
    let q = q.trim().to_lowercase().replacen(',', ".", 1);
    let n = q.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))?;
    let v: f64 = q[..n].parse().ok()?;
    let w: Vec<&str> = q[n..].split_whitespace().collect();
    let [from, "in" | "to" | "a" | "->", to] = w[..] else { return None };
    let temp = |u: &str| match u {
        "c" | "°c" | "celsius" => Some('C'),
        "f" | "°f" | "fahrenheit" => Some('F'),
        "k" | "kelvin" => Some('K'),
        _ => None,
    };
    if let (Some(a), Some(b)) = (temp(from), temp(to)) {
        let c = match a {
            'C' => v,
            'F' => (v - 32.0) * 5.0 / 9.0,
            _ => v - 273.15,
        };
        let r = match b {
            'C' => c,
            'F' => c * 9.0 / 5.0 + 32.0,
            _ => c + 273.15,
        };
        return Some(Conv::Text(format!("{} °{b}", show(round(r, 2)))));
    }
    for t in UNITS {
        let k = |u: &str| t.iter().find(|x| x.0 == u).map(|x| x.1);
        if let (Some(a), Some(b)) = (k(from), k(to)) {
            let r = v * a / b;
            let r: f64 = format!("{r:.7e}").parse().unwrap_or(r); // eight figures
            return Some(Conv::Text(format!("{} {to}", show(r))));
        }
    }
    let money = |s: &str| s.len() == 3 && s.bytes().all(|b| b.is_ascii_lowercase());
    (money(from) && money(to)).then(|| Conv::Money(v, from.to_uppercase(), to.to_uppercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn math() {
        let c = |s| calc(s).map(show);
        assert_eq!(c("2*48"), Some("96".into()));
        assert_eq!(c("0.1+0.2"), Some("0.3".into()));
        assert_eq!(c("2 + 3 * (4 - 1)^2"), Some("29".into()));
        assert_eq!(c("-2^2"), Some("-4".into()));
        assert_eq!(c("sqrt(16) + sin(90)"), Some("5".into()));
        assert_eq!(c("50% * 80"), Some("40".into()));
        assert_eq!(c("10^20"), Some("1.000000e+20".into()));
        for no in ["2024", "steam", "c++", "7-zip", "1/0", "(2", "-5", "", "a-b"] {
            assert_eq!(c(no), None, "{no}");
        }
    }
    #[test]
    fn conversions() {
        let t = |s| match convert(s) {
            Some(Conv::Text(t)) => t,
            x => format!("{x:?}"),
        };
        assert_eq!(t("10 km to mi"), "6.2137119 mi");
        assert_eq!(t("30c in f"), "86 °F");
        assert_eq!(t("5 gb to mb"), "5120 mb");
        assert_eq!(convert("10 usd to eur"), Some(Conv::Money(10.0, "USD".into(), "EUR".into())));
        assert_eq!(convert("how to win"), None);
    }
}
