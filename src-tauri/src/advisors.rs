use super::*;
use std::time::Duration;

#[derive(Clone, Deserialize, Serialize, Debug)]
pub struct Reply {
    pub text: String,
    pub input: u64,
    pub output: u64,
    pub cached: u64,
    pub written: u64,
    pub cost: u64,
}
pub fn quote(model: &str, body: &str) -> Res<u64> {
    let rates = match model {
        "Claude" => (3750, 15000),
        "Gemini" => (250, 1500),
        "DeepSeek" => (300, 1200),
        "Ollama" => return Ok(0),
        _ => return Err("Unknown model".into()),
    };
    Ok(((body.len() as u64 + 1500) * rates.0 + 2048 * rates.1) * 110 / 100000 + 1)
}
fn parse(model: &str, r: &Value) -> Res<Reply> {
    let usage = &r["usage"];
    let number = |v: &Value| {
        v.as_u64()
            .filter(|v| *v <= 10_000_000)
            .ok_or("Usage unavailable")
    };
    let (text, input, output, cached, written, cost) = match model {
        "Claude" => {
            let i = number(&usage["input_tokens"])?;
            let o = number(&usage["output_tokens"])?;
            let hit = usage["cache_read_input_tokens"].as_u64().unwrap_or(0);
            let write = usage["cache_creation_input_tokens"].as_u64().unwrap_or(0);
            let text = r["content"]
                .as_array()
                .ok_or("Missing Claude content")?
                .iter()
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n");
            (
                text,
                i + hit + write,
                o,
                hit,
                write,
                (3000 * i + 15000 * o + 300 * hit + 3750 * write).div_ceil(1000),
            )
        }
        "Gemini" => {
            let u = &r["usageMetadata"];
            let i = number(&u["promptTokenCount"])?;
            let o = number(&u["totalTokenCount"])?.saturating_sub(i);
            let hit = u["cachedContentTokenCount"].as_u64().unwrap_or(0).min(i);
            let text = r["candidates"][0]["content"]["parts"]
                .as_array()
                .ok_or("Gemini · Missing content")?
                .iter()
                .filter(|v| v["thought"] != true)
                .filter_map(|v| v["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n");
            (
                text,
                i,
                o,
                hit,
                0,
                (250 * (i - hit) + 25 * hit + 1500 * o).div_ceil(1000),
            )
        }
        "DeepSeek" => {
            let i = number(&usage["prompt_tokens"])?;
            let o = number(&usage["completion_tokens"])?;
            let hit = usage["prompt_cache_hit_tokens"]
                .as_u64()
                .unwrap_or(0)
                .min(i);
            (
                r["choices"][0]["message"]["content"]
                    .as_str()
                    .unwrap_or_default()
                    .into(),
                i,
                o,
                hit,
                0,
                (300 * (i - hit) + 6 * hit + 1200 * o).div_ceil(1000),
            )
        }
        "Ollama" => (
            r["message"]["content"].as_str().unwrap_or_default().into(),
            r["prompt_eval_count"].as_u64().unwrap_or(0),
            r["eval_count"].as_u64().unwrap_or(0),
            0,
            0,
            0,
        ),
        _ => return Err("Unknown advisor".into()),
    };
    if text.trim().is_empty() {
        return Err("Empty response".into());
    }
    Ok(Reply {
        text,
        input,
        output,
        cached,
        written,
        cost,
    })
}
pub async fn request(model: &str, key: &str, body: &str, cache: bool) -> Res<Reply> {
    let builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(120));
    let c = if cfg!(test) || model == "Ollama" {
        builder.no_proxy()
    } else {
        builder
    }
    .build()
    .map_err(err)?;
    let req=match model{
 "Claude"=>{
 let mut payload=json!({"model":"claude-sonnet-4-6","max_tokens":2048,"messages":[{"role":"user","content":body}]});
 if cache && body.len()>18000{payload["cache_control"]=json!({"type":"ephemeral"})}
 c.post("https://api.anthropic.com/v1/messages").header("anthropic-version","2023-06-01").header("x-api-key",key).json(&payload)
 }
 "DeepSeek"=>c.post("https://api.deepseek.com/chat/completions").bearer_auth(key).json(&json!({"model":"deepseek-flash","max_tokens":2048,"thinking":{"type":"disabled"},"messages":[{"role":"user","content":body}]})),
 "Gemini"=>c.post("https://generativelanguage.googleapis.com/v1beta/models/gemini-3.1-flash-lite:generateContent").header("x-goog-api-key",key).json(&json!({"contents":[{"parts":[{"text":body}]}],"generationConfig":{"maxOutputTokens":2048}})),
 "Ollama"=>c.post("http://127.0.0.1:11434/api/chat").json(&json!({"model":key,"stream":false,"messages":[{"role":"user","content":body}],"options":{"num_predict":2048}})),
 _=>return Err("Unknown advisor".into())
 };
    let request = req
        .build()
        .map_err(|_| format!("{model} · Invalid request"))?;
    #[cfg(test)]
    let request = {
        let mut request = request;
        // Test binaries only connect to a loopback fixture, never a provider.
        let port = key.parse::<u16>().map_err(|_| "Missing test endpoint")?;
        *request.url_mut() = format!("http://127.0.0.1:{port}/").parse().unwrap();
        request
    };
    let resp = c
        .execute(request)
        .await
        .map_err(|_| format!("{model} · Network error"))?;
    if !resp.status().is_success() {
        return Err(format!("{model} · HTTP {}", resp.status()));
    }
    parse(
        model,
        &resp.json().await.map_err(|_| "Invalid API response")?,
    )
}
pub fn used(state: &Engine) -> Res<u64> {
    state.db.lock().unwrap().query_row("SELECT COALESCE(sum(coalesce(json_extract(data,'$.cost'),0)+coalesce(json_extract(data,'$.held'),0)),0) FROM jobs",[],|r|r.get(0)).map_err(err)
}
pub struct Ticket {
    hash: Option<String>,
    cached: Option<Reply>,
    pub price: u64,
}

impl Ticket {
    pub fn prepare(
        state: &Engine,
        project: &str,
        model: &str,
        key: &str,
        body: &str,
        cache: bool,
    ) -> Res<Self> {
        if key.trim().is_empty() || body.len() > 200000 {
            return Err(format!("{model} · Missing credential or context too large"));
        }
        let price = quote(model, body)?;
        let hash = cache.then(|| {
            editor::digest(format!(
                "v2:{project}:{model}:{}:{body}",
                if model == "Ollama" { key } else { "" }
            ))
        });
        if let Some(id) = &hash {
            let hit = state.db.lock().unwrap().query_row(
                "SELECT answer FROM reviews WHERE hash=?",
                [id],
                |r| r.get::<_, String>(0),
            );
            if let Ok(saved) = hit {
                let mut result: Reply = serde_json::from_str(&saved).map_err(err)?;
                result.cost = 0;
                result.cached = result.input;
                result.written = 0;
                result.output = 0;
                return Ok(Self {
                    hash,
                    cached: Some(result),
                    price: 0,
                });
            }
        }
        Ok(Self {
            hash,
            cached: None,
            price,
        })
    }
    pub(crate) fn cache_key(&self) -> Option<String> {
        self.hash.clone()
    }
    pub fn hit(&self) -> bool {
        self.cached.is_some()
    }
    pub async fn send(
        &self,
        model: &str,
        key: &str,
        body: &str,
        stop: &mut watch::Receiver<bool>,
    ) -> Res<Reply> {
        if *stop.borrow() {
            return Err("Cancelled before request".into());
        }
        if let Some(hit) = &self.cached {
            return Ok(hit.clone());
        }
        tokio::select! {r=request(model,key.trim(),body,self.hash.is_some())=>r,_=stop.changed()=>Err("Stopped".into())}
    }
    pub fn settle(&self, j: &mut Job, response: &Res<Reply>) {
        match response {
            Ok(r) => {
                j.cost += r.cost;
                j.held -= self.price;
            }
            Err(e)
                if e == "Cancelled before request"
                    || ["400", "401", "403", "404", "429"]
                        .iter()
                        .any(|c| e.contains(&format!("HTTP {c} "))) =>
            {
                j.held -= self.price
            }
            Err(_) => {} // Unknown outcome: retain only this request's reservation.
        }
    }
    pub fn remember(&self, state: &Engine, reply: &Reply) {
        if let Some(id) = &self.hash {
            if !self.hit() {
                let _ = state.db.lock().unwrap().execute(
                    "INSERT OR REPLACE INTO reviews VALUES(?,?)",
                    params![id, json!(reply).to_string()],
                );
            }
        }
    }
}

pub fn reserve(state: &Engine, j: &mut Job, total: u64, limit: u64) -> Res<()> {
    if total > 0 && used(state)?.saturating_add(total) > limit {
        return Err("Превышен бюджет / Budget exceeded".into());
    }
    j.held += total;
    Ok(())
}

pub async fn ask(
    state: &Engine,
    j: &mut Job,
    model: &str,
    key: &str,
    body: &str,
    limit: u64,
    cache: bool,
    stop: &mut watch::Receiver<bool>,
) -> Res<Reply> {
    if *stop.borrow() {
        return Err("Stopped".into());
    }
    let ticket = Ticket::prepare(state, &j.project, model, key, body, cache)?;
    reserve(state, j, ticket.price, limit)?;
    j.stage = "reviewing".into();
    j.error.clear();
    state.save(j, false)?;
    let response = ticket.send(model, key, body, stop).await;
    ticket.settle(j, &response);
    if let Ok(r) = &response {
        ticket.remember(state, r)
    }
    state.save(j, false)?;
    response
}
#[derive(Deserialize)]
pub struct Member {
    pub model: String,
    pub key: String,
}
#[tauri::command]
pub async fn consult(
    state: State<'_, Engine>,
    path: String,
    id: String,
    task: String,
    members: Vec<Member>,
    limit: u64,
    cache: bool,
) -> Res<String> {
    if !valid(&id)
        || task.trim().is_empty()
        || task.len() > 60000
        || members.is_empty()
        || members.len() > 4
    {
        return Err("Invalid council".into());
    }
    state.memory(&path)?;
    let (_lease, mut rx) = state.acquire(&id)?;
    let total = members
        .iter()
        .map(|m| quote(&m.model, &task))
        .collect::<Res<Vec<_>>>()?
        .iter()
        .sum::<u64>();
    if total > 0 && total + used(&state)? > limit {
        return Err("Недостаточно бюджета для всей команды / Insufficient budget".into());
    }
    let mut j = Job {
        id: id.clone(),
        project: path,
        mode: "council".into(),
        stage: "starting".into(),
        task,
        created: now(),
        payout: json!([]),
        ..Default::default()
    };
    state.save(&j, true)?;
    let body = j.task.clone();
    for member in members {
        let result = ask(
            &state,
            &mut j,
            &member.model,
            &member.key,
            &body,
            limit,
            cache,
            &mut rx,
        )
        .await;
        match result {
            Ok(r) => {
                j.tokens += r.input + r.output;
                j.cached += r.cached;
                j.answer += &format!("## {}\n\n{}\n\n", member.model, r.text);
                j.payout.as_array_mut().unwrap().push(json!({"model":member.model,"cost":r.cost,"input":r.input,"output":r.output,"cached":r.cached,"written":r.written}));
                state.save(&j, false)?;
            }
            Err(e) => {
                j.error = e;
                j.stage = if j.held > 0 { "unknown" } else { "error" }.into();
                state.save(&j, false)?;
                return Ok(id);
            }
        }
    }
    j.stage = "done".into();
    state.save(&j, false)?;
    Ok(id)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn reserve_and_cache() {
        let folder = tempfile::tempdir().unwrap();
        let e = Engine::open(folder.path().to_owned()).unwrap();
        let mut j = Job {
            project: "sample".into(),
            id: "test".into(),
            cost: 1000,
            ..Default::default()
        };
        e.save(&j, true).unwrap();
        let (_tx, mut stop) = watch::channel(false);
        let result = ask(
            &e, &mut j, "Claude", "fixture", "abc", 1000, true, &mut stop,
        )
        .await
        .unwrap_err();
        assert!(result.contains("Budget"));
        let hash = editor::digest("v2:sample:Claude::abc");
        let text=json!({"text":"cached answer","input":42,"output":12,"cached":0,"written":0,"cost":400}).to_string();
        e.db.lock()
            .unwrap()
            .execute("INSERT INTO reviews VALUES(?,?)", params![hash, text])
            .unwrap();
        let hit = ask(
            &e, &mut j, "Claude", "fixture", "abc", 1000, true, &mut stop,
        )
        .await
        .unwrap();
        assert_eq!((hit.cost, hit.cached), (0, 42));
        assert_eq!(used(&e).unwrap(), 1000);
    }
    #[test]
    fn only_uncertain_charges_remain_held() {
        let folder = tempfile::tempdir().unwrap();
        let e = Engine::open(folder.path().to_owned()).unwrap();
        let a = Ticket::prepare(&e, "project", "Claude", "example", "one", false).unwrap();
        let b = Ticket::prepare(&e, "project", "Gemini", "example", "two", false).unwrap();
        let mut j = Job::default();
        reserve(&e, &mut j, a.price + b.price, 100_000).unwrap();
        b.settle(&mut j, &Err("Stopped".into()));
        a.settle(
            &mut j,
            &Ok(Reply {
                text: "ok".into(),
                input: 10,
                output: 20,
                cached: 0,
                written: 0,
                cost: 330,
            }),
        );
        assert_eq!((j.cost, j.held), (330, b.price));
    }
    #[test]
    fn usage() {
        let r=parse("Claude",&json!({"usage":{"input_tokens":100,"cache_read_input_tokens":500,"cache_creation_input_tokens":100,"output_tokens":20},"content":[{"text":"fine"}]})).unwrap();
        assert_eq!((r.input, r.cost), (700, 1125));
        let r=parse("Gemini",&json!({"usageMetadata":{"promptTokenCount":1000,"totalTokenCount":1100},"candidates":[{"content":{"parts":[{"text":"ok"}]}}]})).unwrap();
        assert_eq!(r.cost, 400);
        let r=parse("DeepSeek",&json!({"usage":{"prompt_tokens":1000,"completion_tokens":100},"choices":[{"message":{"content":"ok"}}]})).unwrap();
        assert_eq!(r.cost, 420);
        assert!(parse("Claude", &json!({})).is_err());
    }
}
