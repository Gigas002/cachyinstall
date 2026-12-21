use super::*;

const SI: &str = "Repository      : cachyos-extra-v3
Name            : mpv
Version         : 1:0.42.0-3.1
Description     : a free, open source, and cross-platform media player
Depends On      : alsa-lib  curl  ffmpeg
Optional Deps   : yt-dlp: for video-sharing websites playback
                  mpv-mpris: media keys
Installed Size  : 8.31 MiB

Repository      : core
Name            : which
Version         : 2.23-1
Description     : A utility to show the full path of commands
Depends On      : glibc
Optional Deps   : None
Installed Size  : 32.00 KiB
";

#[test]
fn pacman_si_blocks() {
    let v = parse_si(SI);
    assert_eq!(v.len(), 2);
    assert_eq!(v[0].name, "mpv");
    assert_eq!(v[0].repo, "cachyos-extra-v3");
    assert_eq!(v[0].depends, ["alsa-lib", "curl", "ffmpeg"]);
    assert_eq!(
        v[0].optional,
        [
            "yt-dlp: for video-sharing websites playback",
            "mpv-mpris: media keys"
        ]
    );
    assert_eq!(v[0].size, "8.31 MiB");
    assert!(v[1].optional.is_empty());
    let lines = v[1].lines().join("\n");
    assert!(
        lines.contains("which 2.23-1 (core)") && lines.contains("optional: none"),
        "{lines}"
    );
}

#[test]
fn pacman_ss_results() {
    let text = "cachyos-extra-v3/mpv 1:0.42.0-3.1 [installed]
    a free, open source, and cross-platform media player
extra/mpv 1:0.42.0-3
    a free, open source, and cross-platform media player
cachyos/mpv-git 0.42.0_239-1
    Git Version
";
    let v = parse_ss(text);
    assert_eq!(v.len(), 2);
    assert_eq!(v[0].name, "mpv");
    assert_eq!(v[0].version, "1:0.42.0-3.1");
    assert_eq!(v[1].description, "Git Version");
    assert!(!v[0].aur);
}

#[test]
fn aur_replies() {
    let json = r#"{"resultcount":2,"results":[
        {"Name":"a","Version":"1","Description":null,"Popularity":0.1},
        {"Name":"b","Version":"2","Description":"B","Popularity":5.0,
         "Depends":["x"],"MakeDepends":["cargo"],"OptDepends":["y: why"]}
    ],"type":"search","version":5}"#;
    let s = parse_aur_search(json).unwrap();
    assert_eq!(s[0].name, "b", "most popular first");
    assert!(s.iter().all(|f| f.aur));
    let i = parse_aur_info(json).unwrap();
    assert_eq!(i[1].make_depends, ["cargo"]);
    assert!(i[1].lines().join("\n").contains("builds with:\n    cargo"));
    let e = parse_aur_search(r#"{"error":"Too many package results.","results":[]}"#)
        .unwrap_err()
        .to_string();
    assert!(e.contains("Too many package results"), "{e}");
    assert!(parse_aur_search("not json").is_err());
}

#[test]
fn url_encoding() {
    assert_eq!(url_encode("a b+c/é"), "a%20b%2Bc%2F%C3%A9");
    assert_eq!(url_encode("lib32-mesa_1.0~x"), "lib32-mesa_1.0~x");
}
