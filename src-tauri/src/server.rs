//! 运行环境与 DSH 服务进程管理：
//! 1. 首次启动解压内置依赖压缩包到数据目录（C1 离线方案）
//! 2. 清理上次遗留的服务进程（防孤儿堆积 / 多实例并发）
//! 3. 端口探测
//! 4. 用内置 Node 拉起 `dsh web`
//! 5. 健康检查 → 就绪后把主窗口导航到 DSH GUI
//! 6. 崩溃兜底 / 优雅退出
//! 7. 检查更新 / 指定版本更新 / 一键最新（版本清单 = release 发布文档）
//!
//! 跨平台：macOS / Windows（信号处理与 Node 路径按平台分支）

use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Url};

pub const DSH_VERSION: &str = "0.1.0-rc.6";

/// 发布清单（release 文档版本）地址。
/// 发布前替换为你的仓库地址，例如：
/// https://raw.githubusercontent.com/fisherlee/deepseek-app/main/docs/dsh-versions.json
/// 清单由 `scripts/update-manifest.mjs` 生成/更新，随仓库提交。
pub const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/fisherlee/deepseek-app/main/docs/dsh-versions.json";

/// 注入到用户 DSH 技能目录的技能模板（更新 dsh 技能）
const SKILL_MD: &str = include_str!("../assets/skill/update-dsh/SKILL.md");
const DSH_UPDATE_SCRIPT: &str =
    include_str!("../assets/skill/update-dsh/scripts/dsh-update.mjs");

const HEALTH_TIMEOUT: Duration = Duration::from_secs(180);
const POLL_INTERVAL: Duration = Duration::from_millis(300);
const LOG_TAIL_MAX: usize = 200;

// ---------------------------------------------------------------------------
// 版本号（简化 semver：主.次.修订[-预发布]）
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    nums: Vec<u64>,
    pre: Vec<String>,
}

fn parse_version(s: &str) -> Option<Version> {
    let (main, pre) = match s.split_once('-') {
        Some((a, b)) => (a, b),
        None => (s, ""),
    };
    let nums: Vec<u64> = main
        .split('.')
        .map(|p| p.parse::<u64>().ok())
        .collect::<Option<_>>()?;
    let pre: Vec<String> = if pre.is_empty() {
        Vec::new()
    } else {
        pre.split('.').map(str::to_string).collect()
    };
    Some(Version { nums, pre })
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering as O;
        for i in 0..self.nums.len().max(other.nums.len()) {
            let a = self.nums.get(i).copied().unwrap_or(0);
            let b = other.nums.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                O::Equal => continue,
                o => return o,
            }
        }
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => O::Equal,
            (true, false) => O::Greater, // 正式版 > 预发布版
            (false, true) => O::Less,
            (false, false) => {
                for i in 0..self.pre.len().max(other.pre.len()) {
                    let a = self.pre.get(i).cloned().unwrap_or_default();
                    let b = other.pre.get(i).cloned().unwrap_or_default();
                    if a == b {
                        continue;
                    }
                    let (na, nb) = (a.parse::<u64>().ok(), b.parse::<u64>().ok());
                    return match (na, nb) {
                        (Some(x), Some(y)) => x.cmp(&y),
                        (Some(_), None) => O::Less, // 数字段 < 字母段
                        (None, Some(_)) => O::Greater,
                        (None, None) => a.cmp(&b),
                    };
                }
                O::Equal
            }
        }
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

// ---------------------------------------------------------------------------
// 进程控制（跨平台封装：unix 用信号，windows 用 taskkill）
// ---------------------------------------------------------------------------

/// 优雅终止进程（unix: SIGTERM；windows: taskkill /T 不带 /F）
#[cfg(unix)]
fn kill_process(pid: i32, force: bool) {
    let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
    unsafe {
        libc::kill(pid, sig);
    }
}

/// 判断进程是否存活（unix: kill(pid,0)；windows: tasklist）
#[cfg(unix)]
fn process_alive(pid: i32) -> bool {
    let r = unsafe { libc::kill(pid, 0) };
    r == 0
}

#[cfg(windows)]
fn kill_process(pid: i32, force: bool) {
    let mut cmd = Command::new("taskkill");
    cmd.arg("/PID").arg(pid.to_string()).arg("/T");
    if force {
        cmd.arg("/F");
    }
    let _ = cmd.spawn();
}

#[cfg(windows)]
fn process_alive(pid: i32) -> bool {
    match Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
    {
        Ok(out) => String::from_utf8_lossy(&out.stdout).contains(&pid.to_string()),
        Err(_) => false,
    }
}

/// 等待进程退出，最多 wait_secs 秒；超时则强杀
fn terminate(pid: i32, wait_secs: u64) {
    kill_process(pid, false);
    let mut waited = 0u64;
    while waited < wait_secs {
        thread::sleep(Duration::from_millis(200));
        waited += 1;
        if !process_alive(pid) {
            return;
        }
    }
    kill_process(pid, true);
}

// ---------------------------------------------------------------------------
// 状态（状态页通过 get_status 轮询）
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize)]
pub struct Status {
    /// preparing | starting | ready | error
    pub state: String,
    /// preparing 阶段的 0-100
    pub progress: u32,
    pub detail: String,
    pub port: Option<u16>,
    pub log_tail: String,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            state: "starting".into(),
            progress: 0,
            detail: "正在启动…".into(),
            port: None,
            log_tail: String::new(),
        }
    }
}

static STATUS: OnceLock<Mutex<Status>> = OnceLock::new();
static LOG_TAIL: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();
static RUN_GEN: AtomicU32 = AtomicU32::new(0);

fn status_lock() -> &'static Mutex<Status> {
    STATUS.get_or_init(|| Mutex::new(Status::default()))
}

fn log_tail_lock() -> &'static Mutex<VecDeque<String>> {
    LOG_TAIL.get_or_init(|| Mutex::new(VecDeque::new()))
}

pub fn current_status() -> Status {
    let mut s = status_lock().lock().unwrap().clone();
    s.log_tail = log_tail_lock()
        .lock()
        .unwrap()
        .iter()
        .rev()
        .take(8)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    s
}

fn set_status(mut f: impl FnMut(&mut Status)) {
    let mut guard = status_lock().lock().unwrap();
    f(&mut guard);
}

fn fail(app: &AppHandle, detail: String) {
    set_status(|s| {
        s.state = "error".into();
        s.detail = detail.clone();
    });
    let _ = app.emit("app-status", current_status());
}

// ---------------------------------------------------------------------------
// 子进程句柄
// ---------------------------------------------------------------------------

struct ChildHandle {
    pid: Option<i32>,
    child: Option<Child>,
    exited: bool,
    quitting: bool,
    updating: bool,
}

impl Default for ChildHandle {
    fn default() -> Self {
        Self {
            pid: None,
            child: None,
            exited: false,
            quitting: false,
            updating: false,
        }
    }
}

static CHILD: OnceLock<Mutex<ChildHandle>> = OnceLock::new();

fn child_lock() -> &'static Mutex<ChildHandle> {
    CHILD.get_or_init(|| Mutex::new(ChildHandle::default()))
}

fn is_quitting() -> bool {
    child_lock().lock().unwrap().quitting
}

fn is_child_exited() -> bool {
    child_lock().lock().unwrap().exited
}

// ---------------------------------------------------------------------------
// 路径
// ---------------------------------------------------------------------------

struct Paths {
    node_bin: PathBuf,
    archive_dir: PathBuf,
    data_dir: PathBuf,
    runtime_dir: PathBuf,
    log_dir: PathBuf,
    log_file: PathBuf,
    state_file: PathBuf,
}

fn paths(app: &AppHandle) -> Paths {
    let resource = app.path().resource_dir().expect("resource dir");
    let data = app.path().app_data_dir().expect("app data dir");
    let log_dir = data.join("logs");
    let log_file = log_dir.join("server.log");
    let runtime_dir = data.join("runtime");
    let state_file = data.join("state.json");
    // Windows 的 Node 发行包结构：node.exe 在根目录；类 Unix 在 bin/node
    #[cfg(target_os = "windows")]
    let node_bin = resource.join("node").join("node.exe");
    #[cfg(not(target_os = "windows"))]
    let node_bin = resource.join("node").join("bin").join("node");
    Paths {
        node_bin,
        archive_dir: resource.join("runtime-assets"),
        data_dir: data,
        runtime_dir,
        log_dir,
        log_file,
        state_file,
    }
}

// ---------------------------------------------------------------------------
// 主流程
// ---------------------------------------------------------------------------

pub fn run(app: AppHandle) {
    let gen = RUN_GEN.fetch_add(1, Ordering::SeqCst) + 1;

    set_status(|s| {
        *s = Status::default();
    });

    let p = paths(&app);

    // 0. 准备运行环境信息与「更新 dsh」技能（写入 env.json + ~/.dsh/skills/update-dsh/）
    ensure_env_and_skill(&p);

    // 0b. 清理上次遗留的服务进程（防孤儿堆积 / 多实例并发共享 $DSH_HOME）
    cleanup_leftovers(&p);

    // 1. 内置 Node 必须存在
    if !p.node_bin.exists() {
        fail(
            &app,
            "内置 Node 运行时缺失，请重新安装 App（资源目录找不到 node 运行时）。".into(),
        );
        return;
    }

    // 2. 首次启动（或运行时丢失）：解压内置依赖压缩包
    if let Err(e) = ensure_deps(&p) {
        fail(&app, format!("运行环境准备失败：{e}"));
        return;
    }

    // 3. 端口探测
    let port = match find_free_port(3080) {
        Some(p) => p,
        None => {
            fail(&app, "找不到可用端口（3080-3120 均被占用）。".into());
            return;
        }
    };

    set_status(|s| {
        s.state = "starting".into();
        s.port = Some(port);
        s.detail = format!("正在启动服务（端口 {port}）…");
    });

    // 4. 拉起 dsh web
    let entry = p
        .runtime_dir
        .join("node_modules")
        .join("@deepseek-ai")
        .join("dsh")
        .join("lib")
        .join("bin.js");
    if !entry.exists() {
        fail(
            &app,
            format!(
                "找不到 dsh 入口：{}（依赖包可能损坏，将自动重新解压）。",
                entry.display()
            ),
        );
        let _ = fs::remove_dir_all(&p.runtime_dir);
        return;
    }

    fs::create_dir_all(&p.log_dir).ok();
    let mut cmd = Command::new(&p.node_bin);
    cmd.arg(&entry)
        .arg("web")
        .arg("--port")
        .arg(port.to_string())
        .current_dir(&p.data_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            fail(&app, format!("无法启动服务进程：{e}"));
            return;
        }
    };

    let pid = child.id() as i32;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    {
        let mut h = child_lock().lock().unwrap();
        h.pid = Some(pid);
        h.child = Some(child);
        h.exited = false;
        h.quitting = false;
        h.updating = false;
    }

    // 记录本次服务 pid + 端口，供下次启动清理孤儿
    let state = format!("{{\"pid\": {pid}, \"port\": {port}}}");
    let _ = fs::write(&p.state_file, state);

    // 日志泵（stdout/stderr → 文件 + 内存尾部）
    let log_file = p.log_file.clone();
    if let Some(out) = stdout {
        let lf = log_file.clone();
        let tail = log_tail_lock();
        thread::spawn(move || pump_lines(out, &lf, tail));
    }
    if let Some(err) = stderr {
        let lf = log_file.clone();
        let tail = log_tail_lock();
        thread::spawn(move || pump_lines(err, &lf, tail));
    }

    // 5. 健康检查线程：就绪后导航主窗口到 GUI
    let app_ready = app.clone();
    let ready_port = port;
    thread::spawn(move || {
        let deadline = Instant::now() + HEALTH_TIMEOUT;
        loop {
            if is_quitting() {
                return;
            }
            if TcpStream::connect(("127.0.0.1", ready_port)).is_ok() {
                thread::sleep(Duration::from_millis(600));
                if is_quitting() {
                    return;
                }
                set_status(|s| {
                    s.state = "ready".into();
                    s.detail = format!("服务已就绪（端口 {ready_port}）");
                });
                let url = Url::parse(&format!("http://127.0.0.1:{ready_port}")).unwrap();
                if let Some(w) = app_ready.get_webview_window("main") {
                    let _ = w.navigate(url);
                }
                let _ = app_ready.emit("app-status", current_status());
                return;
            }
            if Instant::now() > deadline {
                // 仅当没有更新的启动轮次时才报错（防更新/重启后旧线程误报）
                if RUN_GEN.load(Ordering::SeqCst) == gen {
                    let reason = if is_child_exited() {
                        "服务进程意外退出，请查看日志后重试。".to_string()
                    } else {
                        "服务启动超时，请查看日志后重试。".to_string()
                    };
                    fail(&app_ready, reason);
                }
                return;
            }
            thread::sleep(POLL_INTERVAL);
        }
    });

    // 6. 子进程退出监控
    let app_watch = app.clone();
    thread::spawn(move || {
        let child = child_lock().lock().unwrap().child.take();
        if let Some(mut c) = child {
            let status = c.wait();
            {
                let mut h = child_lock().lock().unwrap();
                h.exited = true;
                if h.quitting || h.updating {
                    return;
                }
            }
            if RUN_GEN.load(Ordering::SeqCst) == gen {
                let code = status.ok().and_then(|s| s.code());
                fail(
                    &app_watch,
                    format!("服务已停止（退出码 {code:?}），可点击重试。"),
                );
            }
        }
    });
}

/// 启动时清理上次遗留的服务：读 state.json（上次记录的 pid+port），
/// 若该进程还活着且端口仍被监听，则终止它。
/// 防止 App 被强退后遗留孤儿 dsh 服务占用端口、与新的实例并发共享 $DSH_HOME。
fn cleanup_leftovers(p: &Paths) {
    let text = match fs::read_to_string(&p.state_file) {
        Ok(t) => t,
        Err(_) => return,
    };
    let state: Option<(i32, u16)> = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| {
            let pid = v.get("pid").and_then(|x| x.as_i64())? as i32;
            let port = v.get("port").and_then(|x| x.as_i64())? as u16;
            Some((pid, port))
        });
    let (pid, port) = match state {
        Some(s) => s,
        None => return,
    };
    // 进程活着 && 端口确实可连 → 判定为上次遗留的服务，终止
    if process_alive(pid) && TcpStream::connect(("127.0.0.1", port)).is_ok() {
        terminate(pid, 3);
    }
    let _ = fs::remove_file(&p.state_file);
}

fn pump_lines<R: std::io::Read + Send + 'static>(
    reader: R,
    log_file: &Path,
    tail: &'static Mutex<VecDeque<String>>,
) {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_file)
        .ok();
    let mut buf = BufReader::new(reader);
    let mut line = String::new();
    loop {
        line.clear();
        match buf.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let trimmed = line.trim_end().to_string();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(f) = &mut file {
                    let _ = writeln!(f, "{trimmed}");
                }
                let mut g = tail.lock().unwrap();
                g.push_back(trimmed);
                if g.len() > LOG_TAIL_MAX {
                    g.pop_front();
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 依赖解压与版本标记
// ---------------------------------------------------------------------------

fn read_marker_version(runtime_dir: &Path) -> Option<String> {
    let marker = runtime_dir.join(".dsh-runtime.json");
    let text = fs::read_to_string(marker).ok()?;
    let v = serde_json::from_str::<serde_json::Value>(&text).ok()?;
    v.get("version").and_then(|x| x.as_str()).map(str::to_string)
}

fn write_marker(runtime_dir: &Path, version: &str, source: &str) -> std::io::Result<()> {
    let meta = format!(
        "{{\"version\": \"{version}\", \"installedAt\": \"{}\", \"source\": \"{source}\"}}",
        chrono_like_now()
    );
    fs::write(runtime_dir.join(".dsh-runtime.json"), meta)
}

/// 确保运行环境就绪：
/// - 已有版本标记（无论来自内置包还是更新功能）→ 直接复用，不重复解压
/// - 无标记（首次启动 / 运行时丢失/损坏）→ 从内置压缩包引导解压
fn ensure_deps(p: &Paths) -> Result<(), String> {
    if read_marker_version(&p.runtime_dir).is_some() {
        return Ok(());
    }

    // 找压缩包
    let entries = fs::read_dir(&p.archive_dir).map_err(|e| format!("读取资源目录失败：{e}"))?;
    let mut archive: Option<PathBuf> = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("dsh-") && (name.ends_with(".tar.gz") || name.ends_with(".tgz")) {
            archive = Some(entry.path());
            break;
        }
    }
    let archive = archive.ok_or_else(|| {
        "未找到内置依赖压缩包（runtime-assets/dsh-*.tar.gz）。".to_string()
    })?;

    set_status(|s| {
        s.state = "preparing".into();
        s.progress = 0;
        s.detail = "正在准备运行环境（首次启动，约需十几秒）…".into();
    });

    if p.runtime_dir.exists() {
        fs::remove_dir_all(&p.runtime_dir).map_err(|e| format!("清理旧运行环境失败：{e}"))?;
    }
    fs::create_dir_all(&p.runtime_dir).map_err(|e| format!("创建运行环境目录失败：{e}"))?;

    extract_tar_gz(&archive, &p.runtime_dir, |pct| {
        set_status(|s| {
            s.progress = pct;
            s.detail = format!("正在准备运行环境 {pct}%…");
        });
    })?;

    write_marker(&p.runtime_dir, DSH_VERSION, "bundle")
        .map_err(|e| format!("写版本标记失败：{e}"))?;

    set_status(|s| {
        s.progress = 100;
        s.detail = "运行环境就绪".into();
    });
    Ok(())
}

/// 解压 tar.gz 到 dest，带进度回调
fn extract_tar_gz(
    archive: &Path,
    dest: &Path,
    mut progress: impl FnMut(u32),
) -> Result<(), String> {
    let total = {
        let f = fs::File::open(archive).map_err(|e| format!("打开压缩包失败：{e}"))?;
        let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(f));
        ar.entries()
            .map_err(|e| format!("读取压缩包失败：{e}"))?
            .count()
            .max(1)
    };

    let f = fs::File::open(archive).map_err(|e| format!("打开压缩包失败：{e}"))?;
    let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(f));
    for (i, entry) in ar
        .entries()
        .map_err(|e| format!("读取压缩包失败：{e}"))?
        .enumerate()
    {
        let mut entry = entry.map_err(|e| format!("解压条目失败：{e}"))?;
        entry
            .unpack_in(dest)
            .map_err(|e| format!("解压失败：{e}"))?;
        let pct = ((i + 1) * 100 / total) as u32;
        if i % 200 == 0 {
            progress(pct);
        }
    }
    Ok(())
}

fn chrono_like_now() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".into())
}

// ---------------------------------------------------------------------------
// 检查更新 / 版本更新（版本清单 = release 发布文档）
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize, Deserialize)]
struct Manifest {
    #[serde(default)]
    versions: Vec<ManifestVersion>,
}

#[derive(Clone, Serialize, Deserialize)]
struct ManifestVersion {
    version: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    tarballs: HashMap<String, TarballEntry>,
}

#[derive(Clone, Serialize, Deserialize)]
struct TarballEntry {
    url: String,
    sha256: String,
}

#[derive(Clone, Serialize)]
pub struct VersionInfo {
    pub version: String,
    pub notes: String,
}

#[derive(Clone, Serialize)]
pub struct UpdateInfo {
    pub local_version: String,
    pub bundled_version: String,
    pub manifest_url: String,
}

/// 平台键：与 scripts/build-deps.mjs 的 `process.platform + "-" + process.arch` 保持一致
/// （node 的 process.platform 是 darwin/win32/linux，Rust 的 consts::OS 是 macos/windows/linux）
fn platform_key() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };
    format!("{os}-{}", std::env::consts::ARCH)
}

/// 发布清单地址：优先读数据目录 env.json 的 manifestUrl（可被技能/测试覆盖），
/// 否则用内置常量。
fn manifest_url(p: &Paths) -> String {
    if let Ok(text) = fs::read_to_string(p.data_dir.join("env.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(u) = v.get("manifestUrl").and_then(|x| x.as_str()) {
                if !u.is_empty() {
                    return u.to_string();
                }
            }
        }
    }
    MANIFEST_URL.to_string()
}

fn fetch_manifest() -> Result<Manifest, String> {
    let url = manifest_url(&paths_dummy());
    let resp = ureq::get(&url)
        .call()
        .map_err(|e| format!("获取版本清单失败：{e}（请检查网络或发布清单地址）"))?;
    let text = resp
        .into_string()
        .map_err(|e| format!("读取版本清单失败：{e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("版本清单解析失败：{e}"))
}

/// 写入运行环境信息 env.json（供「更新 dsh」技能脚本读取）并注入技能文件
fn ensure_env_and_skill(p: &Paths) {
    let _ = fs::create_dir_all(&p.data_dir);
    let env = serde_json::json!({
        "node": p.node_bin,
        "dataDir": p.data_dir,
        "runtimeDir": p.runtime_dir,
        "manifestUrl": MANIFEST_URL,
        "dshVersion": DSH_VERSION,
    });
    if let Ok(json) = serde_json::to_string_pretty(&env) {
        let _ = fs::write(p.data_dir.join("env.json"), json);
    }

    // 技能注入：$DSH_HOME/skills/update-dsh/（DSH 的 dsh-skill-filesystem 会自动扫描）
    let home = std::env::var("DSH_HOME").unwrap_or_else(|_| {
        std::env::var("HOME")
            .map(|h| format!("{h}/.dsh"))
            .unwrap_or_default()
    });
    let skill_dir = PathBuf::from(&home).join("skills").join("update-dsh");
    let scripts_dir = skill_dir.join("scripts");
    if fs::create_dir_all(&scripts_dir).is_err() {
        return;
    }
    let env_file = p.data_dir.join("env.json");
    let skill_md = SKILL_MD
        .replace("{{ENV_FILE}}", &env_file.display().to_string())
        .replace("{{NODE}}", &p.node_bin.display().to_string())
        .replace("{{SCRIPT}}", &scripts_dir.join("dsh-update.mjs").display().to_string());
    let _ = fs::write(skill_dir.join("SKILL.md"), skill_md);
    let _ = fs::write(scripts_dir.join("dsh-update.mjs"), DSH_UPDATE_SCRIPT);
}

/// 监听「更新 dsh」技能写入的 update-pending.json，触发真正的更新流程
static UPDATING: AtomicBool = AtomicBool::new(false);

pub fn spawn_update_watcher(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(1500));
        let p = paths(&app);
        let pending = p.data_dir.join("update-pending.json");
        if !pending.exists() || UPDATING.swap(true, Ordering::SeqCst) {
            continue;
        }
        let version = fs::read_to_string(&pending)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(str::to_string))
            .unwrap_or_default();
        let _ = fs::remove_file(&pending);
        let app2 = app.clone();
        thread::spawn(move || {
            let result = do_update(&app2, &version);
            UPDATING.store(false, Ordering::SeqCst);
            if let Err(e) = result {
                // 记录到日志文件，便于排查
                let log = app2
                    .path()
                    .app_data_dir()
                    .map(|d| d.join("logs/server.log"))
                    .unwrap_or_default();
                if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(log) {
                    let _ = writeln!(f, "[update] 自动更新失败：{e}");
                }
                fail(&app2, format!("自动更新失败：{e}"));
            }
        });
    });
}

fn sorted_versions(manifest: &Manifest) -> Vec<&ManifestVersion> {
    let mut vs: Vec<&ManifestVersion> = manifest.versions.iter().collect();
    vs.sort_by(|a, b| {
        // 版本号降序，无法解析的放最后
        match (parse_version(&b.version), parse_version(&a.version)) {
            (Some(x), Some(y)) => x.cmp(&y),
            _ => std::cmp::Ordering::Equal,
        }
    });
    vs
}

pub fn update_info() -> UpdateInfo {
    let p = paths_dummy();
    let local = read_marker_version(&p.runtime_dir).unwrap_or_else(|| DSH_VERSION.to_string());
    UpdateInfo {
        local_version: local,
        bundled_version: DSH_VERSION.to_string(),
        manifest_url: MANIFEST_URL.to_string(),
    }
}

fn paths_dummy() -> Paths {
    // get_update_info 只需要 runtime 目录；用 HOME 推导数据目录（不依赖 AppHandle）
    let home = std::env::var("HOME").unwrap_or_default();
    let data = PathBuf::from(home)
        .join("Library/Application Support/com.deepseek.harness.desktop");
    Paths {
        node_bin: PathBuf::new(),
        archive_dir: PathBuf::new(),
        data_dir: data.clone(),
        runtime_dir: data.join("runtime"),
        log_dir: data.join("logs"),
        log_file: data.join("logs").join("server.log"),
        state_file: data.join("state.json"),
    }
}

pub async fn check_updates_cmd() -> Result<Vec<VersionInfo>, String> {
    let manifest = tauri::async_runtime::spawn_blocking(fetch_manifest)
        .await
        .map_err(|e| format!("检查更新线程失败：{e}"))??;
    Ok(sorted_versions(&manifest)
        .into_iter()
        .map(|v| VersionInfo {
            version: v.version.clone(),
            notes: v.notes.clone(),
        })
        .collect())
}

pub async fn update_to_cmd(app: AppHandle, version: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || do_update(&app, &version))
        .await
        .map_err(|e| format!("更新线程失败：{e}"))?
}

pub async fn update_latest_cmd(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let manifest = fetch_manifest()?;
        let latest = sorted_versions(&manifest)
            .into_iter()
            .next()
            .ok_or_else(|| "发布清单为空".to_string())?;
        do_update(&app, &latest.version)
    })
    .await
    .map_err(|e| format!("更新线程失败：{e}"))?
}

fn do_update(app: &AppHandle, version: &str) -> Result<(), String> {
    // 1. 只允许更新到发布清单（release 文档）中的版本
    let manifest = fetch_manifest()?;
    let entry = manifest
        .versions
        .iter()
        .find(|v| v.version == version)
        .ok_or_else(|| format!("版本 {version} 不在发布清单中（仅支持 release 已发布版本）"))?;
    let plat = platform_key();
    let tb = entry
        .tarballs
        .get(&plat)
        .ok_or_else(|| format!("发布清单中没有 {plat} 平台的 {version} 安装包"))?;

    let p = paths(app);
    fs::create_dir_all(&p.data_dir).map_err(|e| format!("创建数据目录失败：{e}"))?;
    let tmp = p.data_dir.join(format!("dsh-{version}-{plat}.tar.gz"));

    // 2. 下载 + SHA256 校验
    set_status(|s| {
        s.state = "preparing".into();
        s.progress = 0;
        s.detail = format!("正在下载 dsh {version} …");
    });
    download(&tb.url, &tmp)?;
    let actual = sha256_of(&tmp);
    if actual != tb.sha256 {
        let _ = fs::remove_file(&tmp);
        return Err("下载文件校验失败（SHA256 不匹配），已放弃更新".into());
    }
    set_status(|s| {
        s.detail = "正在更新运行环境…".into();
        s.progress = 50;
    });

    // 3. 停止当前服务
    stop_server_child();

    // 4. 备份旧运行时 → 解压新版 → 失败自动回滚
    let bak = p.data_dir.join("runtime.bak");
    let _ = fs::remove_dir_all(&bak);
    if p.runtime_dir.exists() {
        fs::rename(&p.runtime_dir, &bak).map_err(|e| format!("备份旧运行环境失败：{e}"))?;
    }
    if let Err(e) = extract_tar_gz(&tmp, &p.runtime_dir, |_| {}) {
        restore_rollback(&p, &bak, &tmp);
        return Err(format!("解压新版本失败，已回滚：{e}"));
    }
    let entry_js = p
        .runtime_dir
        .join("node_modules/@deepseek-ai/dsh/lib/bin.js");
    if !entry_js.exists() {
        restore_rollback(&p, &bak, &tmp);
        return Err("新版本缺少 dsh 入口，已回滚".into());
    }
    let _ = fs::remove_dir_all(&bak);
    let _ = fs::remove_file(&tmp);

    // 5. 写版本标记 → 重启服务
    write_marker(&p.runtime_dir, version, "update").map_err(|e| format!("写版本标记失败：{e}"))?;
    set_status(|s| {
        s.progress = 100;
        s.detail = "更新完成，正在重启服务…".into();
    });
    let app2 = app.clone();
    thread::spawn(move || run(app2));
    Ok(())
}

fn restore_rollback(p: &Paths, bak: &Path, tmp: &Path) {
    let _ = fs::remove_dir_all(&p.runtime_dir);
    if bak.exists() {
        let _ = fs::rename(bak, &p.runtime_dir);
    }
    let _ = fs::remove_file(tmp);
}

fn stop_server_child() {
    let pid = {
        let mut h = child_lock().lock().unwrap();
        h.updating = true;
        let pid = h.pid.take();
        h.child = None;
        pid
    };
    if let Some(pid) = pid {
        terminate(pid, 3);
    }
}

fn download(url: &str, dest: &Path) -> Result<(), String> {
    let resp = ureq::get(url)
        .call()
        .map_err(|e| format!("下载失败：{e}"))?;
    let mut reader = resp.into_reader();
    let mut f = fs::File::create(dest).map_err(|e| format!("创建下载文件失败：{e}"))?;
    std::io::copy(&mut reader, &mut f).map_err(|e| format!("写入下载文件失败：{e}"))?;
    Ok(())
}

fn sha256_of(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    let Ok(mut f) = fs::File::open(path) else {
        return String::new();
    };
    let mut buf = Vec::new();
    if f.read_to_end(&mut buf).is_err() {
        return String::new();
    }
    let mut hasher = Sha256::new();
    hasher.update(&buf);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

// ---------------------------------------------------------------------------
// 端口 / 重启 / 日志 / 退出
// ---------------------------------------------------------------------------

fn find_free_port(start: u16) -> Option<u16> {
    (start..start + 40).find(|&port| TcpListener::bind(("127.0.0.1", port)).is_ok())
}

pub fn retry(app: AppHandle) {
    // 若仍有残留子进程，先杀掉
    let pid = {
        let mut h = child_lock().lock().unwrap();
        let pid = h.pid.take();
        h.child = None;
        h.exited = false;
        pid
    };
    if let Some(pid) = pid {
        terminate(pid, 1);
    }
    thread::spawn(move || run(app));
}

pub fn open_logs(app: &AppHandle) {
    let p = paths(app);
    fs::create_dir_all(&p.log_dir).ok();
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(&p.log_dir).spawn();
    #[cfg(target_os = "windows")]
    let _ = Command::new("explorer").arg(&p.log_dir).spawn();
}

pub fn shutdown(app: &AppHandle) {
    let p = paths(app);
    let pid = {
        let mut h = child_lock().lock().unwrap();
        h.quitting = true;
        h.pid.take()
    };
    if let Some(pid) = pid {
        // 优雅退出，最多等 3 秒，超时强杀
        terminate(pid, 3);
    }
    // 清理状态文件
    let _ = fs::remove_file(&p.state_file);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_ordering() {
        // 降序：正式版 > 预发布；rc 数字递增
        let mut vs = ["0.1.0", "0.1.0-rc.6", "0.1.0-rc.5", "0.1.10", "0.2.0"];
        vs.sort_by(|a, b| parse_version(b).cmp(&parse_version(a)));
        assert_eq!(
            vs,
            ["0.2.0", "0.1.10", "0.1.0", "0.1.0-rc.6", "0.1.0-rc.5"]
        );
    }

    #[test]
    fn version_parse() {
        assert!(parse_version("0.1.0-rc.6").is_some());
        assert!(parse_version("1.2.3").is_some());
        assert!(parse_version("0.1.0-rc.6.1").is_some());
        assert!(parse_version("abc").is_none());
    }
}
