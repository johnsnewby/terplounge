use crate::error::E;
use crate::metadata::Metadata;
use crate::session::{SessionData, get_sessions, mark_session_for_closure_uuid, user_connected};
use askama::Template; // bring trait in scope
use bytes::Bytes;
use rust_embed::RustEmbed;
use std::collections::HashMap;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use urlencoding::decode;
use warp::reply::Json;
use warp::{Filter, http::Response, http::StatusCode};

#[derive(Template)]
#[template(path = "index.html", escape = "none")]
pub struct Index {
    sessions: Vec<SessionData>,
}

pub async fn index() -> std::result::Result<impl warp::Reply, warp::Rejection> {
    let mut sessions = get_sessions().await.ok_or(warp::reject::reject())?;
    sessions.sort_by(|a, b| {
        a.created_at
            .partial_cmp(&b.created_at)
            .expect("Unexpected error in comparison")
    });

    let template = Index { sessions };

    Ok(warp::reply::html(template.render().unwrap()))
}

#[derive(Template)]
#[template(path = "practice.html", escape = "none")]
pub struct PracticeData {
    metadata: Metadata,
    resource_path: String,
    lang: String,
}

pub async fn practice(
    resource_path: String,
    lang: String,
) -> std::result::Result<impl warp::Reply, warp::Rejection> {
    let metadata = match Metadata::from_resource_path(
        &decode(&resource_path)
            .expect("invalide URL encoding")
            .into_owned(),
    ) {
        Ok(m) => m,
        Err(e) => {
            log::error!("Error loading metadata in practise: {:?}", e);
            return Err(warp::reject::not_found());
        }
    };
    let template = PracticeData {
        metadata,
        resource_path,
        lang,
    };

    Ok(warp::reply::html(template.render().unwrap()))
}

#[derive(Template)]
#[template(path = "compare.html", escape = "none")]
pub struct Comparison {
    resource: String,
    uuid: String,
    lang: String,
}

pub async fn compare(
    resource_path: String,
    uuid: String,
    lang: String,
) -> std::result::Result<impl warp::Reply, warp::Rejection> {
    let template = match crate::compare::get_comparison(&resource_path, &uuid, &lang).await {
        Ok(c) => Comparison {
            resource: c.resource,
            uuid: c.uuid,
            lang: c.lang,
        },
        Err(e) => {
            log::error!("Couldn't get transcript for uuid {}: {:?}", uuid, e);
            return Err(warp::reject::reject());
        }
    };
    Ok(warp::reply::html(template.render().unwrap()))
}

pub async fn download_audio(
    uuid: String,
) -> std::result::Result<impl warp::Reply, warp::Rejection> {
    let session_id = crate::session::find_session_with_uuid(&uuid).await.unwrap();
    let session = crate::session::get_session(&session_id).await.unwrap();
    let content_path = session.recording_file.unwrap();
    log::debug!("content_path is {}", content_path);
    let mut f = std::fs::File::open(content_path.clone()).unwrap();
    let metadata = std::fs::metadata(&content_path).expect("unable to read metadata");
    let mut buffer = vec![0; metadata.len() as usize];
    let _ = f.read(&mut buffer).expect("buffer overflow");
    let b: Bytes = Bytes::from(buffer);
    let response = match Response::builder()
        .header(
            "Content-Disposition",
            format!("attachment; filename=\"{}.wav\"", uuid),
        )
        .body(b)
    {
        Ok(b) => b,
        Err(e) => {
            log::error!("Error making response: {:?}", e);
            return Err(warp::reject::not_found());
        }
    };
    Ok(response)
}

pub async fn get_resource_filename(resource_path: String) -> E<String> {
    let metadata = match Metadata::from_resource_path(&resource_path) {
        Ok(m) => m,
        Err(e) => {
            log::error!(
                "Error in get_resource_filename: {:?} loading {}",
                e,
                resource_path
            );
            return Err(crate::error::Er::new(e.to_string()));
        }
    };
    let content_path = format!("{}/{}", metadata.enclosing_directory, metadata.audio);
    log::debug!("content_path is {}", content_path);
    Ok(content_path)
}

/// Serve a file with optional HTTP Range support (needed for media seeking).
async fn serve_file(
    filename: &str,
    mime_type: &str,
    range: Option<String>,
) -> std::result::Result<impl warp::Reply + use<>, warp::Rejection> {
    let mut f = std::fs::File::open(filename).map_err(|_| warp::reject::not_found())?;
    let file_len = f.metadata().map_err(|_| warp::reject::not_found())?.len();
    let mut buffer = Vec::with_capacity(file_len as usize);
    f.read_to_end(&mut buffer)
        .map_err(|_| warp::reject::not_found())?;

    let (status, body, content_range) = match range {
        Some(range) if range.starts_with("bytes=") => {
            let spec = &range["bytes=".len()..];
            let parts: Vec<&str> = spec.split('-').collect();
            let start: u64 = parts[0].trim().parse().unwrap_or(0);
            let end: u64 = if parts.len() > 1 {
                parts[1]
                    .trim()
                    .parse()
                    .unwrap_or(file_len.saturating_sub(1))
            } else {
                file_len.saturating_sub(1)
            };
            if start >= file_len || start > end {
                let response = Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header("Content-Range", format!("bytes */{}", file_len))
                    .body(Vec::<u8>::new())
                    .map_err(|_| warp::reject::reject())?;
                return Ok(response);
            }
            let end = end.min(file_len - 1);
            let slice = buffer[start as usize..=end as usize].to_vec();
            (
                StatusCode::PARTIAL_CONTENT,
                slice,
                Some(format!("bytes {}-{}/{}", start, end, file_len)),
            )
        }
        _ => (StatusCode::OK, buffer, None),
    };

    let mut builder = Response::builder()
        .status(status)
        .header("Content-Type", mime_type)
        .header("Accept-Ranges", "bytes")
        .header("Content-Length", body.len());
    if let Some(cr) = content_range {
        builder = builder.header("Content-Range", cr);
    }
    builder.body(body).map_err(|_| warp::reject::reject())
}

pub async fn serve() {
    let cors = warp::cors()
        .allow_any_origin()
        .allow_methods(vec!["GET", "POST", "PUT", "DELETE"])
        .allow_headers(vec!["Content-Type", "Authorization"]);

    let chat = warp::path("chat")
        .and(warp::query::<HashMap<String, String>>())
        .and(warp::ws())
        .map(move |params: HashMap<String, String>, ws: warp::ws::Ws| {
            let lang: String = (params.get("lang").unwrap_or(&"de".to_string())).clone();
            let resource: Option<String> = params.get("resource").cloned();
            let sample_rate: u32 = match params.get("rate") {
                Some(rate) => rate.to_string(),
                None => "44100".to_string(),
            }
            .parse()
            .unwrap();
            ws.on_upgrade(move |socket| user_connected(socket, lang, sample_rate, resource))
        });

    let close = warp::post().and(warp::path!("close" / String).and_then(|uuid| async move {
        mark_session_for_closure_uuid(uuid).await;
        Ok::<&str, warp::Rejection>("foo")
    }));

    let practice = warp::get().and(
        warp::path!("practice" / String / String)
            .and_then(|directory, lang| async move { practice(directory, lang).await }),
    );

    let serve_resource = warp::get().and(
        warp::path!("serve_resource" / String)
            .and(warp::header::optional::<String>("range"))
            .and_then(
                |resource_path: String, range_header: Option<String>| async move {
                    let filename = get_resource_filename(
                        decode(&resource_path)
                            .expect("Invalid source path in serve_resource")
                            .into_owned(),
                    )
                    .await
                    .unwrap();
                    let mime_type = mime_guess::from_path(&filename).first().unwrap();
                    log::debug!("Found MIME type {}", mime_type.as_ref());
                    serve_file(&filename, mime_type.as_ref(), range_header).await
                },
            ),
    );

    let status = warp::path!("status" / String).and_then(|uuid| async move {
        match crate::session::find_session_with_uuid(&uuid).await {
            Some(session_id) => match crate::session::get_session(&session_id).await {
                Some(session) => {
                    Ok::<Json, warp::Rejection>(warp::reply::json(&session.status().unwrap()))
                }
                None => Err(warp::reject::not_found()),
            },
            None => Err(warp::reject::not_found()),
        }
    });

    let compare = warp::get()
        .and(warp::path!("compare" / String / String / String))
        .and_then(|resource_path: String, uuid, lang| async move {
            match compare(
                decode(&resource_path)
                    .expect("Invalid URL encoding in compare")
                    .into_owned(),
                uuid,
                lang,
            )
            .await
            {
                Ok(x) => Ok(x),
                Err(e) => {
                    log::error!("Error in compare: {:?}", e);
                    Err(warp::reject())
                }
            }
        });

    let changes = warp::get()
        .and(warp::path!("changes" / String / String / String))
        .and_then(|resource_path: String, uuid, lang| async move {
            match crate::compare::changes(
                decode(&resource_path)
                    .expect("Invlude URL encoding in changes")
                    .into_owned(),
                uuid,
                lang,
            )
            .await
            {
                Ok(x) => {
                    let changes = x.clone();
                    let reply = warp::reply::json(&changes);
                    Ok(reply)
                }
                Err(e) => {
                    log::error!("Error in changes: {:?}", e);
                    Err(warp::reject())
                }
            }
        });

    let recording = warp::get()
        .and(warp::path!("recording" / String))
        .and_then(|uuid| async { download_audio(uuid).await });

    let assets_dir = std::env::var("ASSETS_DIR").unwrap_or("../assets".to_string());
    let assets = warp::get()
        .and(warp::path("assets"))
        .and(warp::fs::dir(assets_dir));

    let transcript = warp::path!("transcript" / String).and_then(|uuid| async move {
        match crate::session::find_session_with_uuid(&uuid).await {
            Some(session_id) => match crate::session::get_session(&session_id).await {
                Some(session) => Ok(session.transcript().unwrap()),
                None => Err(warp::reject::not_found()),
            },
            None => Err(warp::reject::not_found()),
        }
    });

    let index = warp::path::end().and_then(|| async move { crate::api::index().await });

    #[derive(RustEmbed)]
    #[folder = "../client"]
    struct StaticContent;

    fn embed_reply(file: rust_embed::EmbeddedFile, actual_name: &str) -> impl warp::Reply + use<> {
        let mime = mime_guess::from_path(actual_name).first_or_octet_stream();
        warp::reply::with_header(
            file.data.into_owned(),
            "Content-Type",
            mime.as_ref().to_string(),
        )
    }

    let direct_serve = warp::path::tail().and_then(|tail: warp::path::Tail| async move {
        match StaticContent::get(tail.as_str()) {
            Some(file) => Ok(embed_reply(file, tail.as_str())),
            None => Err(warp::reject::not_found()),
        }
    });

    let directory_index = warp::path::tail().and(warp::path::full()).and_then(
        |tail: warp::path::Tail, full: warp::path::FullPath| async move {
            if full.as_str().ends_with('/') {
                let filepath = format!("{}{}", tail.as_str(), "index.html");
                if let Some(file) = StaticContent::get(&filepath) {
                    return Ok(embed_reply(file, "index.html"));
                }
            }
            Err(warp::reject::not_found())
        },
    );

    let redirect = warp::path::tail().and(warp::path::full()).and_then(
        |tail: warp::path::Tail, full: warp::path::FullPath| async move {
            let filepath = if tail.as_str().is_empty() {
                "index.html".to_string()
            } else {
                format!("{}/{}", tail.as_str(), "index.html")
            };
            if StaticContent::get(&filepath).is_some() && !full.as_str().ends_with('/') {
                let new_path = format!("{}/", full.as_str());
                return Ok(warp::redirect(
                    warp::http::Uri::builder()
                        .path_and_query(new_path.as_str())
                        .build()
                        .unwrap(),
                ));
            }
            Err(warp::reject::not_found())
        },
    );

    let static_content_serve = warp::any()
        .and(direct_serve)
        .or(directory_index)
        .or(redirect);

    let routes = index
        .or(assets)
        .or(changes)
        .or(chat)
        .or(close)
        .or(compare)
        .or(practice)
        .or(recording)
        .or(serve_resource)
        .or(status)
        .or(static_content_serve)
        .or(transcript)
        .with(cors);
    log::debug!("Starting server");
    let listen;
    if let Ok(x) = std::env::var("LISTEN") {
        listen = x.parse().unwrap();
    } else {
        listen = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)), 3030);
    };

    warp::serve(routes).run(listen).await;
}
