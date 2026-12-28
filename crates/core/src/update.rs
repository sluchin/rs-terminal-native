//! 新しいリリースを調べて, ダウンロードして, 入れ替えます.
//!
//! 入れ替えるのは, Linux のパッケージ (`deb`, `rpm`) と AppImage だけ. ダウンロードしたファイルは,
//! 版の番号を含む署名 (`tauri signer sign --app-version`) を確かめてから使う.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;

/// 最新のリリースの情報 (`latest.json`) の場所.
pub const MANIFEST: &str =
    "https://github.com/sluchin/rs-terminal-native/releases/latest/download/latest.json";
/// リリースのページ. この後に, タグを付ける.
const RELEASES: &str = "https://github.com/sluchin/rs-terminal-native/releases/tag/";
/// `latest.json` の大きさの上限 (バイト).
const MANIFEST_LIMIT: u64 = 1024 * 1024;
/// 更新のファイルの大きさの上限 (バイト).
const PACKAGE_LIMIT: u64 = 512 * 1024 * 1024;

/// 版の番号.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u64; 3]);

impl Version {
    /// `1.2.3` か `v1.2.3` の形を読みます. ほかの形なら [`None`].
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut next = || parts.next()?.parse().ok();
        let version = [next()?, next()?, next()?];
        parts.next().is_none().then_some(Self(version))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

/// 更新のファイル.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Package {
    /// ダウンロードする場所.
    pub url: String,
    /// minisign の署名 (4 行の文字列).
    pub signature: String,
}

/// リリース.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// 版の番号.
    pub version: Version,
    /// 形式ごとのファイル. キーは [`Kind::name`].
    pub packages: HashMap<String, Package>,
}

impl Release {
    /// `latest.json` を読みます.
    ///
    /// # Errors
    ///
    /// 書式が正しくないとき.
    pub fn parse(json: &[u8]) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Manifest {
            version: String,
            #[serde(default)]
            packages: HashMap<String, Package>,
        }
        let manifest: Manifest = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        let version = Version::parse(&manifest.version)
            .ok_or_else(|| format!("invalid version: {}", manifest.version))?;
        Ok(Self {
            version,
            packages: manifest.packages,
        })
    }

    /// リリースのページ.
    pub fn page(&self) -> String {
        format!("{RELEASES}v{}", self.version)
    }
}

/// 最新のリリースを調べます.
///
/// # Errors
///
/// 通信できないときと, 書式が正しくないとき.
pub fn latest(manifest: &str) -> Result<Release, String> {
    Release::parse(&fetch(manifest, MANIFEST_LIMIT)?)
}

/// ファイルを読み込む. `limit` バイトを超えたら, 失敗にする.
fn fetch(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(30 * 60)))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
    let body = response.body_mut().with_config().limit(limit);
    body.read_to_vec().map_err(|e| e.to_string())
}

/// 外のプログラムを動かして, 成功したかを返す関数.
pub type Run<'a> = &'a dyn Fn(&str, &[&OsStr]) -> io::Result<bool>;

/// 外のプログラムを動かします. 出力は捨てます.
///
/// # Errors
///
/// 起動できないとき.
pub fn run(program: &str, args: &[&OsStr]) -> io::Result<bool> {
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    Ok(status.success())
}

/// アプリの入れ方. 入れ替えられるものだけ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Debian のパッケージ.
    Deb,
    /// RPM のパッケージ.
    Rpm,
    /// AppImage. 値は, そのファイル.
    AppImage(PathBuf),
}

impl Kind {
    /// 動いているアプリの入れ方を調べます.
    ///
    /// # Arguments
    ///
    /// * `program` - 動いている実行ファイル.
    /// * `get` - 環境変数を読む関数.
    /// * `run` - 外のプログラムを動かす関数.
    ///
    /// # Returns
    ///
    /// 自分でビルドした実行ファイルなど, 入れ替えられないときは [`None`].
    pub fn detect(
        program: &Path,
        get: impl Fn(&str) -> Option<PathBuf>,
        run: Run<'_>,
    ) -> Option<Self> {
        // 環境変数は, ほかの AppImage のシェルから引き継ぐことがあるので, 中で動いているかを確かめる
        if let (Some(file), Some(directory)) = (get("APPIMAGE"), get("APPDIR")) {
            // `program` は, シンボリックリンクをたどった後のパスになっている
            if program.starts_with(directory.canonicalize().unwrap_or(directory)) {
                return Some(Self::AppImage(file));
            }
        }
        let owned = |tool, option: &str| {
            run(tool, &[option.as_ref(), program.as_os_str()]).unwrap_or(false)
        };
        let kind = if owned("dpkg-query", "-S") {
            Self::Deb
        } else if owned("rpm", "-qf") {
            Self::Rpm
        } else {
            return None;
        };
        // パッケージは `pkexec` で入れるので, 無ければダウンロードしても入れ替えられない
        let pkexec = run("pkexec", &["--version".as_ref()]).unwrap_or(false);
        pkexec.then_some(kind)
    }

    /// `latest.json` の中の名前.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Deb => "deb",
            Self::Rpm => "rpm",
            Self::AppImage(_) => "appimage",
        }
    }
}

/// 署名と, 署名に含まれる版の番号を確かめます.
///
/// 版を確かめるのは, 古い版のファイルを新しい版と偽って, 戻されないようにするため.
///
/// # Errors
///
/// 鍵か署名の書式が正しくないとき, 署名か版が合わないとき.
pub fn verify(data: &[u8], signature: &str, key: &str, version: Version) -> Result<(), String> {
    let key = PublicKey::decode(key).map_err(|e| e.to_string())?;
    let signature = Signature::decode(signature).map_err(|e| e.to_string())?;
    key.verify(data, &signature, false)
        .map_err(|e| e.to_string())?;
    let signed = signature
        .trusted_comment()
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
        .and_then(Version::parse);
    if signed == Some(version) {
        Ok(())
    } else {
        Err(format!("the signature is not for version {version}"))
    }
}

/// ダウンロードして署名を確かめた更新.
#[derive(Debug)]
pub struct Update {
    kind: Kind,
    data: Vec<u8>,
}

impl Update {
    /// 入れ方に合うファイルをダウンロードして, 署名を確かめます.
    ///
    /// # Errors
    ///
    /// 合うファイルが無いとき, 通信できないとき, 署名が合わないとき.
    pub fn download(release: &Release, kind: Kind, key: &str) -> Result<Self, String> {
        let name = kind.name();
        let package = release
            .packages
            .get(name)
            .ok_or_else(|| format!("the release has no {name} package"))?;
        let data = fetch(&package.url, PACKAGE_LIMIT)?;
        verify(&data, &package.signature, key, release.version)?;
        Ok(Self { kind, data })
    }

    /// 入れ替えます. パッケージでは, 管理者のパスワードを聞きます (`pkexec`).
    ///
    /// # Errors
    ///
    /// ファイルを書けないとき, パッケージの道具が失敗したとき.
    pub fn install(&self, run: Run<'_>) -> Result<(), String> {
        match &self.kind {
            Kind::Deb => self.install_package(run, "dpkg", "-i"),
            Kind::Rpm => self.install_package(run, "rpm", "-U"),
            Kind::AppImage(file) => self.replace(file).map_err(|e| e.to_string()),
        }
    }

    fn install_package(&self, run: Run<'_>, tool: &str, option: &str) -> Result<(), String> {
        // ほかの利用者がすり替えられないように, 自分だけが読み書きできるディレクトリに置く
        let directory = tempfile::tempdir().map_err(|e| e.to_string())?;
        let file = directory
            .path()
            .join(format!("update.{}", self.kind.name()));
        fs::write(&file, &self.data).map_err(|e| e.to_string())?;
        let args = [tool.as_ref(), option.as_ref(), file.as_os_str()];
        match run("pkexec", &args) {
            Ok(true) => Ok(()),
            Ok(false) => Err(format!("{tool} failed or was cancelled")),
            Err(error) => Err(format!("pkexec: {error}")),
        }
    }

    /// 途中で止まっても壊れないように, 隣に書いてから, 名前を変えて置き換える.
    fn replace(&self, file: &Path) -> io::Result<()> {
        let directory = file.parent().unwrap_or(Path::new("."));
        let mut new = tempfile::NamedTempFile::new_in(directory)?;
        io::Write::write_all(&mut new, &self.data)?;
        new.as_file().sync_all()?;
        fs::set_permissions(new.path(), fs::metadata(file)?.permissions())?;
        new.persist(file)?;
        Ok(())
    }
}
