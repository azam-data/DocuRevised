//! Decimal rounding the way Excel does it: work from the 15 significant digits
//! of the value, then round half away from zero.

/// A non-negative number as up to 15 significant digits: 0.d1d2d3… × 10^(exp+1).
pub struct Decimal {
    digits: Vec<u8>,
    exp: i32,
}

impl Decimal {
    pub fn from_f64(v: f64) -> Self {
        if v == 0.0 {
            return Self { digits: vec![0], exp: 0 };
        }
        let s = format!("{:.14e}", v);
        let (m, e) = s.split_once('e').expect("exponent form");
        let digits = m.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
        Self { digits, exp: e.parse().expect("exponent") }
    }

    /// Power of ten of the first digit: 1234 has 3, 0.05 has -2.
    pub fn exp10(&self) -> i32 {
        self.exp
    }

    /// Integer and fraction digits with `places` decimals, rounded half away from zero.
    pub fn fixed(&self, places: usize) -> (String, String) {
        // Digit positions: index i has weight 10^(exp - i). Keep weights >= 10^-places.
        let keep = self.exp + places as i32 + 1; // digits to keep
        let mut d: Vec<u8> = Vec::new();
        let mut lead = 0i32; // zeros to put before the digits
        if keep < 0 {
            d.push(0);
            lead = 0;
            return self.finish(vec![0], places, 0, lead);
        }
        let keep = keep as usize;
        let mut carry = 0;
        if keep < self.digits.len() {
            carry = (self.digits[keep] >= 5) as u8;
            d.extend_from_slice(&self.digits[..keep]);
        } else {
            d.extend_from_slice(&self.digits);
            d.resize(keep, 0);
        }
        let mut i = d.len();
        while carry > 0 && i > 0 {
            i -= 1;
            if d[i] == 9 {
                d[i] = 0;
            } else {
                d[i] += 1;
                carry = 0;
            }
        }
        let mut exp = self.exp;
        if carry > 0 {
            d.insert(0, 1);
            exp += 1;
        }
        self.finish(d, places, exp, lead)
    }

    fn finish(&self, d: Vec<u8>, places: usize, exp: i32, _lead: i32) -> (String, String) {
        // The value is d × 10^(exp - len + 1). Lay it out around the decimal point.
        let text: String = d.iter().map(|x| (b'0' + x) as char).collect();
        let point = exp + 1; // digits before the point
        let (int, frac) = if point <= 0 {
            ("0".to_string(), format!("{}{}", "0".repeat((-point) as usize), text))
        } else if point as usize >= text.len() {
            (format!("{}{}", text, "0".repeat(point as usize - text.len())), String::new())
        } else {
            (text[..point as usize].to_string(), text[point as usize..].to_string())
        };
        let mut frac = frac;
        frac.truncate(places);
        while frac.len() < places {
            frac.push('0');
        }
        let int = int.trim_start_matches('0');
        (if int.is_empty() { "0".into() } else { int.into() }, frac)
    }

    /// Round to `n` significant digits.
    pub fn round_sig(&self, n: usize) -> Self {
        let mut d: Vec<u8> = self.digits[..n.min(self.digits.len())].to_vec();
        let mut carry = self.digits.get(n).is_some_and(|x| *x >= 5) as u8;
        let mut i = d.len();
        while carry > 0 && i > 0 {
            i -= 1;
            if d[i] == 9 {
                d[i] = 0;
            } else {
                d[i] += 1;
                carry = 0;
            }
        }
        let mut exp = self.exp;
        if carry > 0 {
            d.insert(0, 1);
            d.pop();
            exp += 1;
        }
        Self { digits: d, exp }
    }

    /// `1.2346` from the digits, trailing zeros dropped.
    pub fn mantissa_text(&self) -> String {
        let mut s = String::new();
        s.push((b'0' + self.digits[0]) as char);
        let rest: String = self.digits[1..].iter().map(|x| (b'0' + x) as char).collect();
        let rest = rest.trim_end_matches('0');
        if !rest.is_empty() {
            s.push('.');
            s.push_str(rest);
        }
        s
    }
}

/// Group integer digits: `size` 3 is 1,234,567; 2 is lakh/crore, 12,34,567.
pub fn group(int: &str, size: u8) -> String {
    let b: Vec<char> = int.chars().collect();
    let n = b.len();
    let mut out = String::new();
    for (i, c) in b.iter().enumerate() {
        let from_end = n - i; // 1 for the last digit
        if i > 0 && c.is_ascii_alphanumeric() && b[i - 1].is_ascii_alphanumeric() {
            let boundary = if size == 2 { from_end == 3 || (from_end > 3 && (from_end - 3).is_multiple_of(2)) } else { from_end.is_multiple_of(3) };
            if boundary {
                out.push(',');
            }
        }
        out.push(*c);
    }
    out
}
