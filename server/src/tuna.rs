//! Туннель tuna.am (3.12.2026, просьба владельца «встрой все что можно»: CloudPub не открывался с мобильной сети).
//! Российский сервис, сервер по умолчанию в России (`--location=ru`), у каждого аккаунта бесплатно один постоянный
//! адрес `<прилагательное>-<существительное>-<4 цифры>.ru.tuna.am` (имя выдаёт tuna, выбрать нельзя). Вход - ключ API
//! из кабинета (`TUNA_API_KEY`, https://my.tuna.am/api_keys). Ограничение - 100 запросов в секунду на адрес.
//!
//! Клиент - с releases.tuna.am. Постоянных ссылок на версию у tuna нет (только `latest`), поэтому вместо SHA-256 (как у
//! CloudPub и fxTunnel) архив проверяется подписью OpenPGP ключа «Tuna Team (packages)»: ключ зашит ниже, без верной
//! подписи клиент не запускается.

use regex::Regex;
use std::io::Read;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;

const RELEASES: &str = "https://releases.tuna.am/tuna/latest";

/// Открытый ключ подписи пакетов tuna (RSA-4096, отпечаток 749D BCB8 6AF1 90F6 5959 EC20 339C BED3 BF00 2DB1,
/// https://releases.tuna.am/tuna.asc, проверен 03.12.2026): модуль n и показатель e.
const KEY_N: &str = concat!(
    "cc57409a694f337b4d9c00dfd15f85452cb0bc17e7bf6d8c48b158d5e2b5dd77a94e7738bfdbe7fe63b1ea88c28dee99904062cce944bb1b",
    "1a52f58d63c9c9686fee34d9f75a92b3cb1da3a7cdce38da1af8b13c700c082346fd93f71973293ae0fd3fc33d268301f0fb1f5128f8ff7d",
    "f0c6b0b8b816fc8913d46d2747dd7fab771a4fc4cd4e83f0a783b87e281d1eb18139d0c3eda2b81bf2145b2897552fa9ae3fd163b07f19fe",
    "5a0d56c17d10cd393847fee19c7087ecaf37d9f672a3b92357a2abdfa5ebfd2dccc0909b529c3194d146e71cbc90ef756d7294a5ea3e895a",
    "d3e6fb728661fb9f5e4070b76ea82dfcafc46ec34c620af3b976778ed2006f2368b63af8b51cc508812d46ea8bc1ff5d849944482f23e1a6",
    "793578cc269dbfc8947cb493fabbdc6538bc8d0a5f57956be33d3e4dcf5e7e852bd81bd4e903bdddb61af53e303fa162cd57a66a448ed547",
    "179cd249f4fb804af22f26f19699a10b49b42045526f4e58fe4ac820b3eb83f5e932910142f70b090909be8ce6b7cdf5d7ade85ee4c959d4",
    "12ab94dec715b6b6e6cccbdd6fc63bc7e08fc0dbced7dd3941808ab1a777aa30909d2cca0fac2770f8918b05d3a43ea7f0e46f8fa79bde25",
    "19f2fee7ab351e4af5e80924d5f08e87109863c09d574cf5758d6af4b16ad12acb60aa83356de3995cb9656ac7e0d6e7efb88c879d6a7484",
    "fe5864e2637d8f97",
);
const KEY_E: [u8; 3] = [0x01, 0x00, 0x01];
/// Тот же ключ, для сверки подпакета «отпечаток выпустившего» (если он есть в подписи).
const KEY_FPR: [u8; 20] = [
    0x74, 0x9D, 0xBC, 0xB8, 0x6A, 0xF1, 0x90, 0xF6, 0x59, 0x59, 0xEC, 0x20, 0x33, 0x9C, 0xBE, 0xD3, 0xBF, 0x00, 0x2D,
    0xB1,
];

/// Клиент сам печатает адрес: `https://brave-otter-4821.ru.tuna.am` (или случайный, если постоянный не указан).
pub static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"https://[a-z0-9-]+\.(?:ru|nl)\.tuna\.am").unwrap());
/// «Your permanent free domain: brave-otter-4821.ru.tuna.am. Use it with --subdomain=brave-otter-4821».
pub static FREE_SUB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"--subdomain=([a-z0-9-]{3,40})").unwrap());
pub static AUTH_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(unauthori[sz]ed|invalid (api )?key|invalid token|api key|forbidden|401|403|not logged|login required)",
    )
    .unwrap()
});
pub static TAKEN_ERROR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)domain already reserved").unwrap());

/// Архив клиента для этой системы.
fn asset(platform: &str) -> Option<&'static str> {
    Some(match platform {
        "darwin-arm64" => "tuna_darwin_arm64.tar.gz",
        "darwin-amd64" => "tuna_darwin_amd64.tar.gz",
        "linux-amd64" => "tuna_linux_amd64.tar.gz",
        "linux-arm64" => "tuna_linux_arm64.tar.gz",
        "windows-amd64" => "tuna_windows_amd64.zip",
        _ => return None,
    })
}

pub struct Tuna {
    dir: PathBuf,
}

impl Tuna {
    pub fn new(data: &std::path::Path) -> Self {
        Tuna { dir: data.join("tools/tuna") }
    }

    pub fn exe(&self) -> PathBuf {
        self.dir.join(if cfg!(windows) { "tuna.exe" } else { "tuna" })
    }

    pub fn pid_file(&self) -> PathBuf {
        self.dir.join("run.pid")
    }

    pub fn installed(&self) -> bool {
        self.exe().is_file()
    }

    /// Клиент на диске; нет - скачать, проверить подпись и распаковать. Старше двух недель - обновить (не вышло -
    /// работаем прежним).
    pub async fn ensure(&self, http: &reqwest::Client) -> anyhow::Result<PathBuf> {
        let exe = self.exe();
        let fresh = std::fs::metadata(&exe)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(14 * 86_400));
        if fresh {
            return Ok(exe);
        }
        match self.download(http).await {
            Ok(()) => Ok(exe),
            Err(e) if exe.is_file() => {
                tracing::warn!(error = %e, "tuna: не удалось обновить клиент, работаем прежним");
                Ok(exe)
            }
            Err(e) => Err(e),
        }
    }

    async fn download(&self, http: &reqwest::Client) -> anyhow::Result<()> {
        let key = super::access::platform().ok_or_else(|| anyhow::anyhow!("для этой системы нет клиента tuna"))?;
        let asset = asset(&key).ok_or_else(|| anyhow::anyhow!("для {key} нет клиента tuna"))?;
        let get = |url: String| async move {
            anyhow::Ok(http.get(url).timeout(Duration::from_secs(300)).send().await?.error_for_status()?.bytes().await?)
        };
        let bytes = get(format!("{RELEASES}/{asset}")).await?;
        let sig = get(format!("{RELEASES}/{asset}.sig")).await?;
        verify(&bytes, &sig)?;
        let name = if cfg!(windows) { "tuna.exe" } else { "tuna" };
        let bin = if asset.ends_with(".zip") { from_zip(&bytes, name)? } else { from_tar_gz(&bytes, name)? };
        std::fs::create_dir_all(&self.dir)?;
        let exe = self.exe();
        let part = exe.with_extension("part");
        std::fs::write(&part, bin)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&part, &exe)?;
        Ok(())
    }
}

/// Отдельная подпись OpenPGP (v4, RSA, PKCS#1 v1.5) над `data` ключом tuna. По RFC 4880: хеш берётся от данных,
/// хешируемой части пакета подписи и хвоста `04 FF <длина>`.
pub fn verify(data: &[u8], sig: &[u8]) -> anyhow::Result<()> {
    let bad = || anyhow::anyhow!("подпись клиента tuna не сошлась - не запускаем");
    let body = packet(sig, 2).ok_or_else(bad)?;
    if body.len() < 6 || body[0] != 4 || body[2] != 1 {
        return Err(bad());
    }
    let params = match body[3] {
        8 => &ring::signature::RSA_PKCS1_2048_8192_SHA256,
        9 => &ring::signature::RSA_PKCS1_2048_8192_SHA384,
        10 => &ring::signature::RSA_PKCS1_2048_8192_SHA512,
        _ => return Err(bad()),
    };
    let hashed_end = 6 + u16::from_be_bytes([body[4], body[5]]) as usize;
    let unhashed = body.get(hashed_end..hashed_end + 2).ok_or_else(bad)?;
    if issuer(&body[6..hashed_end]).is_some_and(|f| f != KEY_FPR) {
        return Err(anyhow::anyhow!("клиент tuna подписан чужим ключом - не запускаем"));
    }
    // Дальше: нехешируемые подпакеты, 2 байта начала хеша, MPI подписи.
    let mut p = hashed_end + 2 + u16::from_be_bytes([unhashed[0], unhashed[1]]) as usize + 2;
    let bits = body.get(p..p + 2).ok_or_else(bad)?;
    let len = (u16::from_be_bytes([bits[0], bits[1]]) as usize).div_ceil(8);
    p += 2;
    let s = body.get(p..p + len).ok_or_else(bad)?;
    let n = hex::decode(KEY_N).map_err(|_| bad())?;
    let mut padded = vec![0u8; n.len().saturating_sub(s.len())];
    padded.extend_from_slice(s);
    let mut msg = Vec::with_capacity(data.len() + hashed_end + 6);
    msg.extend_from_slice(data);
    msg.extend_from_slice(&body[..hashed_end]);
    msg.extend_from_slice(&[4, 0xff]);
    msg.extend_from_slice(&(hashed_end as u32).to_be_bytes());
    ring::signature::RsaPublicKeyComponents { n: &n[..], e: &KEY_E[..] }
        .verify(params, &msg, &padded)
        .map_err(|_| bad())
}

/// Тело первого пакета OpenPGP с тегом `tag` (старый и новый формат заголовка).
fn packet(b: &[u8], tag: u8) -> Option<&[u8]> {
    let c = *b.first()?;
    if c & 0x80 == 0 {
        return None;
    }
    let (t, start, len) = if c & 0x40 != 0 {
        let l = *b.get(1)? as usize;
        match l {
            0..=191 => (c & 0x3f, 2, l),
            192..=223 => (c & 0x3f, 3, ((l - 192) << 8) + *b.get(2)? as usize + 192),
            255 => (c & 0x3f, 6, u32::from_be_bytes(b.get(2..6)?.try_into().ok()?) as usize),
            _ => return None,
        }
    } else {
        let n = [1usize, 2, 4].get((c & 3) as usize).copied()?;
        let mut l = 0usize;
        for x in b.get(1..1 + n)? {
            l = (l << 8) | *x as usize;
        }
        ((c >> 2) & 0x0f, 1 + n, l)
    };
    (t == tag).then(|| b.get(start..start + len)).flatten()
}

/// Подпакет 33 («отпечаток выпустившего ключа») из хешируемой части подписи.
fn issuer(mut sub: &[u8]) -> Option<[u8; 20]> {
    while !sub.is_empty() {
        let first = sub[0] as usize;
        let (hdr, len) = match first {
            0..=191 => (1, first),
            192..=254 => (2, ((first - 192) << 8) + *sub.get(1)? as usize + 192),
            _ => (5, u32::from_be_bytes(sub.get(1..5)?.try_into().ok()?) as usize),
        };
        let p = sub.get(hdr..hdr + len)?;
        if p.first().map(|t| t & 0x7f) == Some(33) && p.len() == 22 && p[1] == 4 {
            return p[2..22].try_into().ok();
        }
        sub = &sub[hdr + len..];
    }
    None
}

fn from_zip(bytes: &[u8], name: &str) -> anyhow::Result<Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        if f.is_file() && f.name()?.rsplit('/').next() == Some(name) {
            let mut out = Vec::new();
            f.read_to_end(&mut out)?;
            return Ok(out);
        }
    }
    anyhow::bail!("в архиве tuna нет {name}")
}

fn from_tar_gz(bytes: &[u8], name: &str) -> anyhow::Result<Vec<u8>> {
    let mut t = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
    for e in t.entries()? {
        let mut e = e?;
        let file = e.header().entry_type().is_file();
        if file && e.path()?.file_name().and_then(|n| n.to_str()) == Some(name) {
            let mut out = Vec::new();
            e.read_to_end(&mut out)?;
            return Ok(out);
        }
    }
    anyhow::bail!("в архиве tuna нет {name}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_client_output() {
        let l = "Your permanent free domain: brave-otter-4821.ru.tuna.am. Use it with --subdomain=brave-otter-4821";
        assert_eq!(&FREE_SUB.captures(l).unwrap()[1], "brave-otter-4821");
        let up = "INF Forwarding https://brave-otter-4821.ru.tuna.am -> http://localhost:17480";
        assert_eq!(URL.find(up).unwrap().as_str(), "https://brave-otter-4821.ru.tuna.am");
        assert!(TAKEN_ERROR.is_match("Error: Domain already reserved"));
        assert_eq!(hex::decode(KEY_N).unwrap().len(), 512);
    }

    #[test]
    fn rejects_garbage_and_tampered_signatures() {
        assert!(verify(b"data", b"").is_err());
        assert!(verify(b"data", &[0x89, 0x00, 0x02, 4, 0]).is_err());
    }

    /// Настоящий архив и подпись с releases.tuna.am (скачать вручную): `TUNA_SIG_DIR=<папка> cargo test tuna`.
    #[test]
    fn verifies_real_release_if_present() {
        let Ok(dir) = std::env::var("TUNA_SIG_DIR") else { return };
        let dir = std::path::Path::new(&dir);
        for a in ["tuna_linux_amd64.tar.gz", "tuna_windows_amd64.zip"] {
            let data = std::fs::read(dir.join(a)).unwrap();
            let sig = std::fs::read(dir.join(format!("{a}.sig"))).unwrap();
            verify(&data, &sig).unwrap_or_else(|e| panic!("{a}: {e}"));
            let mut bad = data.clone();
            bad[1000] ^= 1;
            assert!(verify(&bad, &sig).is_err(), "{a}: испорченный архив не должен пройти");
        }
    }
}
