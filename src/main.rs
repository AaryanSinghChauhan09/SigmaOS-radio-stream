#![forbid(unsafe_code)]
//! SigmaOS-radio-stream CLI — internet radio station directory + player state.
//!
//! Commands: list, search, genre, add, remove, fav, play, stop, now,
//!           meta <file>, volume.
//!
//! Station DB persists at $XDG_DATA_HOME/sigmaos/radio.json (default
//! ~/.local/share/sigmaos/radio.json). `meta` parses an ICY metadata block
//! captured from a stream (StreamTitle='Artist - Title';).

use sigmaos_radio_stream::{NowPlaying, RadioStreamer};
use std::path::PathBuf;
use std::process::exit;

fn db_path() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("sigmaos/radio.json");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local/share/sigmaos/radio.json");
    }
    PathBuf::from("/tmp/sigmaos-radio.json")
}

fn usage() -> ! {
    eprintln!("Usage: sigmaos-radio <command> [args]");
    eprintln!("Commands:");
    eprintln!("  list [--fav]           List stations (optionally favorites only)");
    eprintln!("  genre <name>           Stations in a genre");
    eprintln!("  search <query>         Search title/genre/country");
    eprintln!("  add <title> <url> [genre]");
    eprintln!("  remove <title>");
    eprintln!("  fav <title>            Toggle favorite");
    eprintln!("  play <title>           Set now-playing stream");
    eprintln!("  stop                   Stop playback");
    eprintln!("  now                    Show now-playing metadata");
    eprintln!("  meta <file>            Parse ICY metadata from file/stdin (-)");
    eprintln!("  volume <0-100>");
    exit(2);
}

fn print_station(s: &sigmaos_radio_stream::RadioStation) {
    println!(
        "{}{}  {}  [{}{}]",
        if s.favorite { "* " } else { "  " },
        s.title,
        s.stream_url,
        s.genre,
        if s.bitrate_kbps > 0 {
            format!(", {}kbps", s.bitrate_kbps)
        } else {
            String::new()
        }
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }
    let path = db_path();
    let mut radio = RadioStreamer::load(&path).unwrap_or_else(|e| {
        eprintln!("sigmaos-radio: {e}");
        exit(1);
    });
    let mut dirty = false;

    match args[0].as_str() {
        "list" => {
            let fav_only = args.iter().any(|a| a == "--fav");
            let stations: Vec<_> = if fav_only {
                radio.favorites()
            } else {
                radio.stations().iter().collect()
            };
            if stations.is_empty() {
                println!("(no stations — use `add`)");
            }
            for s in stations {
                print_station(s);
            }
        }
        "genre" => {
            let g = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            for s in radio.by_genre(g) {
                print_station(s);
            }
        }
        "search" => {
            let q = args.iter().skip(1).cloned().collect::<Vec<_>>().join(" ");
            if q.is_empty() {
                usage();
            }
            for s in radio.search(&q) {
                print_station(s);
            }
        }
        "add" => {
            let title = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let url = args.get(2).map(String::as_str).unwrap_or_else(|| usage());
            let genre = args.get(3).map(String::as_str).unwrap_or("");
            radio.add_station(title, url, genre);
            dirty = true;
            println!("added {title}");
        }
        "remove" => {
            let title = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            if radio.remove(title) {
                dirty = true;
                println!("removed {title}");
            } else {
                eprintln!("sigmaos-radio: no station {title:?}");
                exit(1);
            }
        }
        "fav" => {
            let title = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            match radio.toggle_favorite(title) {
                true => {
                    dirty = true;
                    println!("favorited {title}");
                }
                false => {
                    eprintln!("sigmaos-radio: no station {title:?}");
                    exit(1);
                }
            }
        }
        "play" => {
            let title = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            if radio.play(title) {
                let url = radio
                    .stations()
                    .iter()
                    .find(|s| s.title == title)
                    .map(|s| s.stream_url.clone())
                    .unwrap_or_default();
                println!("now playing: {title}\n  {url}");
            } else {
                eprintln!("sigmaos-radio: no station {title:?}");
                exit(1);
            }
        }
        "stop" => {
            radio.stop();
            println!("stopped");
        }
        "now" => match radio.now_playing() {
            Some(np) => println!("{}", np.display()),
            None => println!("(no metadata)"),
        },
        "meta" => {
            let src = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let block = if src == "-" {
                use std::io::Read;
                let mut b = String::new();
                std::io::stdin().read_to_string(&mut b).unwrap_or(0);
                b
            } else {
                std::fs::read_to_string(src).unwrap_or_else(|e| {
                    eprintln!("sigmaos-radio: cannot read {src}: {e}");
                    exit(1);
                })
            };
            match NowPlaying::parse_icy_meta(&block) {
                Some(np) => println!("{}", np.display()),
                None => {
                    println!("(no StreamTitle in block)");
                }
            }
        }
        "volume" => {
            let v: u8 = args
                .get(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| usage());
            radio.set_volume(v);
            println!("volume {}", radio.volume());
        }
        _ => usage(),
    }

    if dirty {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = radio.save(&path) {
            eprintln!("sigmaos-radio: failed to save {}: {e}", path.display());
            exit(1);
        }
    }
}
