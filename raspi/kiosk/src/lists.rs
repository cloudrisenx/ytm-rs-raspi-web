//! Sorting and finding within a list, as songTools in the web page's app.js.

use crate::Cell;

/// What a list's order is chosen from, and remembered by. Albums have none.
pub struct Tools {
    pub key: String,
    /// The name of the list's own order, and whether that starts with the newest.
    pub own: &'static str,
    pub newest: bool,
    /// Cards are only ordered by name; songs by more, can be found in and picked.
    pub cards: bool,
}

impl Tools {
    pub fn choices(&self) -> Vec<(&'static str, &'static str)> {
        let mut all = vec![("", self.own)];
        if self.cards {
            all.extend([("title", "A–Z"), ("za", "Z–A")]);
            return all;
        }
        if self.newest {
            all.push(("reversed", "Oldest first"));
        }
        all.extend([("title", "Title"), ("artist", "Artist"), ("album", "Album"), ("duration", "Duration")]);
        all
    }
}

/// Without case and accents, for comparing.
// shortcut: the accented Latin letters only; a Unicode table when other scripts' marks matter.
pub fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
            'ì'..='ï' | 'ī' | 'į' => 'i',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
            'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
            'ý' | 'ÿ' => 'y',
            'š' | 'ś' | 'ş' => 's',
            'ž' | 'ź' | 'ż' => 'z',
            c => c,
        })
        .collect()
}

/// The places of `songs` in the order `sort`. Those without an artist, album or length go last;
/// those alike keep the list's own order.
pub fn order(songs: &[Cell], sort: &str) -> Vec<usize> {
    let mut all: Vec<usize> = (0..songs.len()).collect();
    match sort {
        "" => {}
        "reversed" => all.reverse(),
        "duration" => all.sort_by_key(|&i| {
            let time = &songs[i].time;
            if time.trim().is_empty() { u64::MAX } else { time.split(':').fold(0, |sum, part| sum * 60 + part.parse::<u64>().unwrap_or(0)) }
        }),
        sort => all.sort_by_cached_key(|&i| {
            let song = &songs[i];
            let by = match sort {
                "artist" => song.artists.trim(),
                "album" => song.album.trim(),
                _ => "",
            };
            (sort != "title" && by.is_empty(), fold(by), fold(&song.title))
        }),
    }
    all
}

/// Those of them that have every word of `find`.
pub fn shown(songs: &[Cell], sort: &str, find: &str) -> Vec<usize> {
    let words = fold(find);
    let mut all = order(songs, sort);
    if !words.trim().is_empty() {
        all.retain(|&i| {
            let s = &songs[i];
            let text = fold(&format!("{} {} {}", s.title, s.artists, s.album));
            words.split_whitespace().all(|word| text.contains(word))
        });
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_sorted_and_searched() {
        let song = |title: &str, artists: &str, time: &str| Cell { title: title.into(), artists: artists.into(), time: time.into(), ..Default::default() };
        let all = [song("Éclair", "Zed", "3:00"), song("abba", "", "1:00:00"), song("Dune", "amy", "")];
        assert_eq!(order(&all, ""), [0, 1, 2]);
        assert_eq!(order(&all, "reversed"), [2, 1, 0]);
        assert_eq!(order(&all, "title"), [1, 2, 0]);
        assert_eq!(order(&all, "artist"), [2, 0, 1]);
        assert_eq!(order(&all, "duration"), [0, 1, 2]);
        assert_eq!(shown(&all, "title", "ecl ZED"), [0]);
        assert_eq!(shown(&all, "", "nothing"), Vec::<usize>::new());
    }
}
