use std::collections::HashMap;
use std::io::Cursor;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use bytes::Bytes;
use http::{Method, Request, Response, StatusCode, header};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use uuid::Uuid;
use vectoryzer_core::quantize::PaletteColor;
use vectoryzer_core::{
    DxfExportOptions, SvgExportOptions, VectorDocument, VectorMetrics, VectorizeConfig, export_dxf,
    export_eps, export_pdf, export_png, render_svg, render_svg_with_options, render_wireframe_svg,
    vectorize_image,
};

use crate::samples;

const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;
const MAX_SESSIONS: usize = 24;

struct Session {
    id: String,
    created_seq: u64,
    image: RgbaImage,
    original_png: Bytes,
    config: VectorizeConfig,
    doc: Option<VectorDocument>,
}

#[derive(Default)]
struct SessionStore {
    next_seq: u64,
    map: HashMap<String, Session>,
}

impl SessionStore {
    fn insert(&mut self, image: RgbaImage, original_png: Bytes) -> (String, u32, u32) {
        if self.map.len() >= MAX_SESSIONS {
            if let Some(oldest_id) = self
                .map
                .values()
                .min_by_key(|s| s.created_seq)
                .map(|s| s.id.clone())
            {
                self.map.remove(&oldest_id);
            }
        }
        self.next_seq += 1;
        let id = Uuid::new_v4().to_string();
        let w = image.width();
        let h = image.height();
        self.map.insert(
            id.clone(),
            Session {
                id: id.clone(),
                created_seq: self.next_seq,
                image,
                original_png,
                config: VectorizeConfig::default(),
                doc: None,
            },
        );
        (id, w, h)
    }
}

#[derive(Clone)]
struct AppState {
    sessions: Arc<RwLock<SessionStore>>,
    web_dir: PathBuf,
}

#[derive(Serialize)]
struct CreateSessionResp {
    session_id: String,
    width: u32,
    height: u32,
}

#[derive(Serialize)]
struct VectorizeResp {
    session_id: String,
    width: usize,
    height: usize,
    svg: String,
    wireframe_svg: String,
    palette: Vec<PaletteColor>,
    metrics: VectorMetrics,
    config: VectorizeConfig,
}

#[derive(Deserialize)]
struct ExportReq {
    format: String,
    #[serde(default)]
    svg_options: Option<SvgExportOptions>,
    #[serde(default)]
    dxf_options: Option<DxfExportOptions>,
    #[serde(default)]
    png_scale: Option<f32>,
}

pub async fn run_server(host: &str, port: u16, web_dir: PathBuf) -> anyhow::Result<()> {
    let addr: SocketAddr = format!("{host}:{port}").parse()?;
    let listener = TcpListener::bind(addr).await?;
    let state = AppState {
        sessions: Arc::new(RwLock::new(SessionStore::default())),
        web_dir,
    };

    println!("Vectoryzer Studio server listening on http://{addr}");

    loop {
        let (stream, _) = listener.accept().await?;
        let io = TokioIo::new(stream);
        let state = state.clone();

        tokio::spawn(async move {
            let service = service_fn(move |req| handle_request(req, state.clone()));
            if let Err(err) = http1::Builder::new().serve_connection(io, service).await {
                eprintln!("HTTP connection error: {err}");
            }
        });
    }
}

async fn handle_request(
    req: Request<Incoming>,
    state: AppState,
) -> Result<Response<Full<Bytes>>, hyper::Error> {
    if req.method() == Method::OPTIONS {
        return Ok(with_cors(
            Response::builder()
                .status(StatusCode::NO_CONTENT)
                .body(Full::new(Bytes::new()))
                .unwrap(),
        ));
    }

    let resp = dispatch(req, state).await;
    Ok(with_cors(resp))
}

fn with_cors(mut resp: Response<Full<Bytes>>) -> Response<Full<Bytes>> {
    let headers = resp.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*".parse().unwrap());
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        "GET, POST, OPTIONS".parse().unwrap(),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        "Content-Type".parse().unwrap(),
    );
    resp
}

async fn dispatch(req: Request<Incoming>, state: AppState) -> Response<Full<Bytes>> {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let query = req.uri().query().unwrap_or("").to_string();

    if method == Method::GET && path == "/api/health" {
        return json_response(
            StatusCode::OK,
            &serde_json::json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }),
        );
    }

    if method == Method::GET && path == "/api/samples" {
        return json_response(StatusCode::OK, &samples::list_samples());
    }

    if method == Method::GET && path.starts_with("/api/samples/") && path.ends_with("/image") {
        let id = path
            .trim_start_matches("/api/samples/")
            .trim_end_matches("/image");
        return match samples::render_sample_png(id) {
            Some(bytes) => binary_response(StatusCode::OK, "image/png", bytes, None),
            None => error_response(StatusCode::NOT_FOUND, "sample not found"),
        };
    }

    if method == Method::POST && path == "/api/sessions" {
        return handle_create_session(req, &query, &state).await;
    }

    if let Some(rest) = path.strip_prefix("/api/sessions/") {
        if let Some((id, action)) = rest.split_once('/') {
            if method == Method::GET && action == "original" {
                let store = state.sessions.read().await;
                return match store.map.get(id) {
                    Some(s) => Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_TYPE, "image/png")
                        .body(Full::new(s.original_png.clone()))
                        .unwrap(),
                    None => error_response(StatusCode::NOT_FOUND, "session not found"),
                };
            }

            if method == Method::POST && action == "vectorize" {
                return handle_vectorize(req, id, &state).await;
            }

            if method == Method::POST && action == "export" {
                return handle_export(req, id, &state).await;
            }
        }
    }

    if method == Method::GET {
        return serve_static(&state.web_dir, &path).await;
    }

    error_response(StatusCode::NOT_FOUND, "not found")
}

async fn read_body_limited(req: Request<Incoming>) -> Result<Bytes, Response<Full<Bytes>>> {
    let limited = Limited::new(req.into_body(), MAX_BODY_BYTES);
    match limited.collect().await {
        Ok(collected) => Ok(collected.to_bytes()),
        Err(_) => Err(error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "request body exceeds 32 MiB limit",
        )),
    }
}

async fn handle_create_session(
    req: Request<Incoming>,
    query: &str,
    state: &AppState,
) -> Response<Full<Bytes>> {
    if let Some(sample_id) = parse_query_param(query, "sample") {
        let rgba = match samples::render_sample_rgba(&sample_id) {
            Some(img) => img,
            None => return error_response(StatusCode::NOT_FOUND, "unknown sample id"),
        };
        let png_bytes = match encode_rgba_png(&rgba) {
            Ok(b) => Bytes::from(b),
            Err(e) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, &e),
        };
        let mut store = state.sessions.write().await;
        let (session_id, width, height) = store.insert(rgba, png_bytes);
        return json_response(
            StatusCode::OK,
            &CreateSessionResp {
                session_id,
                width,
                height,
            },
        );
    }

    let content_type = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    let body = match read_body_limited(req).await {
        Ok(b) => b,
        Err(resp) => return resp,
    };

    let image_bytes: Vec<u8> = if let Some(boundary) = extract_multipart_boundary(&content_type) {
        match extract_first_multipart_file(&body, &boundary) {
            Some(part) => part.to_vec(),
            None => return error_response(StatusCode::BAD_REQUEST, "no file part found in multipart upload"),
        }
    } else {
        body.to_vec()
    };

    if image_bytes.is_empty() {
        return error_response(StatusCode::BAD_REQUEST, "empty image payload");
    }

    let decoded = tokio::task::spawn_blocking(move || -> Result<(RgbaImage, Vec<u8>), String> {
        let dyn_img = image::load_from_memory(&image_bytes)
            .map_err(|e| format!("failed to decode image: {e}"))?;
        let rgba = dyn_img.to_rgba8();
        let png = encode_rgba_png(&rgba)?;
        Ok((rgba, png))
    })
    .await;

    match decoded {
        Ok(Ok((rgba, png))) => {
            let mut store = state.sessions.write().await;
            let (session_id, width, height) = store.insert(rgba, Bytes::from(png));
            json_response(
                StatusCode::OK,
                &CreateSessionResp {
                    session_id,
                    width,
                    height,
                },
            )
        }
        Ok(Err(e)) => error_response(StatusCode::BAD_REQUEST, &e),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn handle_vectorize(
    req: Request<Incoming>,
    session_id: &str,
    state: &AppState,
) -> Response<Full<Bytes>> {
    let body = match read_body_limited(req).await {
        Ok(b) => b,
        Err(resp) => return resp,
    };

    let (img, config) = {
        let store = state.sessions.read().await;
        let Some(sess) = store.map.get(session_id) else {
            return error_response(StatusCode::NOT_FOUND, "session not found");
        };
        let cfg: VectorizeConfig = if body.is_empty() {
            sess.config.clone()
        } else {
            match serde_json::from_slice(&body) {
                Ok(c) => c,
                Err(e) => return error_response(StatusCode::BAD_REQUEST, &format!("invalid config JSON: {e}")),
            }
        };
        (sess.image.clone(), cfg)
    };

    let cfg_for_task = config.clone();
    let res = tokio::task::spawn_blocking(move || {
        let doc = vectorize_image(&img, &cfg_for_task)?;
        let svg = render_svg(&doc, &cfg_for_task);
        let wireframe_svg = render_wireframe_svg(&doc, cfg_for_task.coord_precision);
        Ok::<_, vectoryzer_core::VectorizeError>((doc, svg, wireframe_svg))
    })
    .await;

    let (doc, svg, wireframe_svg) = match res {
        Ok(Ok(tuple)) => tuple,
        Ok(Err(e)) => return error_response(StatusCode::BAD_REQUEST, &e.to_string()),
        Err(e) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };

    let palette = doc.palette.clone();
    let metrics = doc.metrics.clone();
    let width = doc.width;
    let height = doc.height;

    {
        let mut store = state.sessions.write().await;
        if let Some(sess) = store.map.get_mut(session_id) {
            sess.config = config.clone();
            sess.doc = Some(doc);
        }
    }

    json_response(
        StatusCode::OK,
        &VectorizeResp {
            session_id: session_id.to_string(),
            width,
            height,
            svg,
            wireframe_svg,
            palette,
            metrics,
            config,
        },
    )
}

async fn handle_export(
    req: Request<Incoming>,
    session_id: &str,
    state: &AppState,
) -> Response<Full<Bytes>> {
    let body = match read_body_limited(req).await {
        Ok(b) => b,
        Err(resp) => return resp,
    };

    let export_req: ExportReq = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return error_response(StatusCode::BAD_REQUEST, &format!("invalid export JSON: {e}")),
    };

    let (doc_opt, img, config) = {
        let store = state.sessions.read().await;
        let Some(sess) = store.map.get(session_id) else {
            return error_response(StatusCode::NOT_FOUND, "session not found");
        };
        (sess.doc.clone(), sess.image.clone(), sess.config.clone())
    };

    let doc = match doc_opt {
        Some(d) => d,
        None => {
            let cfg_clone = config.clone();
            match tokio::task::spawn_blocking(move || vectorize_image(&img, &cfg_clone)).await {
                Ok(Ok(d)) => d,
                Ok(Err(e)) => return error_response(StatusCode::BAD_REQUEST, &e.to_string()),
                Err(e) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
            }
        }
    };

    match export_req.format.to_ascii_lowercase().as_str() {
        "svg" => {
            let opts = export_req.svg_options.unwrap_or(SvgExportOptions {
                precision: config.coord_precision,
                native_primitives: config.fit_primitives,
                include_xml_header: true,
            });
            let svg = render_svg_with_options(&doc, &config, opts);
            binary_response(
                StatusCode::OK,
                "image/svg+xml; charset=utf-8",
                svg.into_bytes(),
                Some("attachment; filename=\"vectoryzer.svg\""),
            )
        }
        "pdf" => {
            let pdf = export_pdf(&doc, &config);
            binary_response(
                StatusCode::OK,
                "application/pdf",
                pdf,
                Some("attachment; filename=\"vectoryzer.pdf\""),
            )
        }
        "eps" => {
            let eps = export_eps(&doc, &config);
            binary_response(
                StatusCode::OK,
                "application/postscript",
                eps.into_bytes(),
                Some("attachment; filename=\"vectoryzer.eps\""),
            )
        }
        "dxf" => {
            let opts = export_req.dxf_options.unwrap_or_default();
            let dxf = export_dxf(&doc, opts);
            binary_response(
                StatusCode::OK,
                "application/dxf",
                dxf.into_bytes(),
                Some("attachment; filename=\"vectoryzer.dxf\""),
            )
        }
        "png" => {
            let scale = export_req.png_scale.unwrap_or(2.0);
            match export_png(&doc, &config, scale) {
                Ok(png) => binary_response(
                    StatusCode::OK,
                    "image/png",
                    png,
                    Some("attachment; filename=\"vectoryzer.png\""),
                ),
                Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
            }
        }
        other => error_response(
            StatusCode::BAD_REQUEST,
            &format!("unsupported export format: {other}"),
        ),
    }
}

async fn serve_static(web_dir: &Path, url_path: &str) -> Response<Full<Bytes>> {
    let rel = url_path.trim_start_matches('/');
    let mut candidate = web_dir.to_path_buf();
    if rel.is_empty() {
        candidate.push("index.html");
    } else {
        for comp in Path::new(rel).components() {
            match comp {
                Component::Normal(seg) => candidate.push(seg),
                Component::CurDir => {}
                _ => return error_response(StatusCode::FORBIDDEN, "forbidden path"),
            }
        }
    }

    let file_path = if tokio::fs::metadata(&candidate)
        .await
        .map(|m| m.is_file())
        .unwrap_or(false)
    {
        candidate
    } else {
        web_dir.join("index.html")
    };

    match tokio::fs::read(&file_path).await {
        Ok(bytes) => {
            let mime = mime_guess::from_path(&file_path).first_or_octet_stream();
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime.as_ref())
                .body(Full::new(Bytes::from(bytes)))
                .unwrap()
        }
        Err(_) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Full::new(Bytes::from_static(
                b"<!doctype html><html><body><h1>Vectoryzer API</h1><p>Frontend assets not built yet. Build web/dist or run Vite dev server.</p></body></html>",
            )))
            .unwrap(),
    }
}

fn encode_rgba_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let mut cursor = Cursor::new(&mut buf);
    img.write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {e}"))?;
    Ok(buf)
}

fn parse_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn extract_multipart_boundary(content_type: &str) -> Option<String> {
    if !content_type.to_ascii_lowercase().contains("multipart/form-data") {
        return None;
    }
    for part in content_type.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("boundary=") {
            return Some(val.trim_matches('"').to_string());
        }
    }
    None
}

fn extract_first_multipart_file<'a>(body: &'a [u8], boundary: &str) -> Option<&'a [u8]> {
    let delim = format!("--{boundary}").into_bytes();
    let mut pos = find_subslice(body, &delim)?;
    pos += delim.len();

    while pos < body.len() {
        if body[pos..].starts_with(b"--") {
            break;
        }
        if body[pos..].starts_with(b"\r\n") {
            pos += 2;
        } else if body[pos..].starts_with(b"\n") {
            pos += 1;
        }

        let header_end = find_subslice(&body[pos..], b"\r\n\r\n")
            .map(|off| (pos + off, 4))
            .or_else(|| find_subslice(&body[pos..], b"\n\n").map(|off| (pos + off, 2)))?;
        let headers_bytes = &body[pos..header_end.0];
        let headers_str = String::from_utf8_lossy(headers_bytes);
        let data_start = header_end.0 + header_end.1;

        let next_delim_rel = find_subslice(&body[data_start..], &delim)?;
        let mut data_end = data_start + next_delim_rel;
        if data_end >= 2 && &body[data_end - 2..data_end] == b"\r\n" {
            data_end -= 2;
        } else if data_end >= 1 && body[data_end - 1] == b'\n' {
            data_end -= 1;
        }

        if headers_str.contains("filename=") || headers_str.contains("name=\"file\"") {
            return Some(&body[data_start..data_end]);
        }
        pos = data_start + next_delim_rel + delim.len();
    }
    None
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn json_response<T: Serialize>(status: StatusCode, val: &T) -> Response<Full<Bytes>> {
    let bytes = serde_json::to_vec(val).unwrap_or_else(|_| b"{}".to_vec());
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Full::new(Bytes::from(bytes)))
        .unwrap()
}

fn binary_response(
    status: StatusCode,
    content_type: &str,
    bytes: Vec<u8>,
    disposition: Option<&str>,
) -> Response<Full<Bytes>> {
    let mut b = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type);
    if let Some(disp) = disposition {
        b = b.header(header::CONTENT_DISPOSITION, disp);
    }
    b.body(Full::new(Bytes::from(bytes))).unwrap()
}

fn error_response(status: StatusCode, msg: &str) -> Response<Full<Bytes>> {
    json_response(status, &serde_json::json!({ "error": msg }))
}
