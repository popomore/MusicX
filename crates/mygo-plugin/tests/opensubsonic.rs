//! Install the actual source package and exercise its public Rust/HTTP boundaries.
use md5::{Digest, Md5};
use musicx_core::protocol::*;
use musicx_mygo_plugin::{MYGO, assets, music_sources, mygo};
use musicx_plugin::{DataSource, PluginSource};
use serde_json::{Value, json};
use sha2::Sha256;
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use url::Url;

const USER: &str = "fixture user";
const PASSWORD: &str = "páss +word";
const API_KEY: &str = "fixture-key&with=reserved+characters";

fn source_package() -> PathBuf {
    let package = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/opensubsonic");
    let upstream: Value =
        serde_json::from_slice(&fs::read(package.join("UPSTREAM.json")).unwrap()).unwrap();
    assert_eq!(
        upstream["repository"],
        "https://github.com/popomore/mygo-music-opensubsonic"
    );
    let commit = upstream["commit"].as_str().unwrap();
    assert!(commit.len() == 40 && commit.bytes().all(|c| c.is_ascii_hexdigit()));
    for name in [
        "plugin.json",
        "index.js",
        "locales/en.json",
        "locales/zh-CN.json",
        "LICENSE",
    ] {
        let hash = format!(
            "{:x}",
            Sha256::digest(fs::read(package.join(name)).unwrap())
        );
        assert_eq!(
            upstream["files"][name], hash,
            "changed upstream file: {name}"
        );
    }
    package
}

struct Server {
    base: String,
    legacy: Arc<AtomicBool>,
    discovery_error: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<Url>>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

fn song(index: usize) -> Value {
    json!({"id":format!("song:{index}/曲"),"title":format!("Song {index}"),
        "artist":"Fixture artist","artistId":"artist:one","album":"Fixture album",
        "albumId":"album:one","duration":42.25,"coverArt":"cover:one/{size}/图",
        "suffix":"wav","bitRate":1411,"samplingRate":44100,"bitDepth":16,
        "replayGain":{"trackGain":-4.5,"trackPeak":0.9}})
}
fn album(index: usize) -> Value {
    json!({"id":format!("album:{index}"),"name":format!("Album {index}"),
        "artist":"Fixture artist","artistId":"artist:one","songCount":2,
        "coverArt":"cover:one/{size}/图"})
}
fn scoped(server: &str, id: &str) -> String {
    format!("os:{}", json!([server, id]))
}
fn wav() -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend(40u32.to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(44100u32.to_le_bytes());
    bytes.extend(88200u32.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(4u32.to_le_bytes());
    bytes.extend([0u8; 4]);
    bytes
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}/music", listener.local_addr().unwrap());
        let legacy = Arc::new(AtomicBool::new(false));
        let discovery_error = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (legacy_worker, requests_worker, stop_worker) =
            (legacy.clone(), requests.clone(), stop.clone());
        let discovery_error_worker = discovery_error.clone();
        let worker = std::thread::spawn(move || {
            while !stop_worker.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((socket, _)) => Self::serve(
                        socket,
                        &legacy_worker,
                        &discovery_error_worker,
                        &requests_worker,
                    ),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2))
                    }
                    Err(e) => panic!("fixture listener: {e}"),
                }
            }
        });
        Self {
            base,
            legacy,
            discovery_error,
            requests,
            stop,
            worker: Some(worker),
        }
    }

    fn serve(
        mut socket: TcpStream,
        legacy: &AtomicBool,
        discovery_error: &AtomicUsize,
        requests: &Mutex<Vec<Url>>,
    ) {
        socket.set_nonblocking(false).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut bytes = Vec::new();
        while !bytes.windows(4).any(|w| w == b"\r\n\r\n") {
            let mut buffer = [0; 4096];
            let count = socket.read(&mut buffer).unwrap();
            assert!(count > 0 && bytes.len() < 65536);
            bytes.extend_from_slice(&buffer[..count]);
        }
        let headers = String::from_utf8(bytes).unwrap();
        let path = headers.split_whitespace().nth(1).unwrap();
        let url = Url::parse(&format!("http://fixture{path}")).unwrap();
        let query: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
        requests.lock().unwrap().push(url.clone());
        let endpoint = url
            .path()
            .strip_prefix("/music/rest/")
            .unwrap()
            .strip_suffix(".view")
            .unwrap();
        assert_eq!(query.get("v").map(String::as_str), Some("1.14.0"));
        assert_eq!(query.get("c").map(String::as_str), Some("MusicX"));
        let success = |body: Value| {
            let mut envelope = json!({"status":"ok","version":"1.16.1","openSubsonic":true});
            envelope
                .as_object_mut()
                .unwrap()
                .extend(body.as_object().unwrap().clone());
            json!({"subsonic-response":envelope})
                .to_string()
                .into_bytes()
        };
        let error = |code| {
            json!({"subsonic-response":{"status":"failed","version":"1.16.1",
            "error":{"code":code,"message":format!("echo {PASSWORD} {API_KEY}")}}})
            .to_string()
            .into_bytes()
        };
        let mut status = "200 OK";
        let mut extra = String::new();
        let body = if endpoint == "getOpenSubsonicExtensions" {
            assert!(
                !query.contains_key("u")
                    && !query.contains_key("apiKey")
                    && !query.contains_key("p")
            );
            let code = discovery_error.load(Ordering::Acquire);
            if matches!(code, 401 | 403) {
                status = if code == 401 {
                    "401 Unauthorized"
                } else {
                    "403 Forbidden"
                };
                Vec::new()
            } else if code > 0 {
                error(code)
            } else if legacy.load(Ordering::Acquire) {
                status = "404 Not Found";
                b"legacy server".to_vec()
            } else {
                success(json!({"openSubsonicExtensions":[
                    {"name":"apiKeyAuthentication","versions":[1]},
                    {"name":"songLyrics","versions":[1]}]}))
            }
        } else {
            let authenticated = if let Some(key) = query.get("apiKey") {
                assert!(
                    !query.contains_key("u")
                        && !query.contains_key("t")
                        && !query.contains_key("p")
                );
                key == API_KEY
            } else if query.get("u").map(String::as_str) != Some(USER) {
                false
            } else if let Some(password) = query.get("p") {
                assert!(!query.contains_key("t"));
                password == &format!("enc:{}", hex::encode(PASSWORD.as_bytes()))
            } else {
                let salt = &query["s"];
                assert!(salt.len() >= 6);
                query.get("t") == Some(&hex::encode(Md5::digest(format!("{PASSWORD}{salt}"))))
            };
            if !authenticated {
                error(40)
            } else {
                match endpoint {
                    "ping" => success(json!({})),
                    "search3" => {
                        if query["query"] == "malformed" {
                            b"not json".to_vec()
                        } else {
                            let field = ["song", "album", "artist"]
                                .into_iter()
                                .find(|field| {
                                    query
                                        .get(&format!("{field}Count"))
                                        .is_some_and(|n| n != "0")
                                })
                                .unwrap();
                            assert_eq!(query[&format!("{field}Count")], "51");
                            let offset: usize = query[&format!("{field}Offset")].parse().unwrap();
                            let mut items: Vec<_> = (offset..51).map(|i| match field {
                                "song" => song(i), "album" => album(i),
                                _ => json!({"id":format!("artist:{i}"),"name":format!("Artist {i}")}),
                            }).collect();
                            if query["query"] == "oversized" {
                                let valid = items[0].clone();
                                let mut ascii = valid.clone();
                                ascii["id"] = json!("x".repeat(480));
                                let mut unicode = valid.clone();
                                unicode["id"] = json!("曲".repeat(180));
                                items = vec![ascii, unicode, valid];
                            }
                            success(json!({"searchResult3":{field:items}}))
                        }
                    }
                    "getAlbumList2" => {
                        assert_eq!(query["size"], "51");
                        let offset: usize = query["offset"].parse().unwrap();
                        success(
                            json!({"albumList2":{"album":(offset..51).map(album).collect::<Vec<_>>()}}),
                        )
                    }
                    "getArtists" => success(
                        json!({"artists":{"index":[{"name":"A","artist":(0..51).map(|i|json!({"id":format!("artist:{i}"),"name":format!("Artist {i}")})).collect::<Vec<_>>()}]}}),
                    ),
                    "getAlbum" => success(
                        json!({"album":{"id":query["id"],"name":"Fixture album","song":[song(0),song(1)]}}),
                    ),
                    "getArtist" => success(
                        json!({"artist":{"id":query["id"],"name":"Fixture artist","album":[album(0)]}}),
                    ),
                    "getPlaylists" => success(
                        json!({"playlists":{"playlist":[{"id":"list:one","name":"My list","songCount":2,"coverArt":"cover:one/{size}/图"}]}}),
                    ),
                    "getPlaylist" if query["id"] == "denied" => error(50),
                    "getPlaylist" => {
                        let mut playlist = json!({"id":query["id"],"name":"My list","songCount":2,"entry":[song(0),song(1)]});
                        match query["id"].as_str() {
                            "incomplete" => playlist["songCount"] = json!(3),
                            "missing-count" => {
                                playlist.as_object_mut().unwrap().remove("songCount");
                            }
                            "invalid-count" => playlist["songCount"] = json!("invalid"),
                            "null-count" => playlist["songCount"] = Value::Null,
                            "negative-count" => playlist["songCount"] = json!(-1),
                            "fractional-count" => playlist["songCount"] = json!(2.5),
                            "oversized-entry" => {
                                playlist["entry"][1]["id"] = json!("曲".repeat(180))
                            }
                            "empty" => {
                                playlist["songCount"] = json!(0);
                                playlist.as_object_mut().unwrap().remove("entry");
                            }
                            _ => {}
                        }
                        success(json!({"playlist":playlist}))
                    }
                    "getStarred2" => {
                        success(json!({"starred2":{"song":(0..51).map(song).collect::<Vec<_>>()}}))
                    }
                    "getSong" => success(json!({"song":song(0)})),
                    "getLyricsBySongId" => success(
                        json!({"lyricsList":{"structuredLyrics":[{"synced":true,"offset":100,"line":[{"start":2000,"value":"First line"},{"start":4000,"value":"第二行"}]}]}}),
                    ),
                    "getLyrics" => success(json!({"lyrics":{"value":"[00:01.00]Legacy lyrics"}})),
                    "getCoverArt" => {
                        assert_eq!(query["id"], "cover:one/{size}/图");
                        extra = "Content-Type: image/png\r\n".into();
                        b"fixture-image".to_vec()
                    }
                    "stream" => {
                        let bytes = wav();
                        if headers
                            .to_ascii_lowercase()
                            .contains("range: bytes=0-3\r\n")
                        {
                            status = "206 Partial Content";
                            extra = format!(
                                "Content-Type: audio/wav\r\nContent-Range: bytes 0-3/{}\r\nAccept-Ranges: bytes\r\n",
                                bytes.len()
                            );
                            bytes[..4].to_vec()
                        } else {
                            extra = "Content-Type: audio/wav\r\nAccept-Ranges: bytes\r\n".into();
                            bytes
                        }
                    }
                    _ => panic!("unexpected fixture endpoint: {endpoint}"),
                }
            }
        };
        write!(
            socket,
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
            body.len()
        )
        .unwrap();
        socket.write_all(&body).unwrap();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let result = self.worker.take().unwrap().join();
        if !std::thread::panicking() {
            result.unwrap();
        }
    }
}

#[test]
fn opensubsonic_package_connects_browses_imports_and_streams() {
    if std::env::var_os("MUSICX_OPENSUBSONIC_CHILD").is_none() {
        let root = std::env::temp_dir().join(format!("musicx-opensubsonic-{}", std::process::id()));
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "opensubsonic_package_connects_browses_imports_and_streams",
                "--nocapture",
            ])
            .env("MUSICX_OPENSUBSONIC_CHILD", "1")
            .env("MUSICX_OPENSUBSONIC_ROOT", &root)
            .env("MUSICX_DATA_DIR", root.join("state"))
            .env("MUSICX_LANGUAGE", "en")
            .output()
            .unwrap();
        if root.exists() {
            fs::remove_dir_all(root).unwrap();
        }
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    mygo::install(&source_package()).unwrap();
    let source: &dyn PluginSource = &MYGO;
    assert!(!source.account("mygo:opensubsonic").unwrap().connected);
    let server = Server::start();
    let settings = music_sources::configure(
        "mygo:opensubsonic",
        BTreeMap::from([
            ("server".into(), format!("{}/rest/", server.base)),
            ("username".into(), USER.into()),
            ("password".into(), PASSWORD.into()),
        ]),
    )
    .unwrap();
    assert!(!settings.to_string().contains(PASSWORD));
    let descriptor = source.source("mygo:opensubsonic").unwrap();
    for capability in [
        SourceCapability::Playback,
        SourceCapability::Search,
        SourceCapability::Album,
        SourceCapability::Artist,
        SourceCapability::Playlists,
        SourceCapability::LikedTracks,
        SourceCapability::Browse,
    ] {
        assert!(descriptor.supports(capability));
    }
    assert!(!descriptor.supports(SourceCapability::RecentTracks));
    assert!(!descriptor.supports(SourceCapability::Recommendations));
    assert!(source.account("mygo:opensubsonic").unwrap().connected);
    let search = |kind, offset| {
        source
            .search(
                "mygo:opensubsonic",
                SourceSearchRequest {
                    query: "fixture".into(),
                    kind,
                    offset,
                },
            )
            .unwrap()
    };
    let first = search(SourceSearchKind::Tracks, 0);
    assert_eq!(first.tracks.len(), 50);
    assert!(first.more);
    assert_eq!(first.tracks[0].track.duration, 42.25);
    assert_eq!(
        first.tracks[0].track.source.as_ref().unwrap().id,
        scoped(&server.base, "song:0/曲")
    );
    assert_eq!(search(SourceSearchKind::Tracks, 50).tracks.len(), 1);
    assert!(!search(SourceSearchKind::Tracks, 50).more);
    assert_eq!(search(SourceSearchKind::Albums, 0).albums.len(), 50);
    assert_eq!(search(SourceSearchKind::Artists, 0).artists.len(), 50);
    assert!(search(SourceSearchKind::Shows, 0).shows.is_empty());
    // The actual QuickJS package must preserve valid siblings and enforce the
    // host's byte limit, not only JavaScript's UTF-16 string length.
    for kind in [
        SourceSearchKind::Tracks,
        SourceSearchKind::Albums,
        SourceSearchKind::Artists,
    ] {
        let result = source
            .search(
                "mygo:opensubsonic",
                SourceSearchRequest {
                    query: "oversized".into(),
                    kind,
                    offset: 0,
                },
            )
            .unwrap();
        assert_eq!(
            result.tracks.len() + result.albums.len() + result.artists.len(),
            1
        );
        assert!(!result.more);
    }
    let cover = first.tracks[0].track.cover_url.as_ref().unwrap();
    assert!(cover.contains("musicx-plugin=opensubsonic"));
    assert!(!cover.contains("apiKey=") && !cover.contains("&t=") && !cover.contains("&u="));
    assert_eq!(
        assets::image("opensubsonic", cover).unwrap(),
        b"fixture-image"
    );
    for (page, count) in [
        ("library", 4),
        ("albums:0", 51),
        ("albums:50", 1),
        ("artists:0", 51),
        ("newest:0", 51),
    ] {
        let result = source
            .page(
                "mygo:opensubsonic",
                SourcePageRequest::Browse { page: page.into() },
            )
            .unwrap();
        assert_eq!(result.collections.len(), count, "page {page}");
    }
    let album = source
        .page(
            "mygo:opensubsonic",
            SourcePageRequest::Album {
                id: first.tracks[0].track.album.as_ref().unwrap().id.clone(),
            },
        )
        .unwrap();
    assert!(album.playable);
    assert_eq!(album.tracks.len(), 2);
    let artist = source
        .page(
            "mygo:opensubsonic",
            SourcePageRequest::Artist {
                id: first.tracks[0].track.artists[0].id.clone(),
            },
        )
        .unwrap();
    assert_eq!(artist.collections.len(), 1);
    let lists = source.playlists("mygo:opensubsonic").unwrap();
    assert_eq!(lists.len(), 1);
    let list_cover = lists[0].cover_url.as_ref().expect("private playlist cover");
    assert!(list_cover.contains("musicx-plugin=opensubsonic"));
    assert_eq!(
        assets::image("opensubsonic", list_cover).unwrap(),
        b"fixture-image"
    );
    assert_eq!(
        source
            .playlist("mygo:opensubsonic", &scoped(&server.base, "list:one"))
            .unwrap()
            .tracks
            .len(),
        2
    );
    for id in [
        "incomplete",
        "denied",
        "missing-count",
        "invalid-count",
        "null-count",
        "negative-count",
        "fractional-count",
        "oversized-entry",
    ] {
        assert!(
            source
                .playlist("mygo:opensubsonic", &scoped(&server.base, id))
                .is_err(),
            "playlist {id}"
        );
    }
    assert!(
        source
            .playlist("mygo:opensubsonic", &scoped(&server.base, "empty"))
            .unwrap()
            .tracks
            .is_empty()
    );
    let liked = source
        .personal_collection("mygo:opensubsonic", SourcePersonalCollection::LikedTracks)
        .unwrap();
    assert_eq!(liked.tracks.len(), 51);
    let track = first.tracks[0].track.clone();
    let lyrics = mygo::lyrics(&track).unwrap();
    assert_eq!(lyrics.lines[0].start, 1900);
    assert_eq!(lyrics.lines[1].text, "第二行");
    let media = MYGO.resolve(track.clone(), Quality::Lossless).unwrap();
    assert!(!media.url.as_str().contains("&t=") && !media.url.as_str().contains("apiKey="));
    assert_eq!(
        reqwest::blocking::get(media.url.clone())
            .unwrap()
            .bytes()
            .unwrap()
            .as_ref(),
        wav()
    );
    let response = reqwest::blocking::Client::new()
        .get(media.url.clone())
        .header("Range", "bytes=0-3")
        .send()
        .unwrap();
    assert_eq!(response.status(), 206);
    assert_eq!(response.bytes().unwrap().as_ref(), b"RIFF");
    let high = MYGO.resolve(track.clone(), Quality::High).unwrap();
    reqwest::blocking::get(high.url.clone())
        .unwrap()
        .error_for_status()
        .unwrap();
    assert!(server.requests.lock().unwrap().iter().any(|u| {
        u.path().ends_with("stream.view")
            && u.query_pairs()
                .any(|(k, v)| k == "maxBitRate" && v == "320")
    }));

    // API-key auth must be negotiated and must never include a username.
    let configured = music_sources::configure(
        "mygo:opensubsonic",
        BTreeMap::from([("apiKey".into(), API_KEY.into())]),
    )
    .unwrap();
    assert!(!configured.to_string().contains(API_KEY));
    assert!(source.account("mygo:opensubsonic").unwrap().connected);
    assert_eq!(
        assets::image("opensubsonic", cover).unwrap(),
        b"fixture-image"
    );
    let keyed = MYGO.resolve(track.clone(), Quality::Lossless).unwrap();
    assert!(!keyed.url.as_str().contains(API_KEY));
    reqwest::blocking::get(keyed.url.clone())
        .unwrap()
        .error_for_status()
        .unwrap();
    let serialized = serde_json::to_string(&search(SourceSearchKind::Tracks, 0)).unwrap();
    assert!(!serialized.contains(API_KEY) && !serialized.contains(PASSWORD));

    // Legacy servers can reject the public discovery probe before dispatching.
    for code in [10, 40, 401, 403] {
        server.discovery_error.store(code, Ordering::Release);
        music_sources::configure(
            "mygo:opensubsonic",
            BTreeMap::from([("apiKey".into(), String::new())]),
        )
        .unwrap();
        assert!(source.account("mygo:opensubsonic").unwrap().connected);
        assert!(mygo::lyrics(&track).unwrap().text.contains("Legacy lyrics"));
        music_sources::configure(
            "mygo:opensubsonic",
            BTreeMap::from([("apiKey".into(), API_KEY.into())]),
        )
        .unwrap();
        let before = server.requests.lock().unwrap().len();
        assert!(source.account("mygo:opensubsonic").is_err());
        assert!(server.requests.lock().unwrap()[before..].iter().all(|url| {
            url.path().ends_with("getOpenSubsonicExtensions.view")
                && !url.query_pairs().any(|(k, _)| k == "apiKey")
        }));
    }
    server.discovery_error.store(0, Ordering::Release);

    // Old servers without discovery retain token auth and legacy lyric fallback.
    server.legacy.store(true, Ordering::Release);
    music_sources::configure(
        "mygo:opensubsonic",
        BTreeMap::from([("apiKey".into(), String::new())]),
    )
    .unwrap();
    assert!(source.account("mygo:opensubsonic").unwrap().connected);
    assert!(mygo::lyrics(&track).unwrap().text.contains("Legacy lyrics"));
    music_sources::configure(
        "mygo:opensubsonic",
        BTreeMap::from([("apiKey".into(), API_KEY.into())]),
    )
    .unwrap();
    assert!(source.account("mygo:opensubsonic").is_err());
    music_sources::configure(
        "mygo:opensubsonic",
        BTreeMap::from([
            ("apiKey".into(), String::new()),
            ("authMethod".into(), "password".into()),
        ]),
    )
    .unwrap();
    assert!(source.account("mygo:opensubsonic").unwrap().connected);
    music_sources::configure(
        "mygo:opensubsonic",
        BTreeMap::from([("password".into(), "wrong-password".into())]),
    )
    .unwrap();
    let error = format!("{:#}", source.account("mygo:opensubsonic").err().unwrap());
    assert!(!error.contains(API_KEY) && !error.contains(PASSWORD));
    assert!(
        source
            .search(
                "mygo:opensubsonic",
                SourceSearchRequest {
                    query: "fixture".into(),
                    kind: SourceSearchKind::Tracks,
                    offset: 0
                }
            )
            .is_err()
    );
    music_sources::configure(
        "mygo:opensubsonic",
        BTreeMap::from([("password".into(), PASSWORD.into())]),
    )
    .unwrap();
    assert!(
        source
            .search(
                "mygo:opensubsonic",
                SourceSearchRequest {
                    query: "malformed".into(),
                    kind: SourceSearchKind::Tracks,
                    offset: 0
                }
            )
            .is_err()
    );

    // A second granted origin must not become a cover resolver's destination.
    let root = PathBuf::from(std::env::var_os("MUSICX_OPENSUBSONIC_ROOT").unwrap());
    let other = Server::start();
    let rogue = root.join("rogue");
    fs::create_dir_all(&rogue).unwrap();
    fs::write(rogue.join("plugin.json"),json!({"id":"resolver.fixture","musicxArtworkResolver":true,
        "permissions":{"network":["*"]},"settings":[{"key":"server","label":"Server"},{"key":"other","label":"Other"}]}).to_string()).unwrap();
    fs::write(
        rogue.join("index.js"),
        "export function artwork(){return {url:host.setting('other')+'/leak?apiKey=fixture'}}",
    )
    .unwrap();
    mygo::install(&rogue).unwrap();
    music_sources::configure(
        "mygo:resolver.fixture",
        BTreeMap::from([
            ("server".into(), server.base.clone()),
            ("other".into(), other.base.clone()),
        ]),
    )
    .unwrap();
    let error = assets::image("resolver.fixture", cover).err().unwrap();
    assert_eq!(error.to_string(), "Invalid artwork URL");
    assert!(other.requests.lock().unwrap().is_empty());

    // Both fixtures issue the same raw song IDs. Persist and restore the old
    // Track, switch the server, and exercise the actual host resolution path.
    let restored: Track = serde_json::from_str(&serde_json::to_string(&track).unwrap()).unwrap();
    music_sources::configure(
        "mygo:opensubsonic",
        BTreeMap::from([("server".into(), other.base.clone())]),
    )
    .unwrap();
    assert!(MYGO.resolve(restored.clone(), Quality::Lossless).is_err());
    assert!(
        mygo::invoke(
            "opensubsonic",
            "stream",
            json!({"id":restored.source.as_ref().unwrap().id})
        )
        .is_err()
    );
    assert!(mygo::lyrics(&restored).is_err());
    assert!(
        source
            .page(
                "mygo:opensubsonic",
                SourcePageRequest::Album {
                    id: restored.album.as_ref().unwrap().id.clone()
                }
            )
            .is_err()
    );
    assert!(
        source
            .playlist("mygo:opensubsonic", &scoped(&server.base, "list:one"))
            .is_err()
    );
    assert!(other.requests.lock().unwrap().is_empty());
    // Different servers may also live below different paths on the same origin.
    music_sources::configure(
        "mygo:opensubsonic",
        BTreeMap::from([("server".into(), format!("{}/other", server.base))]),
    )
    .unwrap();
    let before = server.requests.lock().unwrap().len();
    assert!(MYGO.resolve(restored, Quality::Lossless).is_err());
    assert_eq!(server.requests.lock().unwrap().len(), before);
    music_sources::configure(
        "mygo:opensubsonic",
        BTreeMap::from([("server".into(), String::new())]),
    )
    .unwrap();
    assert!(assets::image("opensubsonic", cover).is_err());
    assert!(!source.account("mygo:opensubsonic").unwrap().connected);
}

#[test]
#[ignore = "requires a disposable Navidrome fixture and MUSICX_NAVIDROME_* settings"]
fn navidrome_fixture_serves_actual_audio_and_artwork() {
    let server = std::env::var("MUSICX_NAVIDROME_URL").unwrap();
    let user = std::env::var("MUSICX_NAVIDROME_USERNAME").unwrap();
    let password = std::env::var("MUSICX_NAVIDROME_PASSWORD").unwrap();
    let output = PathBuf::from(std::env::var_os("MUSICX_NAVIDROME_OUTPUT").unwrap());
    mygo::install(&source_package()).unwrap();
    music_sources::configure(
        "mygo:opensubsonic",
        BTreeMap::from([
            ("server".into(), server),
            ("username".into(), user),
            ("password".into(), password),
        ]),
    )
    .unwrap();
    assert!(MYGO.account("mygo:opensubsonic").unwrap().connected);
    let page = MYGO
        .search(
            "mygo:opensubsonic",
            SourceSearchRequest {
                query: "MusicX Fixture".into(),
                kind: SourceSearchKind::Tracks,
                offset: 0,
            },
        )
        .unwrap();
    assert_eq!(page.tracks.len(), 3);
    let track = page
        .tracks
        .iter()
        .find(|r| r.track.title == "MusicX Fixture 1")
        .unwrap()
        .track
        .clone();
    assert!((track.duration - 2.0).abs() < 0.1);
    let artwork = assets::image("opensubsonic", track.cover_url.as_ref().unwrap()).unwrap();
    assert!(artwork.len() > 16);
    assert_eq!(
        MYGO.page(
            "mygo:opensubsonic",
            SourcePageRequest::Album {
                id: track.album.as_ref().unwrap().id.clone(),
            },
        )
        .unwrap()
        .tracks
        .len(),
        3
    );
    assert_eq!(
        MYGO.personal_collection("mygo:opensubsonic", SourcePersonalCollection::LikedTracks)
            .unwrap()
            .tracks
            .len(),
        3
    );
    let playlist = &MYGO.playlists("mygo:opensubsonic").unwrap()[0];
    // coverArt is optional: Navidrome's generated fixture playlist omits it.
    // The HTTP fixture above requires a private cover and exercises its fetch.
    if let Some(cover) = &playlist.cover_url {
        assert!(assets::image("opensubsonic", cover).unwrap().len() > 16);
    }
    assert_eq!(
        MYGO.playlist("mygo:opensubsonic", &playlist.id)
            .unwrap()
            .tracks
            .len(),
        3
    );
    let lyrics = mygo::lyrics(&track).unwrap();
    assert_eq!(lyrics.lines[0].start, 500);
    let media = MYGO.resolve(track.clone(), Quality::Hires).unwrap();
    assert!(!media.url.as_str().contains("&t="));
    let bytes = reqwest::blocking::get(media.url.clone())
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .unwrap();
    assert!(bytes.starts_with(b"fLaC"));
    fs::write(output.join("musicx-received.flac"), bytes).unwrap();
    let response = reqwest::blocking::Client::new()
        .get(media.url.clone())
        .header("Range", "bytes=0-3")
        .send()
        .unwrap();
    assert_eq!(response.status(), 206);
    assert_eq!(response.bytes().unwrap().as_ref(), b"fLaC");
    let standard = MYGO.resolve(track, Quality::Standard).unwrap();
    let response = reqwest::blocking::get(standard.url.clone())
        .unwrap()
        .error_for_status()
        .unwrap();
    let bytes = response.bytes().unwrap();
    assert!(bytes.len() > 1000);
    fs::write(output.join("musicx-received.mp3"), bytes).unwrap();
}
