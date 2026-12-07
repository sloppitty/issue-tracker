use crate::{ai, AppState};
use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use shared::*;
use sqlx::{FromRow, PgPool};
use std::collections::HashMap;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/projects", get(list_projects).post(create_project))
        .route("/projects/{slug}", get(get_project).patch(update_project).delete(delete_project))
        .route("/projects/{slug}/brief", get(project_brief))
        .route("/projects/{slug}/items", get(list_items).post(create_item))
        .route("/projects/{slug}/summary/refresh", post(refresh_summary_handler))
        .route("/projects/{slug}/draft", post(draft))
        .route("/projects/{slug}/release", post(release_handler))
        .route("/brief", get(brief_lookup))
        .route("/items/{id}", get(get_item).patch(update_item).delete(delete_item))
        .route("/items/{id}/promote", post(promote_item))
        .route("/items/{id}/events", post(create_event))
        .route("/items/{id}/links", post(create_link))
        .route("/items/{id}/links/{to_id}/{relation}", delete(delete_link))
}

// ---------- errors ----------

pub struct ApiError(StatusCode, String);

type ApiResult<T> = Result<T, ApiError>;

fn bad_request(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, msg.into())
}

fn not_found() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "not found".into())
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        if let sqlx::Error::RowNotFound = e {
            return not_found();
        }
        if let Some(db) = e.as_database_error() {
            match db.code().as_deref() {
                Some("23505") => return ApiError(StatusCode::CONFLICT, "already exists".into()),
                Some("23503") => return bad_request("referenced record does not exist"),
                Some("23514") => return bad_request(format!("invalid value: {}", db.message())),
                _ => {}
            }
        }
        eprintln!("db error: {e}");
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "internal error".into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

// ---------- loading ----------

#[derive(FromRow)]
struct ProjectRow {
    slug: String,
    name: String,
    repo: String,
    host: String,
    version: String,
    next_version: String,
    focus: String,
    summary: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ItemRow {
    id: i64,
    project_slug: String,
    item_type: String,
    status: String,
    priority: String,
    parent_id: Option<i64>,
    title: String,
    body: String,
    agent: String,
    machine: String,
    model: String,
    pr_urls: Vec<String>,
    done_at: Option<DateTime<Utc>>,
    released_in: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct EventRow {
    id: i64,
    item_id: i64,
    actor: String,
    machine: String,
    model: String,
    body: String,
    created_at: DateTime<Utc>,
}

impl From<EventRow> for EventDto {
    fn from(r: EventRow) -> Self {
        EventDto {
            id: r.id,
            item_id: r.item_id,
            actor: r.actor,
            machine: r.machine,
            model: r.model,
            body: r.body,
            created_at: r.created_at,
        }
    }
}

impl From<ItemRow> for ItemDto {
    fn from(r: ItemRow) -> Self {
        ItemDto {
            id: r.id,
            project_slug: r.project_slug,
            item_type: r.item_type,
            status: r.status,
            priority: r.priority,
            parent_id: r.parent_id,
            title: r.title,
            body: r.body,
            agent: r.agent,
            machine: r.machine,
            model: r.model,
            created_at: r.created_at,
            updated_at: r.updated_at,
            links: vec![],
            events: vec![],
            pr_urls: r.pr_urls,
            done_at: r.done_at,
            released_in: r.released_in,
        }
    }
}

/// The newest note/event per project: `(slug, at, item title)`.
type LastEvent = (String, DateTime<Utc>, String);

async fn last_events(db: &PgPool, slug: Option<&str>) -> sqlx::Result<HashMap<String, (DateTime<Utc>, String)>> {
    let rows: Vec<LastEvent> = sqlx::query_as(
        "SELECT DISTINCT ON (i.project_slug) i.project_slug, e.created_at, i.title
         FROM events e JOIN items i ON i.id = e.item_id
         WHERE $1::text IS NULL OR i.project_slug = $1
         ORDER BY i.project_slug, e.created_at DESC, e.id DESC",
    )
    .bind(slug)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|(s, at, title)| (s, (at, title))).collect())
}

/// Builds a project DTO with stats computed from its items. `last_event` is the project's
/// newest event; item edits that write no event are covered by `updated_at`.
fn project_dto(r: ProjectRow, items: &[ItemDto], last_event: Option<(DateTime<Utc>, String)>) -> ProjectDto {
    let (mut last_activity, mut last_item) = last_event.unwrap_or((r.created_at, String::new()));
    if let Some(i) = items.iter().max_by_key(|i| i.updated_at).filter(|i| i.updated_at > last_activity) {
        (last_activity, last_item) = (i.updated_at, i.title.clone());
    }
    let since = Utc::now() - chrono::Duration::hours(RECENT_HOURS);
    let mut p = ProjectDto {
        slug: r.slug,
        name: r.name,
        repo: r.repo,
        host: r.host,
        version: r.version,
        next_version: r.next_version,
        focus: r.focus,
        summary: r.summary,
        created_at: r.created_at,
        updated_at: r.updated_at,
        stats: project_stats(items),
        last_activity,
        last_item,
    };
    p.stats.done_recent =
        items.iter().filter(|i| i.item_type != "goal" && i.status == "done" && i.updated_at > since).count() as i64;
    p.stats.approx_brief_tokens = estimate_tokens(&format_brief(&p, items));
    p
}

const PROJECT_COLS: &str =
    "slug, name, repo, host, version, next_version, focus, summary, created_at, updated_at";
const ITEM_COLS: &str =
    "id, project_slug, item_type, status, priority, parent_id, title, body, agent, machine, model, pr_urls, done_at, released_in, created_at, updated_at";

#[derive(Deserialize, Default)]
struct ItemFilter {
    status: Option<String>,
    item_type: Option<String>,
    q: Option<String>,
}

async fn fetch_items(db: &PgPool, slug: Option<&str>, f: &ItemFilter) -> sqlx::Result<Vec<ItemDto>> {
    let sql = format!(
        "SELECT {ITEM_COLS} FROM items
         WHERE ($1::text IS NULL OR project_slug = $1)
           AND ($2::text IS NULL OR status = $2)
           AND ($3::text IS NULL OR item_type = $3)
           AND ($4::text IS NULL OR title ILIKE '%' || $4 || '%' OR body ILIKE '%' || $4 || '%')
         ORDER BY id"
    );
    let rows: Vec<ItemRow> = sqlx::query_as(&sql)
        .bind(slug)
        .bind(&f.status)
        .bind(&f.item_type)
        .bind(f.q.as_deref().filter(|q| !q.is_empty()))
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// Fills `links` and `events` for the given items in two queries.
async fn attach_details(db: &PgPool, items: &mut [ItemDto]) -> sqlx::Result<()> {
    let ids: Vec<i64> = items.iter().map(|i| i.id).collect();
    let links: Vec<(i64, i64, String)> = sqlx::query_as(
        "SELECT from_id, to_id, relation FROM item_links WHERE from_id = ANY($1) ORDER BY to_id, relation",
    )
    .bind(&ids)
    .fetch_all(db)
    .await?;
    let events: Vec<EventRow> = sqlx::query_as(
        "SELECT id, item_id, actor, machine, model, body, created_at FROM events WHERE item_id = ANY($1) ORDER BY id",
    )
    .bind(&ids)
    .fetch_all(db)
    .await?;

    let index: HashMap<i64, usize> = items.iter().enumerate().map(|(i, it)| (it.id, i)).collect();
    for (from, to_id, relation) in links {
        items[index[&from]].links.push(ItemLinkDto { to_id, relation });
    }
    for e in events {
        items[index[&e.item_id]].events.push(e.into());
    }
    Ok(())
}

async fn load_project(db: &PgPool, slug: &str) -> ApiResult<(ProjectDto, Vec<ItemDto>)> {
    let row: ProjectRow = sqlx::query_as(&format!("SELECT {PROJECT_COLS} FROM projects WHERE slug = $1"))
        .bind(slug)
        .fetch_one(db)
        .await?;
    let items = fetch_items(db, Some(slug), &ItemFilter::default()).await?;
    let last = last_events(db, Some(slug)).await?.remove(slug);
    Ok((project_dto(row, &items, last), items))
}

async fn load_item(db: &PgPool, id: i64) -> ApiResult<ItemDto> {
    let row: ItemRow = sqlx::query_as(&format!("SELECT {ITEM_COLS} FROM items WHERE id = $1"))
        .bind(id)
        .fetch_one(db)
        .await?;
    let mut items = [row.into()];
    attach_details(db, &mut items).await?;
    let [item] = items;
    Ok(item)
}

async fn item_project(db: &PgPool, id: i64) -> ApiResult<String> {
    Ok(sqlx::query_scalar("SELECT project_slug FROM items WHERE id = $1")
        .bind(id)
        .fetch_one(db)
        .await?)
}

// ---------- projects ----------

async fn list_projects(State(st): State<AppState>) -> ApiResult<Json<Vec<ProjectDto>>> {
    let rows: Vec<ProjectRow> = sqlx::query_as(&format!("SELECT {PROJECT_COLS} FROM projects ORDER BY slug"))
        .fetch_all(&st.db)
        .await?;
    let mut by_project: HashMap<String, Vec<ItemDto>> = HashMap::new();
    for it in fetch_items(&st.db, None, &ItemFilter::default()).await? {
        by_project.entry(it.project_slug.clone()).or_default().push(it);
    }
    let mut last_events = last_events(&st.db, None).await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| {
                let items = by_project.remove(&r.slug).unwrap_or_default();
                let last = last_events.remove(&r.slug);
                project_dto(r, &items, last)
            })
            .collect(),
    ))
}

fn valid_slug(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
}

const MAX_NAME_CHARS: usize = 80;

/// Trims a project display name and rejects blank or overlong ones.
fn clean_name(name: &str) -> ApiResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(bad_request("name cannot be empty"));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(bad_request(format!("name must be at most {MAX_NAME_CHARS} characters")));
    }
    Ok(name.to_string())
}

async fn create_project(
    State(st): State<AppState>,
    Json(req): Json<CreateProject>,
) -> ApiResult<(StatusCode, Json<ProjectDto>)> {
    if !valid_slug(&req.slug) {
        return Err(bad_request("slug must match [a-z0-9-_]+"));
    }
    let name = req.name.as_deref().map(clean_name).transpose()?;
    sqlx::query(
        "INSERT INTO projects (slug, name, repo, host, version, next_version, focus, summary)
         VALUES ($1, $2, $3, $4, COALESCE($5, 'v0.1.0'), COALESCE($6, 'v0.2.0'), $7, $8)",
    )
    .bind(&req.slug)
    .bind(name.unwrap_or_else(|| req.slug.clone()))
    .bind(req.repo.as_deref().map(normalize_repo_url).unwrap_or_default())
    .bind(req.host.unwrap_or_default())
    .bind(&req.version)
    .bind(req.next_version.or_else(|| req.version.as_deref().and_then(|v| default_next_version(v, None))))
    .bind(req.focus.unwrap_or_default())
    .bind(req.summary.unwrap_or_default())
    .execute(&st.db)
    .await?;
    st.notify(&req.slug);
    spawn_version_sync(&st, &req.slug);
    let (p, _) = load_project(&st.db, &req.slug).await?;
    Ok((StatusCode::CREATED, Json(p)))
}

async fn get_project(State(st): State<AppState>, Path(slug): Path<String>) -> ApiResult<Json<ProjectDto>> {
    Ok(Json(load_project(&st.db, &slug).await?.0))
}

async fn update_project(
    State(st): State<AppState>,
    Path(slug): Path<String>,
    Json(req): Json<UpdateProject>,
) -> ApiResult<Json<ProjectDto>> {
    let name = req.name.as_deref().map(clean_name).transpose()?;
    let (old_version, old_next): (String, String) =
        sqlx::query_as("SELECT version, next_version FROM projects WHERE slug = $1")
            .bind(&slug)
            .fetch_one(&st.db)
            .await?;
    let next_version = req.next_version.or_else(|| {
        let v = req.version.as_deref().filter(|v| *v != old_version)?;
        default_next_version(v, Some(&old_next))
    });
    sqlx::query(
        "UPDATE projects SET name = COALESCE($2, name), repo = COALESCE($3, repo), host = COALESCE($4, host),
           version = COALESCE($5, version), next_version = COALESCE($6, next_version),
           focus = COALESCE($7, focus), summary = COALESCE($8, summary), updated_at = now()
         WHERE slug = $1",
    )
    .bind(&slug)
    .bind(name)
    .bind(req.repo.as_deref().map(normalize_repo_url))
    .bind(req.host)
    .bind(&req.version)
    .bind(next_version)
    .bind(req.focus)
    .bind(req.summary)
    .execute(&st.db)
    .await?;
    if let Some(v) = req.version.as_deref().filter(|v| is_newer_version(v, &old_version)) {
        // `trk version` after a release ships whatever was on main, as `trk release` would.
        record_release(&st.db, &slug, v.trim(), "human", "", "").await?;
    }
    st.notify(&slug);
    if req.version.is_some_and(|v| v != old_version) {
        schedule_refresh(&st, &slug).await;
    }
    if req.repo.is_some() {
        spawn_version_sync(&st, &slug);
    }
    Ok(Json(load_project(&st.db, &slug).await?.0))
}

/// Pulls the latest GitHub release for a project now rather than on the next watcher tick.
fn spawn_version_sync(st: &AppState, slug: &str) {
    let (st, slug) = (st.clone(), slug.to_string());
    tokio::spawn(async move { crate::prs::sync_versions(&st, Some(&slug)).await });
}

async fn delete_project(State(st): State<AppState>, Path(slug): Path<String>) -> ApiResult<StatusCode> {
    let res = sqlx::query("DELETE FROM projects WHERE slug = $1").bind(&slug).execute(&st.db).await?;
    if res.rows_affected() == 0 {
        return Err(not_found());
    }
    st.notify(&slug);
    Ok(StatusCode::NO_CONTENT)
}

// ---------- briefs ----------

#[derive(Deserialize)]
struct BriefQuery {
    format: Option<String>,
    project: Option<String>,
    repo: Option<String>,
}

async fn build_brief(db: &PgPool, slug: &str, json: bool) -> ApiResult<Response> {
    let (project, mut items) = load_project(db, slug).await?;
    let text = format_brief(&project, &items);
    if !json {
        return Ok(([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], text).into_response());
    }
    attach_details(db, &mut items).await?;
    let typical = serde_json::to_string(&serde_json::json!({ "project": &project, "items": &items }))
        .unwrap_or_default();
    Ok(Json(BriefResponse {
        project_slug: project.slug,
        approx_tokens: estimate_tokens(&text),
        typical_json_tokens: estimate_tokens(&typical),
        text,
    })
    .into_response())
}

async fn project_brief(
    State(st): State<AppState>,
    Path(slug): Path<String>,
    Query(q): Query<BriefQuery>,
) -> ApiResult<Response> {
    build_brief(&st.db, &slug, q.format.as_deref() == Some("json")).await
}

async fn brief_lookup(State(st): State<AppState>, Query(q): Query<BriefQuery>) -> ApiResult<Response> {
    let slug = match (q.project.as_deref(), q.repo.as_deref()) {
        (Some(p), _) if !p.is_empty() => p.to_string(),
        (_, Some(r)) if !r.trim().is_empty() => {
            let repo = normalize_repo_url(r);
            sqlx::query_scalar(
                "SELECT slug FROM projects WHERE repo = $1 OR slug = $2
                 ORDER BY (repo = $1) DESC LIMIT 1",
            )
            .bind(&repo)
            .bind(r.trim())
            .fetch_optional(&st.db)
            .await?
            .ok_or_else(not_found)?
        }
        _ => return Err(bad_request("pass ?project=<slug> or ?repo=<url>")),
    };
    build_brief(&st.db, &slug, q.format.as_deref() == Some("json")).await
}

// ---------- items ----------

fn require_worker(actor: &str, machine: Option<&str>, model: Option<&str>) -> ApiResult<(String, String)> {
    let machine = machine
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| bad_request("machine is required"))?;
    let model = model.map(str::trim).unwrap_or("");
    if actor != "human" && model.is_empty() {
        return Err(bad_request("model is required for non-human actors"));
    }
    Ok((machine.to_string(), model.to_string()))
}

async fn list_items(
    State(st): State<AppState>,
    Path(slug): Path<String>,
    Query(f): Query<ItemFilter>,
) -> ApiResult<Json<Vec<ItemDto>>> {
    let mut items = fetch_items(&st.db, Some(&slug), &f).await?;
    attach_details(&st.db, &mut items).await?;
    Ok(Json(items))
}

async fn create_item(
    State(st): State<AppState>,
    Path(slug): Path<String>,
    Json(req): Json<CreateItem>,
) -> ApiResult<(StatusCode, Json<ItemDto>)> {
    if req.title.trim().is_empty() {
        return Err(bad_request("title is required"));
    }
    let agent = req.agent.unwrap_or_else(|| "human".into());
    let (machine, model) = require_worker(&agent, req.machine.as_deref(), req.model.as_deref())?;
    let mut tx = st.db.begin().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO items (project_slug, item_type, status, priority, parent_id, title, body, agent, machine, model)
         VALUES ($1, $2, COALESCE($3, 'todo'), COALESCE($4, 'p2'), $5, $6, $7, $8, $9, $10) RETURNING id",
    )
    .bind(&slug)
    .bind(&req.item_type)
    .bind(req.status)
    .bind(req.priority)
    .bind(req.parent_id)
    .bind(req.title.trim())
    .bind(req.body.unwrap_or_default())
    .bind(&agent)
    .bind(&machine)
    .bind(&model)
    .fetch_one(&mut *tx)
    .await?;
    for l in &req.links {
        sqlx::query("INSERT INTO item_links (from_id, to_id, relation) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
            .bind(id)
            .bind(l.to_id)
            .bind(&l.relation)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO events (item_id, actor, machine, model, body) VALUES ($1, $2, $3, $4, $5)")
        .bind(id)
        .bind(&agent)
        .bind(&machine)
        .bind(&model)
        .bind(format!("created {}", req.item_type))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    st.notify(&slug);
    Ok((StatusCode::CREATED, Json(load_item(&st.db, id).await?)))
}

async fn get_item(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<ItemDto>> {
    Ok(Json(load_item(&st.db, id).await?))
}

async fn update_item(
    State(st): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateItem>,
) -> ApiResult<Json<ItemDto>> {
    if req.parent_id == Some(id) {
        return Err(bad_request("item cannot be its own parent"));
    }
    if req.title.as_deref().is_some_and(|t| t.trim().is_empty()) {
        return Err(bad_request("title cannot be empty"));
    }
    let actor = req.agent.as_deref().unwrap_or("human");
    let (machine, model) = require_worker(actor, req.machine.as_deref(), req.model.as_deref())?;
    let mut pr_urls = req.pr_urls.map(|urls| clean_pr_urls(&urls)).transpose()?;
    let release = req.released_in.as_deref().map(str::trim);
    let mut tx = st.db.begin().await?;
    let (old_status, slug, old_prs, old_release): (String, String, Vec<String>, Option<String>) =
        sqlx::query_as("SELECT status, project_slug, pr_urls, released_in FROM items WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    if release.is_some() && req.status.as_deref().unwrap_or(&old_status) != "done" {
        return Err(bad_request("only done items can be marked as released"));
    }
    // `trk set <id> review "<PR url>"`: the note is where agents put the PR, so watch it.
    if req.status.as_deref() == Some("review") && pr_urls.is_none() {
        let found = req.note.as_deref().map(find_github_prs).unwrap_or_default();
        if found.iter().any(|u| !old_prs.contains(u)) {
            let mut all = old_prs.clone();
            all.extend(found.into_iter().filter(|u| !old_prs.contains(u)));
            pr_urls = Some(all);
        }
    }
    sqlx::query(
        "UPDATE items SET item_type = COALESCE($2, item_type), status = COALESCE($3, status),
           priority = COALESCE($4, priority),
           parent_id = CASE WHEN $5 THEN NULL ELSE COALESCE($6, parent_id) END,
           title = COALESCE($7, title), body = COALESCE($8, body), agent = $9,
           machine = $10, model = $11, pr_urls = COALESCE($12, pr_urls),
           released_in = CASE WHEN $13::text IS NULL THEN released_in ELSE NULLIF($13, '') END,
           updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(req.item_type)
    .bind(&req.status)
    .bind(req.priority)
    .bind(req.clear_parent)
    .bind(req.parent_id)
    .bind(req.title.as_deref().map(str::trim))
    .bind(req.body)
    .bind(actor)
    .bind(&machine)
    .bind(&model)
    .bind(&pr_urls)
    .bind(release)
    .execute(&mut *tx)
    .await?;

    let new_status = req.status.filter(|s| *s != old_status);
    let mut events = Vec::new();
    if let Some(s) = &new_status {
        events.push(format!("status {old_status} -> {s}"));
    }
    // The note goes right after the status event: the dashboard reads a blocked reason from there.
    if let Some(n) = req.note.filter(|n| !n.trim().is_empty()) {
        events.push(n);
    }
    if let Some(r) = release.filter(|r| old_release.as_deref().unwrap_or("") != *r) {
        events.push(if r.is_empty() { "moved back to main (unreleased)".into() } else { format!("shipped in {r}") });
    }
    let prs_added = pr_urls.as_ref().is_some_and(|new| new.iter().any(|u| !old_prs.contains(u)));
    if let Some(new) = pr_urls.as_ref().filter(|new| **new != old_prs) {
        events.push(if new.is_empty() { "PR links cleared".into() } else { format!("watching PRs: {}", new.join(" ")) });
    }
    for body in events {
        sqlx::query("INSERT INTO events (item_id, actor, machine, model, body) VALUES ($1, $2, $3, $4, $5)")
            .bind(id)
            .bind(actor)
            .bind(&machine)
            .bind(&model)
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    st.notify(&slug);

    if new_status.as_deref() == Some("done") {
        schedule_refresh(&st, &slug).await;
    }
    if prs_added {
        // Check right away so an already-merged PR closes the item without waiting a poll.
        let st = st.clone();
        tokio::spawn(async move { crate::prs::check(&st, Some(id)).await });
    }
    Ok(Json(load_item(&st.db, id).await?))
}

async fn promote_item(
    State(st): State<AppState>,
    Path(id): Path<i64>,
    body: Option<Json<PromoteItem>>,
) -> ApiResult<(StatusCode, Json<ItemDto>)> {
    let req = body.map(|Json(r)| r).unwrap_or_default();
    if req.title.as_deref().is_some_and(|t| t.trim().is_empty()) {
        return Err(bad_request("title cannot be empty"));
    }
    let actor = req.agent.unwrap_or_else(|| "human".into());
    let (machine, model) = require_worker(&actor, req.machine.as_deref(), req.model.as_deref())?;
    let mut tx = st.db.begin().await?;
    let (slug, item_type, old_status, old_priority, old_title, old_body): (
        String,
        String,
        String,
        String,
        String,
        String,
    ) = sqlx::query_as(
        "SELECT project_slug, item_type, status, priority, title, body FROM items WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;

    if item_type != "idea" {
        return Err(bad_request("only ideas can be promoted"));
    }

    let title = req.title.as_deref().map(str::trim).unwrap_or(&old_title);
    let body = req.body.as_deref().unwrap_or(&old_body);
    let priority = req.priority.as_deref().unwrap_or(&old_priority);

    let new_id: i64 = sqlx::query_scalar(
        "INSERT INTO items (project_slug, item_type, status, priority, parent_id, title, body, agent, machine, model)
         VALUES ($1, 'feature', 'todo', $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(&slug)
    .bind(priority)
    .bind(id)
    .bind(title)
    .bind(body)
    .bind(&actor)
    .bind(&machine)
    .bind(&model)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("INSERT INTO events (item_id, actor, machine, model, body) VALUES ($1, $2, $3, $4, $5)")
        .bind(new_id)
        .bind(&actor)
        .bind(&machine)
        .bind(&model)
        .bind(format!("created feature (promoted from #{id})"))
        .execute(&mut *tx)
        .await?;

    sqlx::query("UPDATE items SET status = 'done', agent = $2, machine = $3, model = $4, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(&actor)
        .bind(&machine)
        .bind(&model)
        .execute(&mut *tx)
        .await?;

    if old_status != "done" {
        sqlx::query("INSERT INTO events (item_id, actor, machine, model, body) VALUES ($1, $2, $3, $4, $5)")
            .bind(id)
            .bind(&actor)
            .bind(&machine)
            .bind(&model)
            .bind(format!("status {old_status} -> done"))
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO events (item_id, actor, machine, model, body) VALUES ($1, $2, $3, $4, $5)")
        .bind(id)
        .bind(&actor)
        .bind(&machine)
        .bind(&model)
        .bind(format!("promoted to feature #{new_id}"))
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    st.notify(&slug);
    Ok((StatusCode::CREATED, Json(load_item(&st.db, new_id).await?)))
}

async fn delete_item(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    let slug: String = sqlx::query_scalar("DELETE FROM items WHERE id = $1 RETURNING project_slug")
        .bind(id)
        .fetch_one(&st.db)
        .await?;
    st.notify(&slug);
    Ok(StatusCode::NO_CONTENT)
}

async fn create_event(
    State(st): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<CreateEvent>,
) -> ApiResult<(StatusCode, Json<EventDto>)> {
    if req.body.trim().is_empty() {
        return Err(bad_request("body is required"));
    }
    let actor = req.actor.as_deref().unwrap_or("human");
    let (machine, model) = require_worker(actor, req.machine.as_deref(), req.model.as_deref())?;
    let slug = item_project(&st.db, id).await?;
    let row: EventRow = sqlx::query_as(
        "INSERT INTO events (item_id, actor, machine, model, body) VALUES ($1, $2, $3, $4, $5)
         RETURNING id, item_id, actor, machine, model, body, created_at",
    )
    .bind(id)
    .bind(actor)
    .bind(&machine)
    .bind(&model)
    .bind(req.body.trim())
    .fetch_one(&st.db)
    .await
    .map_err(|e| match ApiError::from(e) {
        ApiError(StatusCode::BAD_REQUEST, _) => not_found(),
        other => other,
    })?;
    st.notify(&slug);
    Ok((StatusCode::CREATED, Json(row.into())))
}

async fn create_link(
    State(st): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<ItemLinkDto>,
) -> ApiResult<(StatusCode, Json<ItemLinkDto>)> {
    if req.to_id == id {
        return Err(bad_request("item cannot link to itself"));
    }
    let slug = item_project(&st.db, id).await?;
    sqlx::query("INSERT INTO item_links (from_id, to_id, relation) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(req.to_id)
        .bind(&req.relation)
        .execute(&st.db)
        .await?;
    st.notify(&slug);
    Ok((StatusCode::CREATED, Json(req)))
}

async fn delete_link(
    State(st): State<AppState>,
    Path((id, to_id, relation)): Path<(i64, i64, String)>,
) -> ApiResult<StatusCode> {
    let slug = item_project(&st.db, id).await?;
    let res = sqlx::query("DELETE FROM item_links WHERE from_id = $1 AND to_id = $2 AND relation = $3")
        .bind(id)
        .bind(to_id)
        .bind(relation)
        .execute(&st.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(not_found());
    }
    st.notify(&slug);
    Ok(StatusCode::NO_CONTENT)
}

// ---------- releases ----------

/// Marks every item on main as shipped in `tag` and logs it on each. Returns their ids.
pub(crate) async fn record_release(
    db: &PgPool,
    slug: &str,
    tag: &str,
    actor: &str,
    machine: &str,
    model: &str,
) -> sqlx::Result<Vec<i64>> {
    let mut tx = db.begin().await?;
    let ids: Vec<i64> = sqlx::query_scalar(
        "UPDATE items SET released_in = $2
         WHERE project_slug = $1 AND status = 'done' AND done_at IS NOT NULL AND released_in IS NULL
         RETURNING id",
    )
    .bind(slug)
    .bind(tag)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO events (item_id, actor, machine, model, body)
         SELECT unnest($1::bigint[]), $2, $3, $4, $5",
    )
    .bind(&ids)
    .bind(actor)
    .bind(machine)
    .bind(model)
    .bind(format!("shipped in {tag}"))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ids)
}

async fn release_handler(
    State(st): State<AppState>,
    Path(slug): Path<String>,
    Json(req): Json<ReleaseRequest>,
) -> ApiResult<Json<ReleaseResponse>> {
    let tag = req.tag.trim();
    if tag.is_empty() || tag.chars().any(char::is_whitespace) {
        return Err(bad_request("tag must be a single word, like v1.2.0"));
    }
    let actor = req.agent.as_deref().unwrap_or("human");
    let (machine, model) = require_worker(actor, req.machine.as_deref(), req.model.as_deref())?;
    let (version, next): (String, String) =
        sqlx::query_as("SELECT version, next_version FROM projects WHERE slug = $1")
            .bind(&slug)
            .fetch_one(&st.db)
            .await?;
    let shipped = record_release(&st.db, &slug, tag, actor, &machine, &model).await?;
    if is_newer_version(tag, &version) {
        let next = default_next_version(tag, Some(&next)).unwrap_or(next);
        sqlx::query("UPDATE projects SET version = $2, next_version = $3, updated_at = now() WHERE slug = $1")
            .bind(&slug)
            .bind(tag)
            .bind(next)
            .execute(&st.db)
            .await?;
    }
    st.notify(&slug);
    if !shipped.is_empty() {
        schedule_refresh(&st, &slug).await;
    }
    Ok(Json(ReleaseResponse { project: load_project(&st.db, &slug).await?.0, shipped }))
}

/// Validates and canonicalizes PR links. GitHub only: that is the host the watcher can ask.
fn clean_pr_urls(urls: &[String]) -> ApiResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for u in urls.iter().map(|u| u.trim()).filter(|u| !u.is_empty()) {
        let (o, r, n) = parse_github_pr(u)
            .ok_or_else(|| bad_request(format!("not a GitHub pull request URL: {u}")))?;
        let url = format!("https://github.com/{o}/{r}/pull/{n}");
        if !out.contains(&url) {
            out.push(url);
        }
    }
    Ok(out)
}

// ---------- AI ----------

/// Regenerates `projects.summary`. Without AI (or on failure) it saves a deterministic
/// summary when `allow_fallback`, otherwise leaves the summary untouched.
async fn refresh_summary(
    st: &AppState,
    slug: &str,
    allow_fallback: bool,
) -> ApiResult<SummaryRefreshResponse> {
    let (mut project, items) = load_project(&st.db, slug).await?;
    project.summary.clear(); // don't feed the stale summary back to the model
    let brief = format_brief(&project, &items);
    let (summary, ai_used, warning) = match st.ai.chat(ai::SUMMARY_PROMPT, &brief).await {
        Ok(text) => (text, true, None),
        Err(e) if allow_fallback => (ai::fallback_summary(&project), false, Some(e)),
        Err(e) => return Err(ApiError(StatusCode::BAD_GATEWAY, e)),
    };
    sqlx::query("UPDATE projects SET summary = $2, updated_at = now() WHERE slug = $1")
        .bind(slug)
        .bind(&summary)
        .execute(&st.db)
        .await?;
    st.notify(slug);
    let (project, _) = load_project(&st.db, slug).await?;
    Ok(SummaryRefreshResponse { project, ai_used, warning })
}

async fn refresh_summary_handler(
    State(st): State<AppState>,
    Path(slug): Path<String>,
) -> ApiResult<Json<SummaryRefreshResponse>> {
    Ok(Json(refresh_summary(&st, &slug, true).await?))
}

/// Debounced background refresh: each call restarts the project's timer (the summary delay setting).
pub(crate) async fn schedule_refresh(st: &AppState, slug: &str) {
    if !st.ai.enabled() {
        return;
    }
    let (task_st, task_slug) = (st.clone(), slug.to_string());
    let handle = tokio::spawn(async move {
        tokio::time::sleep(task_st.ai.summary_delay()).await;
        if let Err(ApiError(code, msg)) = refresh_summary(&task_st, &task_slug, false).await {
            eprintln!("background summary refresh for {task_slug} failed: {code} {msg}");
        }
    });
    if let Some(prev) = st.refreshes.lock().await.insert(slug.to_string(), handle) {
        prev.abort();
    }
}

async fn draft(
    State(st): State<AppState>,
    Path(slug): Path<String>,
    Json(req): Json<DraftRequest>,
) -> ApiResult<Json<DraftResponse>> {
    if req.raw_text.trim().is_empty() {
        return Err(bad_request("raw_text is required"));
    }
    let (project, items) = load_project(&st.db, &slug).await?;
    let parents: Vec<&ItemDto> = items
        .iter()
        .filter(|i| matches!(i.item_type.as_str(), "goal" | "feature" | "idea") && i.status != "done")
        .collect();
    let parent_ids: Vec<i64> = parents.iter().map(|i| i.id).collect();

    let mut prompt = format!("Project: {} ({})\nExisting goals/features/ideas:\n", project.name, project.slug);
    for p in &parents {
        prompt.push_str(&format!("#{} [{}] {}\n", p.id, p.item_type, p.title));
    }
    if parents.is_empty() {
        prompt.push_str("(none)\n");
    }
    prompt.push_str("\nNotes:\n");
    prompt.push_str(&req.raw_text);

    let warning = match st.ai.chat(ai::DRAFT_PROMPT, &prompt).await {
        Ok(reply) => match ai::parse_draft_json(&reply, &parent_ids) {
            Some(proposals) => return Ok(Json(DraftResponse { proposals, ai_used: true, warning: None })),
            None => "AI reply was not a valid JSON proposal array".to_string(),
        },
        Err(e) => e,
    };
    Ok(Json(DraftResponse {
        proposals: ai::heuristic_draft(&req.raw_text),
        ai_used: false,
        warning: Some(warning),
    }))
}

#[cfg(test)]
mod tests {
    use super::{clean_name, clean_pr_urls, require_worker, valid_slug, MAX_NAME_CHARS};

    #[test]
    fn cleans_pr_urls() {
        let urls = ["https://github.com/o/r/pull/3/files".into(), " ".into(), "https://github.com/o/r/pull/3".into()];
        assert_eq!(clean_pr_urls(&urls).ok(), Some(vec!["https://github.com/o/r/pull/3".to_string()]));
        assert!(clean_pr_urls(&["https://example.com/x".into()]).is_err());
    }

    #[test]
    fn validates_slugs() {
        assert!(valid_slug("my-proj_2"));
        assert!(!valid_slug(""));
        assert!(!valid_slug("My-Proj"));
        assert!(!valid_slug("a/b"));
    }

    #[test]
    fn cleans_project_names() {
        assert_eq!(clean_name("  Issue Tracker \n").ok().as_deref(), Some("Issue Tracker"));
        assert!(clean_name("").is_err());
        assert!(clean_name(" \t ").is_err());
        assert!(clean_name(&"é".repeat(MAX_NAME_CHARS)).is_ok());
        assert!(clean_name(&"x".repeat(MAX_NAME_CHARS + 1)).is_err());
    }

    #[test]
    fn requires_machine_and_model() {
        assert_eq!(
            require_worker("agent", Some(" vps-1 "), Some(" claude-opus-4 ")).ok(),
            Some(("vps-1".into(), "claude-opus-4".into()))
        );
        assert_eq!(require_worker("human", Some("web"), None).ok(), Some(("web".into(), String::new())));
        assert_eq!(require_worker("human", Some("web"), Some("  ")).ok(), Some(("web".into(), String::new())));
        assert!(require_worker("human", None, None).is_err());
        assert!(require_worker("agent", None, Some("claude")).is_err());
        assert!(require_worker("agent", Some("  "), Some("claude")).is_err());
        assert!(require_worker("agent", Some("vps-1"), None).is_err());
        assert!(require_worker("agent", Some("vps-1"), Some("")).is_err());
    }
}
