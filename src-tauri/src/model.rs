// Online inference only. The service cannot supply executable commands.
use crate::core::{Action, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::Client;
use serde_json::{json, Value};
use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};
const ORIGIN: &str = "https://defri-online.turnahead.workers.dev";
const OFFLINE: &str = "Can’t reach Defri online. Check your connection or type a command.";
static CLIENT: OnceLock<Client> = OnceLock::new();
static SESSION: tokio::sync::Mutex<Option<(String, Instant)>> = tokio::sync::Mutex::const_new(None);

fn client() -> Result<&'static Client> {
    if let Some(c) = CLIENT.get() {
        return Ok(c);
    }
    let c = Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Defri/0.9.0 (Windows x64)")
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| OFFLINE)?;
    Ok(CLIENT.get_or_init(|| c))
}
fn problem(code: u16) -> String {
    match code {
        401 | 403 => "Online session unavailable. Reconnect and try again.",
        400 | 413 => "Request too large or incomplete. Shorten it or choose a smaller area.",
        422 => "No clear result. Retry or edit your request.",
        429 => "Online usage limit reached. Try later or type a direct command.",
        _ => OFFLINE,
    }
    .into()
}
async fn read(mut response: reqwest::Response) -> Result<Value> {
    if !response.status().is_success() {
        return Err(problem(response.status().as_u16()));
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| OFFLINE)? {
        if data.len() + chunk.len() > 32768 {
            return Err("Unexpected online response.".into());
        }
        data.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&data).map_err(|_| "Incomplete online response.".into())
}
pub async fn prepare() -> Result<String> {
    let mut slot = SESSION.lock().await;
    if let Some((key, t)) = slot.as_ref() {
        if t.elapsed() < Duration::from_secs(540) {
            return Ok(key.clone());
        }
    }
    let r = client()?
        .post(format!("{ORIGIN}/session"))
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .map_err(|_| OFFLINE)?;
    let value = read(r).await?;
    let key = value["token"]
        .as_str()
        .filter(|s| s.len() == 36)
        .ok_or(OFFLINE)?
        .to_owned();
    *slot = Some((key.clone(), Instant::now()));
    Ok(key)
}
async fn post(path: &str, bytes: Vec<u8>, mime: &str) -> Result<Value> {
    let key = prepare().await?;
    let response = client()?
        .post(format!("{ORIGIN}/{path}"))
        .bearer_auth(&key)
        .header("Content-Type", mime)
        .body(bytes)
        .send()
        .await
        .map_err(|_| OFFLINE)?;
    if response.status().as_u16() == 401 {
        let mut slot = SESSION.lock().await;
        if slot.as_ref().is_some_and(|(k, _)| k == &key) {
            slot.take();
        }
    }
    read(response).await
}
fn words(data: &Value) -> Result<String> {
    data["text"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 6000)
        .map(str::to_owned)
        .ok_or_else(|| problem(422))
}
fn pcm(audio: &str, language: &str) -> Result<Vec<u8>> {
    if !matches!(language, "en" | "ur" | "auto") || audio.len() > 1194668 {
        return Err(problem(400));
    }
    let bytes = STANDARD.decode(audio).map_err(|_| problem(400))?;
    if bytes.len() % 2 != 0 || !(6400..=896000).contains(&bytes.len()) {
        return Err(problem(400));
    }
    if !bytes
        .chunks_exact(2)
        .any(|v| i16::from_le_bytes([v[0], v[1]]).unsigned_abs() > 128)
    {
        return Err(problem(422));
    }
    Ok(bytes)
}
pub async fn transcribe(audio: String, language: String) -> Result<Value> {
    let bytes = pcm(&audio, &language)?;
    let clipped = bytes
        .chunks_exact(2)
        .filter(|v| i16::from_le_bytes([v[0], v[1]]).unsigned_abs() >= 32760)
        .count()
        > bytes.len() / 100;
    let data = post(
        &format!("speech?lang={language}"),
        bytes,
        "application/octet-stream",
    )
    .await?;
    Ok(json!({"text":words(&data)?,"review":clipped||data["review"].as_bool().unwrap_or(true)}))
}
pub async fn run(
    prompt: String,
    mut labels: Vec<String>,
    pixels: Option<Vec<u8>>,
    menu: Option<&crate::route::Menu>,
) -> Result<Action> {
    if menu.is_some() {
        labels.retain(|s| s.starts_with("Visible text:"));
    }
    if pixels.as_ref().is_some_and(|p| p.len() > 2625000) {
        return Err(problem(413));
    }
    let body = json!({"prompt":prompt,"labels":labels,"image":pixels.map(|v|STANDARD.encode(v)),
        "choices":menu.map(|m|m.choices())});
    let bytes = serde_json::to_vec(&body).map_err(|_| problem(400))?;
    let response = post("plan", bytes, "application/json").await?;
    Ok(Action::Answer {
        text: words(&response)?,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_valid_complete_speech_is_sent() {
        for n in [6400, 64000, 896000] {
            let input = vec![42; n];
            assert_eq!(pcm(&STANDARD.encode(&input), "ur").unwrap(), input);
        }
        for n in [0, 6398, 6401, 896002] {
            assert!(pcm(&STANDARD.encode(vec![42; n]), "auto").is_err());
        }
        assert!(pcm(&STANDARD.encode(vec![0; 32000]), "en").is_err());
        assert!(pcm(&STANDARD.encode(vec![42; 32000]), "en&x=y").is_err());
    }
    #[test]
    fn malformed_results_cannot_execute() {
        for v in [
            json!({"kind":"launch"}),
            json!({"text":" "}),
            json!({"text":false}),
            json!({"text":"x".repeat(6001)}),
        ] {
            assert!(words(&v).is_err());
        }
    }
    #[cfg(windows)]
    #[test]
    fn synthetic_online_voice_and_window() {
        use crate::{core::WindowOp, route::Request};
        if std::env::var_os("GITHUB_ACTIONS").is_none()
            || std::env::var_os("DEFRI_ONLINE_CHECK").is_none()
        {
            return;
        }
        let wav = std::path::PathBuf::from(std::env::var_os("DEFRI_TEST_WAV").unwrap());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _desktop = crate::desktop::DESKTOP_TEST
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for ext in [
            "wav",
            "window.wav",
            "browser.wav",
            "negative.wav",
            "maximize.wav",
        ] {
            let data = std::fs::read(wav.with_extension(ext)).unwrap();
            let i = data.windows(4).position(|w| w == b"data").unwrap() + 8;
            let start = Instant::now();
            let v = runtime
                .block_on(transcribe(STANDARD.encode(&data[i..]), "en".into()))
                .unwrap();
            let s = words(&v).unwrap();
            println!(
                "Online {ext} {}ms {s:?} review={}",
                start.elapsed().as_millis(),
                v["review"]
            );
            let req = Request::new(&s);
            if ext == "negative.wav" {
                assert!(req.advisory());
                continue;
            }
            let actions = req.direct().unwrap().unwrap();
            match (ext, actions.as_slice()) {
                ("wav", [Action::Launch { app }]) if app == "Calculator" => (),
                (
                    "window.wav",
                    [Action::Window {
                        op: WindowOp::Minimize,
                    }],
                ) => {
                    assert_eq!(v["review"], false);
                    crate::desktop::window::exercise_minimize(WindowOp::Minimize).unwrap();
                }
                (
                    "maximize.wav",
                    [Action::Window {
                        op: WindowOp::Maximize,
                    }],
                ) => (),
                ("browser.wav", [Action::Browser { app, url }])
                    if app == "Brave" && url == "https://www.instagram.com/" =>
                {
                    ()
                }
                _ => panic!("Unexpected synthetic command {s:?} {actions:?}"),
            }
        }
        let menu = crate::route::Menu::new(&[]);
        let Action::Answer { text } = runtime
            .block_on(run("maximize the window".into(), vec![], None, Some(&menu)))
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(
            menu.parse(&text).unwrap(),
            vec![Action::Window {
                op: WindowOp::Maximize
            }]
        );
    }
}
