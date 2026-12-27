//! Large covers from Apple's catalogue, for players that only give a small one. Title and artist go to Apple, so it only
//! happens when it has been turned on in the settings
use crate::online::{bytes, enc, json};
use serde_json::Value;

/// None unless both the title and the artist are really the same. Err: the web didn't answer
pub fn find(title: &str, artist: &str, dur: f64) -> Result<Option<Vec<u8>>, String> {
    // the American catalogue is the largest; some songs are only in the one of the country
    let (all, own) = (songs(title, artist), country());
    let asks = all.iter().map(|x| (x, "US")).chain(all.iter().map(|x| (x, own.as_str())).filter(|x| x.1.len() == 2 && x.1 != "US"));
    for ((by, name), land) in asks {
        let j = json(&format!("https://itunes.apple.com/search?media=music&entity=song&limit=25&country={land}&term={}", enc(&format!("{by} {name}"))))?;
        let all = j["results"].as_array().cloned().unwrap_or_default();
        let fits = |x: &&Value| {
            let s = |k: &str| x[k].as_str().unwrap_or("");
            same((by, name), (s("artistName"), s("trackName")))
        };
        let far = |x: &&Value| (x["trackTimeMillis"].as_f64().unwrap_or(0.0) / 1000.0 - dur).abs() as i64;
        if let Some(u) = all.iter().filter(fits).min_by_key(far).and_then(|x| x["artworkUrl100"].as_str()) {
            let apple = u.strip_prefix("https://").and_then(|r| r.split('/').next()).is_some_and(|h| h.ends_with(".mzstatic.com"));
            return if apple { bytes(&u.replace("100x100bb", "800x800bb")).map(Some) } else { Ok(None) };
        }
    }
    Ok(None)
}
/// the two letters of the country set in Windows
fn country() -> String {
    let mut b = [0u16; 16];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultGeoName(&mut b) };
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]).chars().filter(|c| c.is_ascii_alphabetic()).collect()
}
/// small letters and digits only, one space between words; what is in brackets and the words of video sites go
fn bare(s: &str) -> String {
    let (mut o, mut deep) = (String::new(), 0);
    for c in s.to_lowercase().chars() {
        match c {
            '(' | '[' => deep += 1,
            ')' | ']' => deep = (deep - 1).max(0),
            _ if deep > 0 => {}
            '\'' | '\u{2019}' => {}
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => o.push('a'),
            'è' | 'é' | 'ê' | 'ë' => o.push('e'),
            'ì' | 'í' | 'î' | 'ï' => o.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => o.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => o.push('u'),
            'ñ' => o.push('n'),
            'ç' => o.push('c'),
            _ if c.is_alphanumeric() || c == '*' => o.push(c),
            _ => o.push(' '),
        }
    }
    let words = o.split_whitespace().take_while(|w| !matches!(*w, "feat" | "ft" | "featuring"));
    words.filter(|w| !matches!(*w, "official" | "video" | "audio" | "lyrics" | "visualizer")).collect::<Vec<_>>().join(" ")
}
/// who and what it may be: a video is often "Artist - Title", put up by whoever
fn songs(title: &str, artist: &str) -> Vec<(String, String)> {
    let a = artist.trim();
    let a = a.strip_suffix(" - Topic").or(a.strip_suffix("VEVO")).unwrap_or(a);
    let mut v = Vec::new();
    if let Some((by, name)) = [" - ", " \u{2013} ", " \u{2014} "].iter().find_map(|s| title.split_once(s)) {
        v.push((bare(by), bare(name)));
    }
    v.push((bare(a), bare(title)));
    v.retain(|(a, t)| !a.is_empty() && !t.is_empty());
    v
}
fn same(want: (&str, &str), got: (&str, &str)) -> bool {
    let tight = |s: &str| s.replace(' ', "");
    let who = tight(want.0);
    // one of those who made it is enough
    let one = got.0.split(['&', ',']).map(|p| tight(&bare(p))).any(|p| p == who || (p.chars().count() > 3 && who.contains(&p)) || (who.chars().count() > 3 && p.contains(&who)));
    // Apple writes f**k: a star stands for any letter
    let (x, y): (Vec<char>, Vec<char>) = (tight(&bare(got.1)).chars().collect(), tight(want.1).chars().collect());
    one && x.len() == y.len() && x.iter().zip(&y).all(|(a, b)| a == b || *a == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_same_song() {
        let ok = |t: &str, a: &str, got: (&str, &str)| songs(t, a).iter().any(|(b, n)| same((b, n), got));
        assert!(ok("STRIP CLVB", "Resentvul - Topic", ("Resentvul", "STRIP CLVB")));
        assert!(ok("Future - Fukk A Interview (Official Music Video)", "FutureVEVO", ("Future", "F**k A Interview")));
        assert!(ok("IMIS! x DeeKay - PASS OUT", "Somebody", ("IMIS! & DeeKay", "PASS OUT")));
        assert!(ok("Déjà Vu (feat. JAY-Z)", "Beyoncé", ("Beyoncé", "Déjà Vu (feat. JAY-Z)")));
        assert!(!ok("STRIP CLVB", "Resentvul - Topic", ("Somebody Else", "STRIP CLVB")));
        assert!(!ok("STRIP CLVB", "Resentvul - Topic", ("Resentvul", "Another One")));
        assert!(!ok("How to fix a tap", "Home Channel", ("Home", "Tap")));
    }
}
