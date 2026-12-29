//! `katai serve`: the start of the server, which takes the data folder's
//! lock, reads the logs and binds the listener, and the serving on the
//! listener until the owner stops it or a task of the event store panics. One
//! server serves one data folder (ADR-7, ADR-17).
//!
//! This file also has the router and the types of the requests and
//! responses.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::future::Future;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process;
use std::str::FromStr;
use std::sync::Arc;

use axum::extract::{Query, Request, State};
use axum::http::uri::Authority;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use url::{Host, Url};

use crate::adapter::{Capability, SubagentWaitMethod};
use crate::event::{AgentSession, StatusCorrection, WorkItemActivityRecorded};
use crate::event_store::messages::{
    AppendError, FailedTruncation, FindWorkUnitError, Stopped, TaskPanic, catch_task_panic,
    join_all_tasks, run_blocking,
};
use crate::event_store::{EventStore, start_event_store};
use crate::files::{
    FileError, HeldLock, KataiPaths, MainCheckoutPath, WorkUnitKey, parent_folder, plan_path,
    resolve_folder, server_record_path, try_lock, work_unit_folder, write_atomic,
};
use crate::log::{EventOrigin, KATAI_VERSION, LogError};
use crate::plan_header::{PlanReadError, read_plan_header};
use crate::programs::escape_control_characters;
use crate::read_model::{
    LoadedLogs, LogTruncation, MissingFileInLog, ReadModelError, StartReport,
    WorkUnitLifecycleState, WorkUnitSummary, load_logs,
};
use crate::repository_state::{BranchName, RepositoryState};
use crate::setting_sources::{SettingsChangeError, SettingsFileChanges, change_settings_files};
use crate::settings::{
    OwnerSettings, OwnerSettingsKey, SettingsFileError, host_and_port_of_url, parse_owner_settings,
    read_settings_file,
};
use crate::slug::Slug;
use crate::stage_calls::{StageCall, StageCallError, find_work_unit_by_number};
use crate::stage_registry::{StageLookupError, find_stage};
use crate::stage_settings::{
    LayeredSettings, ScopedSettingAssignment, SettingAssignmentError, SettingsUpdate,
    parse_setting_assignments,
};
use crate::status_correction::{StatusCorrectionError, correct_status};
use crate::url_host::{UrlHost, parse_url_host};
use crate::work_item_activity::{
    WorkItemActivityError, check_session_holds_work_unit, record_work_item_activity,
};
use crate::work_unit_change::WorkUnitChanges;

#[cfg(test)]
pub(crate) mod tests;

/// What the server writes into `server.json` after the bind, so that a
/// command can find a server that listens elsewhere than the settings say.
/// The record stays after the server stops or crashes, so it may name a
/// server that no longer runs.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ServerRecord {
    process_id: u32,
    pub(crate) address: SocketAddr,
    pub(crate) version: String,
}

/// What a command sends to the greeting: its katai version (ADR-7).
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct HelloRequest {
    pub(crate) version: String,
}

/// The response to the greeting: the text of the path of the data folder
/// that the server serves, and its katai version.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct HelloResponse {
    pub(crate) data_folder: String,
    pub(crate) version: String,
}

/// Answers a command's greeting with the data folder that the server
/// serves, which the event store `store` keeps, and its katai version (ADR-7).
async fn hello(
    State(store): State<Arc<EventStore>>,
    Json(_): Json<HelloRequest>,
) -> Json<HelloResponse> {
    // The request is parsed so that a body without the command's version
    // is refused, and no answer depends on the version yet.
    Json(HelloResponse {
        // serde writes no path that is not UTF-8 as JSON, so the answer
        // carries the path's text. A command makes the text of its own path
        // the same way before it compares the two.
        data_folder: store.data_folder().to_string_lossy().into_owned(),
        version: KATAI_VERSION.to_owned(),
    })
}

/// The prefix under which `router` mounts the routes of version 1 of the
/// API, and which a command of that version asks.
pub(crate) const API_V1_PREFIX: &str = "/api/v1";

/// The route of the greeting below the prefix of each version.
pub(crate) const HELLO_ROUTE: &str = "/agent/hello";

/// The route of the status below the prefix of its version.
pub(crate) const STATUS_ROUTE: &str = "/agent/status";

/// The route that sets settings of the owner and of a repository, below the
/// prefix of its version. It is asked by POST, as every route that changes
/// something. A PUT would stand for a replacement of all settings.
pub(crate) const SETTINGS_ROUTE: &str = "/agent/settings";

/// The route of a call of a step, below the prefix of its version.
pub(crate) const STEP_ROUTE: &str = "/agent/step";

/// The route that lists units, below the prefix of its version.
pub(crate) const WORK_UNIT_LIST_ROUTE: &str = "/agent/work-unit/list";

/// The route that gives the branches of a unit, below the prefix of its version.
pub(crate) const WORK_UNIT_BRANCHES_ROUTE: &str = "/agent/work-unit/branches";

/// The route that corrects a status of a unit or of one of its work items, below
/// the prefix of its version.
pub(crate) const STATUS_CORRECTION_ROUTE: &str = "/agent/work-unit/status-correction";

/// The route of a report on a work item, below the prefix of its version.
pub(crate) const WORK_ITEM_ACTIVITY_ROUTE: &str = "/agent/work-item/activity";

/// The route that says whether the calling session holds a unit, below the
/// prefix of its version.
pub(crate) const WORK_UNIT_HOLDER_CHECK_ROUTE: &str = "/agent/work-unit/holder-check";

/// The header with the name of the coding agent that calls, as
/// `claude-code`.
pub(crate) const AGENT_HEADER: &str = "katai-agent";

/// The header with the id of the calling agent's session.
pub(crate) const SESSION_HEADER: &str = "katai-session";

/// The body of an error answer. Its one key says how the command prints the
/// text (ADR-4).
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ErrorResponse {
    /// One line, which the command prints after `katai: `.
    Reason(String),
    /// The finished text of a refusal or of an error of a call, which the
    /// command prints as it is.
    Refusal(String),
    /// The sentence of a defect of katai, which the command prints as it is.
    Defect(String),
}

impl fmt::Display for ErrorResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Reason(text) | Self::Refusal(text) | Self::Defect(text)) = self;
        write!(f, "{text}")
    }
}

/// Why a route of the API answers with an error. Its text is what the command
/// prints.
#[derive(Debug)]
enum ApiError {
    /// Of the two headers that name the calling agent, `AGENT_HEADER` and
    /// `SESSION_HEADER`, the one named `header` is empty, is not UTF-8, or is
    /// missing while the other is there. `value` is what the request carried,
    /// or `None` where the header is missing.
    InvalidAgentHeader {
        header: &'static str,
        value: Option<HeaderValue>,
    },
    /// The request needs a calling session and names none.
    NoCallingSession,
    /// The request names a stage that katai does not have.
    Stage(StageLookupError),
    /// The path that the request gives for a folder, such as the main checkout,
    /// does not resolve, as for a folder that is gone, or resolves to a path that
    /// is not UTF-8.
    FolderNotFound(FileError),
    /// An assignment of the request names no setting of its scope, has a wrong
    /// value, or gives a setting its second value at that scope.
    InvalidSettingAssignment(SettingAssignmentError),
    /// The request sets a setting of a repository and names no main checkout.
    NoMainCheckout,
    /// The call of a stage got no step.
    StageCall(StageCallError),
    /// The unit that the request names cannot be read.
    WorkUnit(FindWorkUnitError),
    /// The plan of a work item cannot be read.
    Plan(PlanReadError),
    /// A report on a work item was not recorded, or the question whether the
    /// calling session holds a unit did not get a yes.
    WorkItemActivity(WorkItemActivityError),
    /// A status was not corrected.
    StatusCorrection(StatusCorrectionError),
    /// Not all settings of a call were written.
    SettingsChange(SettingsChangeError),
    /// The event store did not answer, as where one of its tasks panicked. The
    /// server then stops.
    Stopped,
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAgentHeader {
                header,
                value: None,
            } => write!(
                f,
                "the request names the calling agent by one header alone, and {header} is missing"
            ),
            // The debug form of a header's value escapes each byte that is
            // no visible ASCII, so the reason stays one line.
            Self::InvalidAgentHeader {
                header,
                value: Some(v),
            } => write!(
                f,
                "the request's header {header} is {v:?}, which is empty or not UTF-8"
            ),
            Self::NoCallingSession => write!(
                f,
                "the request names no calling session, and only a session of a coding agent may send it"
            ),
            Self::Stage(e) => write!(f, "{e}"),
            Self::FolderNotFound(e) => write!(f, "{e}"),
            Self::InvalidSettingAssignment(e) => write!(f, "{e}"),
            Self::NoMainCheckout => write!(
                f,
                "the request sets a setting of a repository and names no main checkout"
            ),
            Self::StageCall(e) => write!(f, "{e}"),
            Self::WorkUnit(e) => write!(f, "{e}"),
            Self::Plan(e) => write!(f, "{e}"),
            Self::WorkItemActivity(e) => write!(f, "{e}"),
            Self::StatusCorrection(e) => write!(f, "{e}"),
            Self::SettingsChange(e) => write!(f, "{e}"),
            Self::Stopped => write!(f, "{Stopped}"),
        }
    }
}

/// Returns the status code of the answer to a request that failed with `e`.
fn map_find_work_unit_error(e: &FindWorkUnitError) -> StatusCode {
    match e {
        FindWorkUnitError::UnknownWorkUnit { .. } => StatusCode::BAD_REQUEST,
        FindWorkUnitError::Stopped => StatusCode::SERVICE_UNAVAILABLE,
        FindWorkUnitError::WorkUnitDamaged { .. } => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// Returns the status code of the answer to a request that failed with `e`.
fn map_append_error(e: &AppendError) -> StatusCode {
    match e {
        AppendError::Stopped => StatusCode::SERVICE_UNAVAILABLE,
        // Each request finds its unit before it writes. A unit that is unknown only
        // at the write is no mistake of the request.
        AppendError::Write(_)
        | AppendError::Read(_)
        | AppendError::WorkUnitDamaged { .. }
        | AppendError::UnknownWorkUnit { .. }
        | AppendError::Claim(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::InvalidAgentHeader { .. }
            | Self::NoCallingSession
            | Self::Stage(_)
            | Self::FolderNotFound(_)
            | Self::InvalidSettingAssignment(_)
            | Self::NoMainCheckout
            | Self::StageCall(StageCallError::Refused { .. })
            | Self::WorkItemActivity(WorkItemActivityError::UnknownWorkItem(_))
            | Self::StatusCorrection(StatusCorrectionError::UnknownWorkItem(_)) => {
                StatusCode::BAD_REQUEST
            }
            // The request is right, and the state of the unit or of the settings
            // file refuses it.
            Self::SettingsChange(SettingsChangeError::EffortWithoutModel { .. })
            | Self::WorkItemActivity(WorkItemActivityError::NotTheHolder { .. })
            | Self::StatusCorrection(
                StatusCorrectionError::NoBrief { .. }
                | StatusCorrectionError::WorkUnitFinished { .. },
            ) => StatusCode::CONFLICT,
            // Nothing is wrong with the request. The server is stopping and serves
            // no request any more.
            Self::Stopped
            | Self::StageCall(StageCallError::Stopped)
            | Self::WorkItemActivity(WorkItemActivityError::Stopped)
            | Self::StatusCorrection(StatusCorrectionError::Stopped) => {
                StatusCode::SERVICE_UNAVAILABLE
            }
            // Nothing is wrong with the request. A file on the disk has a mistake,
            // cannot be read or written, or is the settings file of the owner and
            // of the repository at once. No call that names settings of both can
            // then succeed, whatever their values are.
            Self::SettingsChange(
                SettingsChangeError::File(_) | SettingsChangeError::SameSettingsFile { .. },
            )
            | Self::Plan(_)
            | Self::StageCall(StageCallError::UnreadableRun { .. } | StageCallError::Artifact(_)) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
            Self::WorkUnit(e)
            | Self::StageCall(StageCallError::FindWorkUnit(e))
            | Self::WorkItemActivity(WorkItemActivityError::FindWorkUnit(e))
            | Self::StatusCorrection(StatusCorrectionError::FindWorkUnit(e)) => {
                map_find_work_unit_error(e)
            }
            Self::StageCall(StageCallError::Append(e))
            | Self::WorkItemActivity(WorkItemActivityError::Append(e))
            | Self::StatusCorrection(StatusCorrectionError::Append(e)) => map_append_error(e),
        };
        let text = self.to_string();
        let body = match self {
            // This text is finished, and its line feeds stay where it has several
            // lines.
            Self::StageCall(
                StageCallError::Refused { .. } | StageCallError::UnreadableRun { .. },
            ) => ErrorResponse::Refusal(text),
            // The path of a folder can hold a line feed.
            _ => ErrorResponse::Reason(escape_control_characters(&text)),
        };
        (status, Json(body)).into_response()
    }
}

/// Returns the text of `value`, what the request carried under `header`.
/// Fails with `InvalidAgentHeader` where it is missing, empty or not
/// UTF-8.
fn agent_header_text(
    header: &'static str,
    value: Option<&HeaderValue>,
) -> Result<String, ApiError> {
    value
        // `HeaderValue::to_str` refuses UTF-8 beyond ASCII, so the bytes are
        // read as UTF-8.
        .and_then(|v| std::str::from_utf8(v.as_bytes()).ok())
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| ApiError::InvalidAgentHeader {
            header,
            value: value.cloned(),
        })
}

/// Reads the calling session, its agent's name and its id, from the two
/// headers in `h`. Returns none where neither is there. Fails with
/// `InvalidAgentHeader` where one is missing beside the other, is empty or is
/// not UTF-8.
fn parse_calling_session(h: &HeaderMap) -> Result<Option<AgentSession>, ApiError> {
    let (name, session) = (h.get(AGENT_HEADER), h.get(SESSION_HEADER));
    // A call from a plain terminal has no agent and is allowed (ADR-4).
    if name.is_none() && session.is_none() {
        return Ok(None);
    }
    // One header alone is refused. Taken for no agent, the call would be
    // recorded without the agent that made it.
    Ok(Some(AgentSession::new(
        // The agent's name is not checked against the agents that katai
        // supports, because an event takes it as text too and whoever reaches
        // the server is trusted (ADR-15).
        agent_header_text(AGENT_HEADER, name)?,
        agent_header_text(SESSION_HEADER, session)?,
    )))
}

/// Returns the units of the repository whose main checkout is `c`, as
/// `EventStore::list_work_units` lists them, and none for a repository that
/// katai has not recorded. It does not record the repository. Fails with
/// `Stopped`.
async fn list_work_units_of_checkout(
    store: &EventStore,
    c: &MainCheckoutPath,
) -> Result<BTreeMap<WorkUnitKey, Result<WorkUnitSummary, Arc<LogError>>>, ApiError> {
    let found = store
        .find_repository(c)
        .await
        .map_err(|Stopped| ApiError::Stopped)?;
    match found {
        Some(r) => store
            .list_work_units(&r.folder_name)
            .await
            .map_err(|Stopped| ApiError::Stopped),
        None => Ok(BTreeMap::new()),
    }
}

/// The query of the request of `katai status`.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct StatusQuery {
    /// The main checkout of the repository around the folder of the command, or
    /// `None` where the command runs outside a repository. The command finds
    /// it, because the server runs no git (ADR-4).
    ///
    /// The server takes the path as it arrives and trusts that it is a main
    /// checkout, as it trusts whoever reaches it (ADR-15). The status writes
    /// nothing, and a path that names no recorded repository gives counts of
    /// zero.
    pub(crate) main_checkout: Option<MainCheckoutPath>,
}

/// What the status says of the units of one repository.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct RepositoryStatus {
    /// Each unit in flight by its number, so that the command prints them in
    /// the order of their numbers.
    pub(crate) in_flight_work_units: BTreeMap<u32, WorkUnitSummary>,
    pub(crate) archived_count: usize,
    pub(crate) finished_count: usize,
    /// How many units are damaged, because the server could not read their log
    /// or not open it for writes. The event store has no summary of such a unit,
    /// so no other field shows it.
    pub(crate) damaged_count: usize,
}

/// The answer to the request of `katai status`.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct StatusResponse {
    /// The calling session as the server read it from the request. It shows the
    /// owner that the agent's name and session reached the server. An event of
    /// the log calls this field `agent` too.
    pub(crate) agent: Option<AgentSession>,
    /// `None` where the request names no main checkout.
    pub(crate) repository: Option<RepositoryStatus>,
}

/// Returns what the status says of a repository whose units the event store
/// listed as `listed`.
fn repository_status_of(
    listed: BTreeMap<WorkUnitKey, Result<WorkUnitSummary, Arc<LogError>>>,
) -> RepositoryStatus {
    let mut s = RepositoryStatus {
        in_flight_work_units: BTreeMap::new(),
        archived_count: 0,
        finished_count: 0,
        damaged_count: 0,
    };
    for (key, summary) in listed {
        match summary {
            // The error of a damaged unit does not say whether the unit is in
            // flight, so the unit is counted and not shown.
            Err(_) => s.damaged_count += 1,
            Ok(u) => match u.lifecycle_state {
                WorkUnitLifecycleState::InFlight => {
                    s.in_flight_work_units.insert(key.number, u);
                }
                WorkUnitLifecycleState::Archived => s.archived_count += 1,
                WorkUnitLifecycleState::Finished => s.finished_count += 1,
            },
        }
    }
    s
}

/// Answers the status with the calling session, which it reads from the
/// request's headers `h`, and with the units of the repository whose main
/// checkout the query `q` names. Fails with `InvalidAgentHeader` as
/// `parse_calling_session` does, and with `Stopped` where the event store does
/// not answer.
async fn status(
    State(store): State<Arc<EventStore>>,
    h: HeaderMap,
    Query(q): Query<StatusQuery>,
) -> Result<Json<StatusResponse>, ApiError> {
    // A request that names half a session is refused before the event store is
    // asked.
    let agent = parse_calling_session(&h)?;
    let Some(main_checkout) = q.main_checkout else {
        return Ok(Json(StatusResponse {
            agent,
            repository: None,
        }));
    };
    let listed = list_work_units_of_checkout(&store, &main_checkout).await?;
    Ok(Json(StatusResponse {
        agent,
        repository: Some(repository_status_of(listed)),
    }))
}

/// The query of the request of `katai work-unit list`.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct WorkUnitListQuery {
    /// The main checkout of the repository, or `None` for every repository.
    /// The command refuses to run outside a repository unless it is asked for
    /// all of them, so `None` never stands for a checkout that was not found.
    /// The server takes the path as it arrives, as `StatusQuery` says.
    pub(crate) main_checkout: Option<MainCheckoutPath>,
    /// Whether the finished and the archived units are in the answer.
    pub(crate) includes_ended: bool,
}

/// The units of one repository in a list.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ListedRepository {
    pub(crate) main_checkout: MainCheckoutPath,
    /// Each unit by its number. A damaged unit has the text of the error that
    /// its log gave, because the event store has no summary of it.
    pub(crate) work_units: BTreeMap<u32, Result<WorkUnitSummary, String>>,
}

/// The answer to the request of `katai work-unit list`.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct WorkUnitListResponse {
    /// The repositories in the order of the paths of their main checkouts.
    pub(crate) repositories: Vec<ListedRepository>,
}

/// Picks the units that the list shows from `listed`, the units of one repository,
/// and returns them by their numbers. The finished and the archived ones are among
/// them only with `includes_ended`.
fn select_work_units(
    listed: BTreeMap<WorkUnitKey, Result<WorkUnitSummary, Arc<LogError>>>,
    includes_ended: bool,
) -> BTreeMap<u32, Result<WorkUnitSummary, String>> {
    listed
        .into_iter()
        .map(|(key, summary)| (key.number, summary.map_err(|e| e.to_string())))
        // The error of a damaged unit does not say whether the unit ended, so the
        // unit is always in the list.
        .filter(|(_, summary)| {
            includes_ended
                || summary.as_ref().map_or(true, |u| {
                    u.lifecycle_state == WorkUnitLifecycleState::InFlight
                })
        })
        .collect()
}

/// Answers with the units of one repository or of all. Changes nothing. Fails
/// with `Stopped`.
async fn list_work_units(
    State(store): State<Arc<EventStore>>,
    Query(q): Query<WorkUnitListQuery>,
) -> Result<Json<WorkUnitListResponse>, ApiError> {
    let mut main_checkouts = match q.main_checkout {
        // A repository that katai has not recorded is in the answer too,
        // without a unit, so that the command can say that it has none.
        Some(c) => vec![c],
        None => store
            .list_repositories()
            .await
            .map_err(|Stopped| ApiError::Stopped)?
            .into_iter()
            .map(|r| r.main_checkout)
            .collect(),
    };
    main_checkouts.sort_by(|a, b| a.as_path().cmp(b.as_path()));
    let mut repositories = Vec::new();
    for main_checkout in main_checkouts {
        // The repository is looked up by its checkout, because the one that the
        // request names may not be recorded.
        let listed = list_work_units_of_checkout(&store, &main_checkout).await?;
        repositories.push(ListedRepository {
            main_checkout,
            work_units: select_work_units(listed, q.includes_ended),
        });
    }
    Ok(Json(WorkUnitListResponse { repositories }))
}

/// The request of `katai settings set`. The command finds the main checkout,
/// because the server runs no git (ADR-4). The server trusts both paths, as it
/// trusts whoever reaches it (ADR-15). So a request made by hand can write the
/// settings file of a repository into any folder that exists, and the owner's to
/// any path.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct SetSettingsRequest {
    /// The settings file that the command reads. The server may have started
    /// with another one.
    pub(crate) owner_settings_file: PathBuf,
    /// `None` where the call names no setting of a repository.
    pub(crate) main_checkout: Option<PathBuf>,
    /// Each setting's name and the text of its value, as they were typed.
    pub(crate) assignments: Vec<(String, String)>,
}

/// The answer to `SetSettingsRequest`: each settings file that the call has a
/// value for, the owner's first, and what became of each setting in it.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct SetSettingsResponse {
    pub(crate) settings_file_changes: Vec<SettingsFileChanges>,
}

/// Sets the settings of `r`, each in its file. Fails with `InvalidAgentHeader`,
/// `InvalidSettingAssignment`, `NoMainCheckout` or `FolderNotFound` before it
/// reads a settings file, and with `SettingsChange` where
/// `change_settings_files` fails.
async fn set_settings(
    h: HeaderMap,
    Json(r): Json<SetSettingsRequest>,
) -> Result<Json<SetSettingsResponse>, ApiError> {
    // A request that names half a session is refused, as the status route
    // refuses it. The session itself is not used, because no event records who
    // changed a setting (ADR-19).
    parse_calling_session(&h)?;
    let SettingsUpdate {
        repository_settings,
        role_model_updates,
    } = parse_setting_assignments(&r.assignments).map_err(ApiError::InvalidSettingAssignment)?;
    // The change waits for the lock of each settings file. That wait and the
    // work on the files must not hold a worker of the runtime (ADR-17).
    run_blocking(move || {
        let main_checkout = if repository_settings.is_empty() {
            None
        } else {
            let given = r.main_checkout.ok_or(ApiError::NoMainCheckout)?;
            // The write makes each folder that is missing, so a checkout that is
            // gone is refused first.
            let resolved = resolve_folder(&given).map_err(ApiError::FolderNotFound)?;
            Some(MainCheckoutPath::from_resolved(resolved))
        };
        let owner = (!role_model_updates.is_empty())
            .then_some((r.owner_settings_file.as_path(), &role_model_updates));
        let repository = main_checkout.as_ref().map(|c| (c, &repository_settings));
        let settings_file_changes =
            change_settings_files(owner, repository).map_err(ApiError::SettingsChange)?;
        Ok(Json(SetSettingsResponse {
            settings_file_changes,
        }))
    })
    .await
}

/// A call of `katai step`. Each field but `stage` is the field of `StageCall`
/// with the same name, and the server adds the session and the time.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StepRequest {
    /// The name of the stage, as `find_stage` takes it.
    pub(crate) stage: String,
    pub(crate) target: String,
    pub(crate) work_unit_number: Option<u32>,
    pub(crate) options: Vec<(String, String)>,
    pub(crate) repo_state: Option<RepositoryState>,
    pub(crate) settings: Vec<ScopedSettingAssignment>,
    pub(crate) capabilities: BTreeSet<Capability>,
    pub(crate) subagent_wait_method: SubagentWaitMethod,
    pub(crate) main_checkout: PathBuf,
    pub(crate) working_folder: PathBuf,
    pub(crate) checkout: PathBuf,
    pub(crate) repository_display_name: String,
}

/// Answers the call of a step with a `StepResponse`. Fails before anything is
/// written with `InvalidAgentHeader`, `NoCallingSession`, `Stage`,
/// `InvalidSettingAssignment` or `FolderNotFound`, and otherwise as `call_stage`
/// does. A defect of the
/// stage ends this call alone, and the answer has its sentence (ADR-10).
async fn step(
    State(store): State<Arc<EventStore>>,
    h: HeaderMap,
    Json(r): Json<StepRequest>,
) -> Result<Response, ApiError> {
    let session = parse_calling_session(&h)?.ok_or(ApiError::NoCallingSession)?;
    let stage = find_stage(&r.stage).map_err(ApiError::Stage)?;
    let settings = LayeredSettings::from_assignments(&r.settings)
        .map_err(ApiError::InvalidSettingAssignment)?;
    // The events of the call keep all three paths. The main checkout identifies
    // the repository, and its path in another form would record the repository a
    // second time. So the server resolves the paths itself. That reads the disk,
    // which must not hold a worker of the runtime (ADR-17).
    let paths = [r.main_checkout, r.working_folder, r.checkout];
    let [main_checkout, working_folder, checkout] = run_blocking(move || {
        let [main_checkout, working_folder, checkout] = paths.each_ref().map(|p| resolve_folder(p));
        Ok([main_checkout?, working_folder?, checkout?])
    })
    .await
    .map_err(ApiError::FolderNotFound)?;
    let c = StageCall {
        main_checkout: MainCheckoutPath::from_resolved(main_checkout),
        work_unit_number: r.work_unit_number,
        target: r.target,
        options: r.options,
        repo_state: r.repo_state,
        settings,
        session,
        capabilities: r.capabilities,
        subagent_wait_method: r.subagent_wait_method,
        working_folder,
        checkout,
        repository_display_name: r.repository_display_name,
        // The server takes the time, so that the times of all events of a log
        // come from one clock.
        at: Timestamp::now(),
    };
    // The call runs in a task of its own, so that a panic in it ends the task and
    // comes back as a value. The task that `call_stage` spawns does not do that,
    // because `call_stage` raises its panic again in its caller.
    let served = tokio::spawn(async move { stage.serve_call(&store, c).await });
    match catch_task_panic(served).await {
        Ok(answer) => {
            let response = answer.map_err(ApiError::StageCall)?;
            Ok(Json(response).into_response())
        }
        // The answer is made here and is no case of `ApiError`, because a defect
        // has no case of an error enum (ADR-10).
        Err(TaskPanic(sentence)) => {
            let body = Json(ErrorResponse::Defect(sentence));
            Ok((StatusCode::INTERNAL_SERVER_ERROR, body).into_response())
        }
    }
}

/// The query of the request for the branches of a unit and of the one that asks
/// whether the calling session holds it.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct WorkUnitRequestQuery {
    /// The server takes the path as it arrives, as `StatusQuery` says. A path
    /// that names no recorded repository ends as an unknown unit.
    pub(crate) main_checkout: MainCheckoutPath,
    pub(crate) work_unit_number: u32,
}

/// When a unit started, and the branch of each of its work items that has a
/// plan.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct WorkUnitBranchesResponse {
    /// The command passes over a pull request that was opened before this time.
    pub(crate) started_at: Timestamp,
    pub(crate) branches: BTreeMap<Slug, BranchName>,
}

/// Answers with the branches that the headers of the unit's plans name. Changes
/// nothing. Fails with `WorkUnit`, and with `Plan` for a plan that is there and
/// cannot be read.
async fn work_unit_branches(
    State(store): State<Arc<EventStore>>,
    Query(q): Query<WorkUnitRequestQuery>,
) -> Result<Json<WorkUnitBranchesResponse>, ApiError> {
    let (u, unit) = find_work_unit_by_number(&store, &q.main_checkout, q.work_unit_number)
        .await
        .map_err(ApiError::WorkUnit)?;
    let started_at = unit.start_event_id.time();
    let folder = work_unit_folder(store.data_folder(), &u);
    // The loop reads a file per work item, which must not hold a worker of the
    // runtime (ADR-17).
    let branches = run_blocking(move || {
        let mut branches = BTreeMap::new();
        for w in unit.work_items {
            match read_plan_header(&plan_path(&folder, w.slug.as_str())) {
                Ok(header) => {
                    branches.insert(w.slug, header.branch);
                }
                // A work item has no branch before its plan is written, so it is
                // left out.
                Err(PlanReadError::MissingFile { .. }) => {}
                // A plan with a wrong header may name a branch. Without that
                // branch, the pull request of the work item would look missing, so
                // the request fails.
                Err(e) => return Err(ApiError::Plan(e)),
            }
        }
        Ok(branches)
    })
    .await?;
    Ok(Json(WorkUnitBranchesResponse {
        started_at,
        branches,
    }))
}

/// Returns the origin of an event that a command causes at `at` for `session`, or
/// for no session where the owner ran it in a terminal. `f` is the folder that the
/// command ran in, as the command sent it. This function resolves it. Fails with
/// `FolderNotFound`.
async fn build_command_origin(
    session: Option<AgentSession>,
    f: PathBuf,
    at: Timestamp,
) -> Result<EventOrigin, ApiError> {
    let working_folder = run_blocking(move || resolve_folder(&f))
        .await
        .map_err(ApiError::FolderNotFound)?;
    Ok(EventOrigin {
        at,
        agent: session,
        working_folder: Some(working_folder),
        // The cause is what an event answers, and a command in a terminal or a
        // session answers nothing.
        cause: None,
    })
}

/// A correction of a status, as a command asks for it. It refuses a field that it
/// does not know, as `WorkItemActivityRequest` does.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StatusCorrectionRequest {
    pub(crate) main_checkout: MainCheckoutPath,
    pub(crate) work_unit_number: u32,
    pub(crate) working_folder: PathBuf,
    pub(crate) correction: StatusCorrection,
    /// Whether the correction reopens a finished unit.
    pub(crate) reopens: bool,
}

/// Corrects a status for the owner or for the calling session, and answers with
/// what changed. A request without a session is accepted, because the owner runs
/// the command in a terminal. Fails with `InvalidAgentHeader`, `FolderNotFound` or
/// `StatusCorrection`.
async fn correct_work_unit_status(
    State(store): State<Arc<EventStore>>,
    h: HeaderMap,
    Json(r): Json<StatusCorrectionRequest>,
) -> Result<Json<WorkUnitChanges>, ApiError> {
    let session = parse_calling_session(&h)?;
    // The server takes the time, so that the times of all events of a log come
    // from one clock.
    let origin = build_command_origin(session, r.working_folder, Timestamp::now()).await?;
    // The main checkout is not resolved, unlike the folder. A path that names no
    // recorded repository names no unit either, and the request is then refused
    // before it writes.
    correct_status(
        &store,
        r.main_checkout,
        r.work_unit_number,
        r.correction,
        r.reopens,
        origin,
    )
    .await
    .map(Json)
    .map_err(ApiError::StatusCorrection)
}

/// What happened to a work item, as a command reports it.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WorkItemActivityRequest {
    pub(crate) main_checkout: MainCheckoutPath,
    pub(crate) work_unit_number: u32,
    pub(crate) working_folder: PathBuf,
    pub(crate) event: WorkItemActivityRecorded,
}

/// Records the report of the calling session. Fails with `InvalidAgentHeader`,
/// `NoCallingSession`, `FolderNotFound` or `WorkItemActivity`.
async fn report_work_item_activity(
    State(store): State<Arc<EventStore>>,
    h: HeaderMap,
    Json(r): Json<WorkItemActivityRequest>,
) -> Result<Json<()>, ApiError> {
    let session = parse_calling_session(&h)?.ok_or(ApiError::NoCallingSession)?;
    let key = session.key();
    // The server takes the time, so that the times of all events of a log come
    // from one clock.
    let origin = build_command_origin(Some(session), r.working_folder, Timestamp::now()).await?;
    // The main checkout is taken as text. A path that names no recorded
    // repository names no unit either, and the request is then refused before it
    // writes.
    record_work_item_activity(
        &store,
        r.main_checkout,
        r.work_unit_number,
        key,
        r.event,
        origin,
    )
    .await
    .map_err(ApiError::WorkItemActivity)?;
    Ok(Json(()))
}

/// Answers whether the calling session holds the unit that `q` names. A success
/// means that it does. Fails with `InvalidAgentHeader`, `NoCallingSession` or
/// `WorkItemActivity`, which holds `NotTheHolder` where the session does not. That
/// is an error and no answer `false`, so that the command ends with its line,
/// which tells the session to stop.
async fn check_work_unit_holder(
    State(store): State<Arc<EventStore>>,
    h: HeaderMap,
    Query(q): Query<WorkUnitRequestQuery>,
) -> Result<Json<()>, ApiError> {
    let session = parse_calling_session(&h)?.ok_or(ApiError::NoCallingSession)?;
    check_session_holds_work_unit(&store, &q.main_checkout, q.work_unit_number, &session.key())
        .await
        .map_err(ApiError::WorkItemActivity)?;
    Ok(Json(()))
}

/// Returns the routes of version 1 of the API, which `router` mounts under
/// `API_V1_PREFIX`.
fn v1_routes() -> Router<Arc<EventStore>> {
    Router::new()
        .route(HELLO_ROUTE, post(hello))
        .route(STATUS_ROUTE, get(status))
        .route(SETTINGS_ROUTE, post(set_settings))
        .route(STEP_ROUTE, post(step))
        .route(WORK_UNIT_LIST_ROUTE, get(list_work_units))
        .route(WORK_UNIT_BRANCHES_ROUTE, get(work_unit_branches))
        .route(STATUS_CORRECTION_ROUTE, post(correct_work_unit_status))
        .route(WORK_ITEM_ACTIVITY_ROUTE, post(report_work_item_activity))
        .route(WORK_UNIT_HOLDER_CHECK_ROUTE, get(check_work_unit_holder))
}

/// One host that katai allows: a host in the form of `UrlHost` and a
/// port.
#[derive(Debug, PartialEq, Eq)]
struct AllowedHost {
    host: UrlHost,
    port: u16,
}

/// The hosts that katai allows, each with its port, which `start` builds
/// once from the settings and the bound address (ADR-15).
#[derive(Debug)]
struct AllowedHosts(Vec<AllowedHost>);

/// Returns the name of the address `ip` as a `Host` header carries it, an
/// IPv6 address in brackets.
fn host_name_of_ip(ip: IpAddr) -> UrlHost {
    let text = match ip {
        IpAddr::V4(a) => Host::<String>::Ipv4(a),
        IpAddr::V6(a) => Host::Ipv6(a),
    }
    .to_string();
    // The text of an IP address, with brackets around IPv6, always parses
    // as a host.
    parse_url_host(&text).expect("an IP address is a host name")
}

/// Returns the hosts that katai allows, each with its port, with the
/// settings `s` after it bound `bound`: `localhost`, `127.0.0.1`, `[::1]`,
/// the bound IP and each name of `hosts`, each on the bound port, and the
/// host and port of `public_url` (ADR-15).
fn allowed_hosts(s: &OwnerSettings, bound: SocketAddr) -> AllowedHosts {
    // The text is a host name in lower case, so the parse cannot fail.
    let localhost = parse_url_host("localhost").expect("`localhost` is a host name");
    // The loopback addresses are those of the standard library, which the
    // client asks too.
    let ips = [
        IpAddr::from(Ipv4Addr::LOCALHOST),
        IpAddr::from(Ipv6Addr::LOCALHOST),
        // An unspecified bound address such as `0.0.0.0` is a name too,
        // because the server prints it where no `public_url` is set, and a
        // client that opens it sends it as its `Host`.
        bound.ip(),
    ]
    .map(host_name_of_ip);
    let on_bound_port = std::iter::once(localhost)
        .chain(ips)
        .chain(s.hosts.as_slice().iter().cloned())
        .map(|host| AllowedHost {
            host,
            port: bound.port(),
        });
    // The parse of the settings already brought the host of `public_url`
    // into the form of `UrlHost` and took its port, so
    // `katai.example.com.` and `katai.example.com` are one address.
    let public = s.public_url.as_ref().map(|u| AllowedHost {
        host: u.host().clone(),
        port: u.port(),
    });
    AllowedHosts(on_bound_port.chain(public).collect())
}

impl AllowedHosts {
    /// Says whether the host `h` on the port `p` is an allowed host,
    /// where `p` is `None` for a `Host` that names no port.
    fn allows(&self, h: &UrlHost, p: Option<u16>) -> bool {
        let at = |port| self.0.iter().any(|a| a.host == *h && a.port == port);
        match p {
            Some(port) => at(port),
            // A client leaves out the default port, and the server cannot
            // tell which scheme a proxy in front of it serves, so the host
            // counts on port 80 and on port 443.
            None => at(80) || at(443),
        }
    }
}

/// Parses the authority `text` of a `Host` header into its host and its
/// port, as `katai.lan` and 8443 for `KATAI.lan:8443`, or returns `None`
/// where the text names no host.
fn parse_host_header(text: &str) -> Option<(UrlHost, Option<u16>)> {
    let a = Authority::from_str(text).ok()?;
    // The http crate gives the host without the port and with the brackets
    // of an IPv6 address, so `parse_url_host` reads `[::1]`.
    Some((parse_url_host(a.host())?, a.port_u16()))
}

/// Parses the `Origin` header `text` into its host and its port, the
/// default port of its scheme where it names none, as `katai.lan` and 443
/// for `https://katai.lan`, or returns `None` where the text is no URL with
/// a host.
fn parse_origin_header(text: &str) -> Option<(UrlHost, u16)> {
    // `null`, which a browser sends from a sandboxed frame, a local file or
    // a page whose referrer policy is `no-referrer`, is no URL, so it names
    // no address and is refused.
    host_and_port_of_url(&Url::parse(text).ok()?)
}

/// Says whether the method `m` is unsafe, which RFC 9110 defines as one
/// that may have side effects. katai counts every method but GET, HEAD and
/// OPTIONS as unsafe (ADR-15).
fn is_unsafe_method(m: &Method) -> bool {
    // A browser sends OPTIONS to ask before a request from another site,
    // and it carries no side effect of its own.
    ![Method::GET, Method::HEAD, Method::OPTIONS].contains(m)
}

/// Why katai rejected a request for the host it came to or the origin it
/// came from, with the text of the header that it rejected where it has
/// one. Its text is the one line of the rejection, which names the settings
/// `server.hosts` and `server.public_url` (ADR-15).
#[derive(Debug, PartialEq, Eq)]
enum HostRejection {
    NoHost,
    DisallowedHost(String),
    /// `None` for an `Origin` whose bytes are no visible ASCII text, which
    /// `HeaderValue::to_str` refuses.
    DisallowedOrigin(Option<String>),
}

impl fmt::Display for HostRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (hosts, public_url) = (
            OwnerSettingsKey::Hosts.key_path(),
            OwnerSettingsKey::PublicUrl.key_path(),
        );
        match self {
            Self::NoHost => write!(
                f,
                "the request names no address of katai in its Host; katai answers only at the names of {hosts} and the address of {public_url}"
            ),
            Self::DisallowedHost(h) => write!(
                f,
                "katai does not answer at {h}; add its name to {hosts} or its address to {public_url} in the settings"
            ),
            Self::DisallowedOrigin(Some(o)) => write!(
                f,
                "katai takes no request that changes something from {o}; add its name to {hosts} or its address to {public_url} in the settings"
            ),
            Self::DisallowedOrigin(None) => write!(
                f,
                "katai takes no request that changes something from an Origin that is no text; it takes one only from the names of {hosts} and the address of {public_url}"
            ),
        }
    }
}

/// Decides whether a request with method `m`, the `Host` header `host` and
/// the `Origin` header `origin` passes: its `Host` is one of the allowed
/// hosts `a`, and where its method is unsafe and it carries an `Origin`,
/// that `Origin` is one of them too. Returns the rejection where it does
/// not pass.
fn check_host_and_origin(
    a: &AllowedHosts,
    m: &Method,
    host: Option<&HeaderValue>,
    origin: Option<&HeaderValue>,
) -> Result<(), HostRejection> {
    // A missing `Host`, or one that is no text, names no address and is
    // refused as `NoHost`. The refusal carries no value, because no
    // well-behaved client sends such a `Host`.
    let text = host
        .and_then(|h| h.to_str().ok())
        .ok_or(HostRejection::NoHost)?;
    match parse_host_header(text) {
        Some((h, p)) if a.allows(&h, p) => {}
        _ => return Err(HostRejection::DisallowedHost(text.to_owned())),
    }
    // A request with a safe method passes without a check of its
    // `Origin`, and so does one with an unsafe method that carries none,
    // because a command sends none (ADR-15).
    let Some(origin) = origin.filter(|_| is_unsafe_method(m)) else {
        return Ok(());
    };
    // An `Origin` that is no text is refused, because a missing `Origin`
    // passes and such a header must not count as missing.
    let text = origin
        .to_str()
        .map_err(|_| HostRejection::DisallowedOrigin(None))?;
    match parse_origin_header(text) {
        Some((h, p)) if a.allows(&h, Some(p)) => Ok(()),
        _ => Err(HostRejection::DisallowedOrigin(Some(text.to_owned()))),
    }
}

/// Passes a request on to `next` where `check_host_and_origin` passes its
/// `Host` and its `Origin` on the allowed hosts `a`, and else answers 403
/// with the one line of its rejection (ADR-15).
async fn require_allowed_host_and_origin(
    State(a): State<Arc<AllowedHosts>>,
    r: Request,
    next: Next,
) -> Response {
    let headers = r.headers();
    let checked = check_host_and_origin(
        &a,
        r.method(),
        headers.get(header::HOST),
        headers.get(header::ORIGIN),
    );
    match checked {
        Ok(()) => next.run(r).await,
        // 403 says that the request reached the server and is refused for
        // what it carries.
        Err(rejection) => (StatusCode::FORBIDDEN, format!("{rejection}\n")).into_response(),
    }
}

/// Returns the router of the server. It mounts each version of the API
/// under its prefix, and its routes serve the event store `store`. Before any
/// route, it refuses each request that `check_host_and_origin` rejects on
/// the allowed hosts `a`, also one to a route that does not exist (ADR-15).
fn router(store: Arc<EventStore>, a: AllowedHosts) -> Router {
    Router::new()
        // A server keeps the routes of each version of the API that it ever
        // served, each under its own prefix (ADR-7).
        .nest(API_V1_PREFIX, v1_routes())
        .with_state(store)
        // axum's layer on a router wraps its fallback too, so a request to a
        // missing route at an unknown address gets 403 and no 404.
        .layer(from_fn_with_state(
            Arc::new(a),
            require_allowed_host_and_origin,
        ))
}

/// What failed at the start of the server.
#[derive(Debug)]
pub enum StartError {
    SettingsFile(SettingsFileError),
    /// The data folder could not be made or synced, the lock file could not
    /// be opened or locked, or the record could not be written.
    File(FileError),
    /// Another process holds the lock of `data_folder`.
    AlreadyRunning {
        data_folder: PathBuf,
    },
    ReadModel(ReadModelError),
    Bind {
        address: SocketAddr,
        source: io::Error,
    },
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SettingsFile(e) => write!(f, "{e}"),
            Self::File(e) => write!(f, "{e}"),
            Self::AlreadyRunning { data_folder } => write!(
                f,
                "a server already runs on the data folder {}",
                data_folder.display()
            ),
            Self::ReadModel(e) => write!(f, "{e}"),
            Self::Bind { address, source } => write!(f, "cannot listen on {address}: {source}"),
        }
    }
}

impl Error for StartError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SettingsFile(e) => Some(e),
            Self::File(e) => Some(e),
            Self::AlreadyRunning { .. } => None,
            Self::ReadModel(e) => Some(e),
            Self::Bind { source, .. } => Some(source),
        }
    }
}

/// Formats the warning of the truncation `t`.
fn format_truncation_warning(t: &LogTruncation) -> String {
    format!(
        "truncated {} bytes without a line feed from the end of {}",
        t.truncation.removed_bytes,
        t.path.display()
    )
}

/// Formats the warning of the missing file `m`.
fn format_missing_file_warning(m: &MissingFileInLog) -> String {
    // The path of a file is relative to the folder of the log that names
    // it.
    format!(
        "the file {}, which an event of {} names, is gone",
        m.file
            .path
            .resolve_against(parent_folder(&m.log_path))
            .display(),
        m.log_path.display()
    )
}

/// Formats the warning of the unit `u`, damaged by the error `e`.
fn format_damaged_work_unit_warning(u: &WorkUnitKey, e: &LogError) -> String {
    format!("{u} is damaged and takes no command: {e}")
}

/// Returns one line for each thing that the read of the logs `l` in
/// `data_folder` found and that the owner should know, from its report `r`
/// and its damaged units: each log end that it truncated, each file that
/// an event names and that is gone, each damaged unit and each unit's
/// folder whose log starts no unit. A file that is gone has one line for
/// each event that names it.
fn warnings_of(data_folder: &Path, l: &LoadedLogs, r: &StartReport) -> Vec<String> {
    let truncations = r.truncations.iter().map(format_truncation_warning);
    let missing = r.missing_files.iter().map(format_missing_file_warning);
    let damaged = l.work_units.iter().filter_map(|(u, log)| {
        log.as_ref()
            .err()
            .map(|e| format_damaged_work_unit_warning(u, e))
    });
    let without_work_unit = r.folders_without_work_unit.iter().map(|u| {
        format!(
            "the folder {} holds no unit",
            work_unit_folder(data_folder, u).display()
        )
    });
    truncations
        .chain(missing)
        .chain(damaged)
        .chain(without_work_unit)
        .collect()
}

/// Returns the URL that the server advertises for the owner to open:
/// `public_url` where the settings set it, and else `http://` and the
/// address the listener bound.
fn advertised_url(s: &OwnerSettings, bound: SocketAddr) -> String {
    match &s.public_url {
        Some(u) => u.as_str().to_owned(),
        None => format!("http://{bound}"),
    }
}

/// A server that took its lock, read the logs, bound its listener and
/// wrote its record, and that does not serve yet. `serve` serves it.
pub struct BoundServer {
    /// The lock of the data folder. `serve` takes it out of this value and
    /// releases it only after every task ended, so that no second server
    /// starts while this one runs.
    lock: HeldLock,
    listener: TcpListener,
    /// Every log as the start loaded it, which `serve` hands to the tasks of
    /// the logs (ADR-17).
    loaded_logs: LoadedLogs,
    /// The data folder that the server serves, where the event store
    /// creates a new unit's log and which the greeting names.
    data_folder: PathBuf,
    /// The hosts that katai allows, which it built at its start, so
    /// that an edit of the settings file changes them only at the next
    /// start (ADR-7).
    allowed_hosts: AllowedHosts,
    pub advertised_url: String,
    pub warnings: Vec<String>,
}

/// Starts the server on the paths `f`: reads the settings, takes the
/// data folder's lock, reads every log, binds the listener and writes the
/// record.
///
/// Fails with `AlreadyRunning` where another server holds the lock, and
/// with `SettingsFile`, `File`, `ReadModel` or `Bind` where a step fails.
/// The record is written last, so a failed start writes none, unless it
/// fails after the record's rename.
pub fn start(f: &KataiPaths) -> Result<BoundServer, StartError> {
    // The start reads and checks everything before it listens, so that a
    // server that answers has its lock, its read model and its allowed hosts.
    //
    // 1. We read the settings first, so that a settings file with a
    //    parse error is reported whether or not a server runs.
    // 2. We take the lock of the data folder without waiting, and stop
    //    where another server holds it. It comes before the read of the
    //    logs, so that two servers never truncate the same log (ADR-7).
    // 3. We read every log of the data folder.
    // 4. We bind the listener.
    // 5. We build the hosts that katai allows from the settings and
    //    the bound address, its IP and its port. The server keeps them until
    //    it stops, so an edit of the settings file holds from the next start
    //    (ADR-7).
    // 6. We write the record with the address that the listener bound,
    //    which differs from the settings where they name port 0.

    // 1. read the settings
    let s = read_settings_file(f.owner_settings_file(), parse_owner_settings)
        .map_err(StartError::SettingsFile)?;

    // 2. take the lock
    let data_folder = f.data_folder();
    let record_path = server_record_path(data_folder);
    // `try_lock` locks `server.json.lock`, the lock file beside the record,
    // which the later write of the record leaves in place. `None` means
    // that another process holds the lock.
    let lock = try_lock(&record_path)
        .map_err(StartError::File)?
        .ok_or_else(|| StartError::AlreadyRunning {
            data_folder: data_folder.clone(),
        })?;

    // 3. read the logs
    let (loaded, report) = load_logs(data_folder).map_err(StartError::ReadModel)?;

    // 4. bind
    let address = s.bind_or_default();
    let bind_error = |source| StartError::Bind { address, source };
    let listener = TcpListener::bind(address).map_err(bind_error)?;
    let bound = listener.local_addr().map_err(bind_error)?;

    // 5. build the allowed hosts
    let hosts = allowed_hosts(&s, bound);

    // 6. write the record
    let record = ServerRecord {
        process_id: process::id(),
        address: bound,
        version: KATAI_VERSION.to_owned(),
    };
    // `serde_json` encodes a number, a socket address and a text without
    // failing, so the encoding cannot fail.
    let bytes = serde_json::to_vec(&record).expect("a server record encodes as JSON");
    // Where the sync of the data folder after the record's rename fails, the
    // start fails and the new record stays in place.
    write_atomic(&record_path, &bytes).map_err(StartError::File)?;
    Ok(BoundServer {
        lock,
        listener,
        warnings: warnings_of(data_folder, &loaded, &report),
        loaded_logs: loaded,
        data_folder: data_folder.clone(),
        allowed_hosts: hosts,
        advertised_url: advertised_url(&s, bound),
    })
}

/// What failed while the server was serving.
#[derive(Debug)]
pub enum ServeError {
    /// The runtime that runs the listener could not be built. `serve` of
    /// `main.rs` builds it before it calls `server::serve`, and reports this
    /// failure as a `ServeError` too.
    Runtime(io::Error),
    /// The listener could not be handed to the runtime.
    Listener(io::Error),
    /// The stop resolved to an error, as where the signal of Ctrl-C could
    /// not be set up.
    StopSignal(io::Error),
    /// A task of the event store panicked, which stopped the server. `first`
    /// is the first panic that the join of the tasks met, and `rest` holds
    /// the others in order. `other_error` holds the error that the serving
    /// or the stop signal gave beside the panics, where there is one.
    TasksPanicked {
        first: TaskPanic,
        rest: Vec<TaskPanic>,
        other_error: Option<Box<ServeError>>,
    },
}

impl fmt::Display for ServeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Runtime(e) => write!(f, "cannot build the runtime of the server: {e}"),
            Self::Listener(e) => write!(f, "cannot hand the listener to the runtime: {e}"),
            Self::StopSignal(e) => write!(f, "cannot wait for the signal to stop: {e}"),
            Self::TasksPanicked {
                first,
                rest,
                other_error,
            } => {
                // One line per panic, and the line of another error last.
                let lines = std::iter::once(first)
                    .chain(rest)
                    .map(|p| format!("a task of the logs panicked: {p}"))
                    .chain(other_error.iter().map(ToString::to_string));
                write!(f, "{}", lines.collect::<Vec<_>>().join("\n"))
            }
        }
    }
}

impl Error for ServeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Runtime(e) | Self::Listener(e) | Self::StopSignal(e) => Some(e),
            Self::TasksPanicked { first, .. } => Some(first),
        }
    }
}

/// What the serving ended with: a warning for each thing that the tasks of
/// the event store left for the owner, and the result of the stop.
#[derive(Debug)]
pub struct ServeOutcome {
    pub warnings: Vec<String>,
    pub result: Result<(), ServeError>,
}

/// Formats the warning of the failed truncation `w`.
fn format_failed_truncation_warning(w: &FailedTruncation) -> String {
    format!(
        "the log {} may hold bytes that a failed write left after offset {}, the end of its last synced line, and the next start reads them as a line or truncates them: {}",
        w.path.display(),
        w.synced_offset,
        w.error
    )
}

/// Returns the outcome of the serving. Each `FailedTruncation` that a task
/// left in `failed_truncations` gives a warning. Where the tasks panicked,
/// `panics` holds their texts, and the result is `TasksPanicked` with every
/// panic, and with `stopped` beside them where the serve or the stop failed.
/// Otherwise the result is `stopped`.
fn outcome_of(
    failed_truncations: &[FailedTruncation],
    panics: Vec<TaskPanic>,
    stopped: Result<(), ServeError>,
) -> ServeOutcome {
    let warnings = failed_truncations
        .iter()
        .map(format_failed_truncation_warning)
        .collect();
    let mut panics = panics.into_iter();
    let result = match panics.next() {
        None => stopped,
        Some(first) => Err(ServeError::TasksPanicked {
            first,
            rest: panics.collect(),
            other_error: stopped.err().map(Box::new),
        }),
    };
    ServeOutcome { warnings, result }
}

/// Serves the started server until `stop` resolves or a task of the event
/// store panics, then closes every log, waits for its tasks and gives the
/// lock back. A connection that cannot be accepted is tried again and ends
/// nothing. Returns the warnings of the tasks beside the result, which is
/// `Listener` where the listener cannot be handed to the runtime,
/// `TasksPanicked` where a task panicked, and `StopSignal` where `stop`
/// resolves to an error.
pub async fn serve(
    s: BoundServer,
    stop: impl Future<Output = io::Result<()>> + Send + 'static,
) -> ServeOutcome {
    // 1. We hand the listener to tokio, which takes a listener of the
    //    standard library only in non-blocking mode.
    // 2. We start the tasks of the event store: the writer of each log, its
    //    projection, which owns the log's read model, the unit starter, which
    //    starts each new unit, the index, which answers the lists of units,
    //    and the turn queue, which lets one command at a time check and
    //    write.
    //    They start here and not in `start`, because only `serve` has a
    //    runtime.
    // 3. We serve until `stop` resolves or a task's panic notice comes. A
    //    stop that fails, as a signal handler that could not be set up does
    //    at once, still ends the serving, and the shutdown keeps its error
    //    for the end of the serving.
    // 4. We close the mailboxes of the tasks and join every task, and only
    //    then give the data folder's lock back, so that a new server is let
    //    in only once every task ended and so closed its log (ADR-7). After
    //    the serve, a connection's task may still hold a copy of the
    //    router's state, and an append that it makes then gets `Stopped`.
    // 5. We return the outcome of the serving.

    let BoundServer {
        lock,
        listener,
        loaded_logs: loaded,
        data_folder,
        allowed_hosts: hosts,
        ..
    } = s;

    // 1. hand the listener to tokio
    let handed = listener
        .set_nonblocking(true)
        .and_then(|()| tokio::net::TcpListener::from_std(listener));
    let listener = match handed {
        Ok(l) => l,
        Err(e) => {
            return ServeOutcome {
                warnings: Vec::new(),
                result: Err(ServeError::Listener(e)),
            };
        }
    };

    // 2. start the tasks of the event store
    let (store, mut panic_notices) = start_event_store(loaded, data_folder);

    // 3. serve until the stop or a panic
    let (outcome, mut stopped) = oneshot::channel();
    let shutdown = async move {
        tokio::select! {
            // The receiver lives until the end of `serve`, so the send cannot
            // fail.
            s = stop => {
                outcome.send(s).ok();
            }
            // The event store holds a sender until the close, so the
            // channel gives no `None` while the serve runs.
            Some(()) = panic_notices.recv() => {}
        }
    };
    // On tokio's listener, axum's serve tries a failed accept again and
    // returns no error. Its signature still names one, which `Listener`
    // carries.
    let served = axum::serve(listener, router(Arc::clone(&store), hosts))
        .with_graceful_shutdown(shutdown)
        .await;

    // 4. close the mailboxes, join the tasks, then unlock
    let (failed_truncations, panics) = join_all_tasks(store.close()).await;
    drop(lock);

    // 5. return the outcome of the serving
    // A stop by a panic sends no outcome, and it counts as a stop without
    // error. A failed serve would drop the outcome of `stop`, but the serve
    // returns no error on tokio's listener.
    let stopped = served.map_err(ServeError::Listener).and_then(|()| {
        stopped
            .try_recv()
            .unwrap_or(Ok(()))
            .map_err(ServeError::StopSignal)
    });
    outcome_of(&failed_truncations, panics, stopped)
}
