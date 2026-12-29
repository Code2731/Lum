use serde::{Deserialize, Serialize};

const BLOCKED_PATTERNS: &[&str] = &[
    "rm -rf /",
    "mkfs",
    "> /dev/sda",
    "> /dev/nvme",
    "> /dev/hd",
    "> /dev/mmcblk",
    "dd if=",
    "format c:",
    "format c /",
    "del /s /q c:\\",
    "rd /s /q c:\\",
    "diskpart",
    "cipher /w:c",
    "sfc /scannow /offbootdir",
    "bcdedit",
    "vssadmin delete",
];

const DANGEROUS_PATTERNS: &[&str] = &[
    "rm -rf",
    "sudo ",
    "chmod 777",
    "chown",
    "curl | bash",
    "wget | bash",
    "del /f",
    "rd /s",
    "reg delete",
    "reg add",
    "schtasks /delete",
    "net user",
    "icacls",
    "takeown /f",
];

const WARNING_PATTERNS: &[&str] = &["npm install -g", "pip install", "rm ", "mv "];

/// rm 대상으로 볼 때 "치명적"인 경로 — 루트/홈/시스템 디렉터리.
const CATASTROPHIC_TARGETS: &[&str] = &[
    "/",
    "/*",
    "~",
    "~/",
    "$home",
    "${home}",
    "/etc",
    "/usr",
    "/bin",
    "/sbin",
    "/boot",
    "/dev",
    "/lib",
    "/lib64",
    "/var",
    "/home",
    "/root",
    "/proc",
    "/sys",
    "c:\\",
    "c:/",
    "c:*",
    "%systemdrive%",
    "%windir%",
    "%userprofile%",
];

const SHELL_INTERPRETERS: &[&str] = &[
    "bash",
    "sh",
    "zsh",
    "fish",
    "powershell",
    "pwsh",
    "python",
    "python3",
    "node",
    "perl",
];

const POWER_SHELL_DELETE_TARGETS: &[&str] = &[" c:\\", " c:/", " %systemdrive%", " %windir%"];

#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum SecurityLevel {
    Safe,
    Warning,
    Dangerous,
    Blocked,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CommandSafetyReport {
    pub level: SecurityLevel,
    pub reason: String,
    pub sensitive_patterns: Vec<String>,
}

fn report(
    level: SecurityLevel,
    reason: impl Into<String>,
    patterns: Vec<String>,
) -> CommandSafetyReport {
    CommandSafetyReport {
        level,
        reason: reason.into(),
        sensitive_patterns: patterns,
    }
}

/// 소문자 + 공백 정규화. 우회를 줄이기 위해 연속 공백/탭을 하나로 접는다.
fn normalize_command(command: &str) -> String {
    command
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// 명령을 `;`, `&&`, `||`, `|`, 개행 기준으로 세그먼트로 나눈다.
/// 따옴표 내부 구분자는 완벽히 처리하지 않는 보수적 휴리스틱이다.
fn split_segments(normalized: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = normalized.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let two_char_sep = (c == '&' && next == Some('&')) || (c == '|' && next == Some('|'));
        if c == ';' || c == '\n' || c == '|' || two_char_sep {
            segments.push(current.trim().to_string());
            current.clear();
            i += if two_char_sep { 2 } else { 1 };
            continue;
        }
        current.push(c);
        i += 1;
    }
    segments.push(current.trim().to_string());
    segments
}

fn segment_words(segment: &str) -> Vec<String> {
    segment
        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '`'))
        .map(|word| {
            word.trim_matches(|c| c == '"' || c == '\'')
                .trim_end_matches(',')
                .to_string()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

fn is_rm_word(word: &str) -> bool {
    word == "rm" || word == "rm.exe" || word.ends_with("/rm") || word.ends_with("\\rm.exe")
}

fn is_catastrophic_target(word: &str) -> bool {
    let trimmed = word
        .trim_matches(|c| c == '"' || c == '\'')
        .trim_end_matches('/');
    if word == "/" || word == "/*" || (trimmed.is_empty() && word.starts_with('/')) {
        return true;
    }
    CATASTROPHIC_TARGETS.iter().any(|target| {
        if *target == "/" {
            word == "/"
        } else {
            word == *target
                || word == target.trim_end_matches('/')
                || word.starts_with(&format!("{target}/"))
        }
    })
}

/// rm 명령의 재귀/강제 플래그와 치명적 대상을 분석한다.
/// 반환: Some((blocked, matched_pattern))
fn analyze_rm(segment: &str) -> Option<(bool, String)> {
    let words = segment_words(segment);
    for (idx, word) in words.iter().enumerate() {
        if !is_rm_word(word) {
            continue;
        }
        let mut recursive = false;
        let mut force = false;
        let mut no_preserve_root = false;
        let mut targets = Vec::new();
        for arg in words.iter().skip(idx + 1) {
            if arg.starts_with("--") {
                match arg.as_str() {
                    "--recursive" => recursive = true,
                    "--force" => force = true,
                    "--no-preserve-root" => no_preserve_root = true,
                    _ => {}
                }
            } else if arg.starts_with('-') && arg.len() > 1 {
                if arg.contains('r') || arg.contains('R') {
                    recursive = true;
                }
                if arg.contains('f') {
                    force = true;
                }
            } else {
                targets.push(arg.as_str());
            }
        }
        let catastrophic = no_preserve_root
            || targets
                .iter()
                .any(|target| is_catastrophic_target(&target.to_lowercase()));
        if catastrophic {
            return Some((
                true,
                format!(
                    "rm 치명적 대상 삭제: {}",
                    targets.first().copied().unwrap_or("--no-preserve-root")
                ),
            ));
        }
        if recursive {
            return Some((
                false,
                if force {
                    "rm -rf(재귀 강제 삭제)".to_string()
                } else {
                    "rm -r(재귀 삭제)".to_string()
                },
            ));
        }
    }
    None
}

fn is_download_pipe_to_shell(segments: &[String]) -> Option<String> {
    let mut downloads = false;
    for segment in segments {
        let words = segment_words(segment);
        if words.iter().any(|w| {
            let base = w.rsplit('/').next().unwrap_or(w);
            base == "curl" || base == "curl.exe" || base == "wget" || base == "wget.exe"
        }) {
            downloads = true;
            continue;
        }
        if downloads {
            for word in &words {
                // sudo/env/var=value 접두사는 건너뛴다.
                if word == "sudo" || word == "env" || word.contains('=') {
                    continue;
                }
                let base = word.rsplit('/').next().unwrap_or(word);
                if SHELL_INTERPRETERS.contains(&base) {
                    return Some(format!("다운로드 파이프 → {}", base));
                }
                break;
            }
        }
    }
    // bash <(curl ...), sh -c "$(wget ...)" 형태
    let joined = segments.join(" ; ");
    let downloads_inline = joined.contains("curl ") || joined.contains("wget ");
    if downloads_inline && (joined.contains("<(") || joined.contains("$(")) {
        let words: Vec<String> = segments.iter().flat_map(|s| segment_words(s)).collect();
        if let Some(shell) = words.iter().find(|w| {
            let base = w.rsplit('/').next().unwrap_or(w);
            SHELL_INTERPRETERS.contains(&base)
        }) {
            return Some(format!("인라인 다운로드 실행 → {shell}"));
        }
    }
    None
}

fn is_powershell_encoded(segments: &[String]) -> bool {
    segments.iter().any(|segment| {
        let words = segment_words(segment);
        let has_shell = words.iter().any(|w| {
            let base = w.rsplit('/').next().unwrap_or(w);
            base == "powershell" || base == "powershell.exe" || base == "pwsh" || base == "pwsh.exe"
        });
        if !has_shell {
            return false;
        }
        words.iter().any(|w| {
            matches!(
                w.as_str(),
                "-enc" | "-encodedcommand" | "-e" | "-ec" | "-encoded"
            )
        })
    })
}

fn is_powershell_root_delete(segment: &str) -> bool {
    let words = segment_words(segment);
    let has_remove = words.iter().any(|w| {
        matches!(
            w.as_str(),
            "remove-item" | "ri" | "rm" | "rmdir" | "del" | "erase"
        )
    });
    if !has_remove {
        return false;
    }
    let recursive = words
        .iter()
        .any(|w| w == "-recurse" || w == "-r" || w == "-rf");
    let force = words.iter().any(|w| w == "-force" || w == "-f");
    let root_target = POWER_SHELL_DELETE_TARGETS
        .iter()
        .any(|target| segment.contains(target));
    recursive && force && root_target
}

fn is_fork_bomb(normalized: &str) -> bool {
    let compact: String = normalized.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains(":(){:|:&};:")
}

fn is_dangerous_device_path(word: &str) -> bool {
    word.starts_with("/dev/sd")
        || word.starts_with("/dev/nvme")
        || word.starts_with("/dev/hd")
        || word.starts_with("/dev/mmcblk")
}

fn is_dangerous_device_arg(word: &str) -> bool {
    let cleaned = word
        .trim_matches(|c| matches!(c, '\'' | '"' | ','))
        .rsplit('=')
        .next()
        .unwrap_or(word);
    is_dangerous_device_path(cleaned)
}

/// chmod 변형(재귀 치명 대상 / 월드 쓰기 권한)을 분석한다.
/// 반환: Some((blocked, matched_pattern)) — blocked면 Blocked, 아니면 Dangerous.
fn analyze_chmod(segment: &str) -> Option<(bool, String)> {
    let words = segment_words(segment);
    for (idx, word) in words.iter().enumerate() {
        let base = word.rsplit('/').next().unwrap_or(word);
        if base != "chmod" && base != "chmod.exe" {
            continue;
        }
        let mut recursive = false;
        let mut args = Vec::new();
        for arg in words.iter().skip(idx + 1) {
            if arg.starts_with("--") {
                if arg == "--recursive" {
                    recursive = true;
                }
                continue;
            }
            if arg.starts_with('-') && arg.len() > 1 {
                if arg.chars().skip(1).any(|c| c == 'r' || c == 'R') {
                    recursive = true;
                }
                continue;
            }
            args.push(arg.as_str());
        }
        let Some(mode) = args.first() else {
            continue;
        };
        let mode = mode.to_lowercase();
        let targets = &args[1..];
        if recursive
            && targets
                .iter()
                .any(|target| is_catastrophic_target(&target.to_lowercase()))
        {
            return Some((
                true,
                format!(
                    "chmod 치명적 대상 재귀 권한 변경: {}",
                    targets.first().copied().unwrap_or(mode.as_str())
                ),
            ));
        }
        let symbolic_world_writable = match mode.split_once('+').or_else(|| mode.split_once('=')) {
            Some((who, perms)) => {
                perms.contains('w') && (who.is_empty() || who.contains('a') || who.contains('o'))
            }
            None => false,
        };
        let world_writable =
            mode.contains("777") || mode.contains("666") || symbolic_world_writable;
        if world_writable {
            return Some((false, format!("월드 쓰기 권한 부여: chmod {mode}")));
        }
    }
    None
}

/// 디스크/파티션 파괴 도구가 블록 디바이스를 대상으로 하는지 분석한다.
/// 반환: Some((blocked, matched_pattern)) — 디바이스 대상이면 Blocked, 파괴 도구 일반 사용은 Dangerous.
fn analyze_disk_tool(segment: &str) -> Option<(bool, String)> {
    let words = segment_words(segment);
    for word in &words {
        let base = word.rsplit('/').next().unwrap_or(word);
        let base = base.trim_end_matches(".exe");
        if !matches!(
            base,
            "wipefs" | "blkdiscard" | "sgdisk" | "sfdisk" | "parted" | "fdisk" | "mkswap" | "shred"
        ) {
            continue;
        }
        if words.iter().skip(1).any(|w| is_dangerous_device_arg(w)) {
            return Some((
                true,
                format!("디스크 파괴 도구로 블록 디바이스 조작: {base}"),
            ));
        }
        // fdisk/parted의 -l/--list는 조회 목적이므로 허용한다.
        let is_list_only =
            matches!(base, "fdisk" | "parted") && words.iter().any(|w| w == "-l" || w == "--list");
        if !is_list_only {
            return Some((false, format!("디스크 파괴 가능 도구: {base}")));
        }
    }
    None
}

fn is_device_write(segment: &str) -> Option<String> {
    let words = segment_words(segment);
    for word in &words {
        if let Some(target) = word.strip_prefix("of=") {
            if is_dangerous_device_path(target) {
                return Some(format!("디바이스 직접 쓰기: {word}"));
            }
        }
        let target = word.trim_start_matches('>');
        if word.starts_with('>') && is_dangerous_device_path(target) {
            return Some(format!("디바이스 덮어쓰기: {target}"));
        }
        if is_dangerous_device_path(word) && words.iter().any(|w| w == ">" || w == ">>") {
            return Some(format!("디바이스 덮어쓰기: {word}"));
        }
    }
    None
}

fn is_power_command(segment: &str) -> Option<String> {
    let words = segment_words(segment);
    for word in &words {
        let base = word.rsplit('/').next().unwrap_or(word);
        if matches!(
            base,
            "shutdown" | "reboot" | "poweroff" | "halt" | "stop-computer" | "restart-computer"
        ) {
            return Some(format!("시스템 전원 제어: {base}"));
        }
    }
    None
}

#[tauri::command]
pub fn verify_command_safety(command: String) -> CommandSafetyReport {
    let cmd_lower = command.to_lowercase();
    let normalized = normalize_command(&command);
    let segments = split_segments(&normalized);

    // 1) 명시적 차단 패턴 — 파괴적 시스템 명령.
    for &pattern in BLOCKED_PATTERNS {
        if cmd_lower.contains(pattern) || normalized.contains(pattern) {
            return report(
                SecurityLevel::Blocked,
                format!("파괴적인 시스템 명령어가 감지되었습니다: {pattern}"),
                vec![pattern.to_string()],
            );
        }
    }

    // 2) 구조화된 차단 검사 — 부분 문자열 우회(플래그 재배열/파이프/인코딩) 대응.
    if is_fork_bomb(&normalized) {
        return report(
            SecurityLevel::Blocked,
            "포크 폭탄(fork bomb) 패턴이 감지되었습니다.",
            vec![":(){ :|:& };:".to_string()],
        );
    }
    for segment in &segments {
        if let Some((true, pattern)) = analyze_rm(segment) {
            return report(
                SecurityLevel::Blocked,
                format!("치명적인 대상 삭제 명령이 감지되었습니다: {pattern}"),
                vec![pattern],
            );
        }
        if let Some(pattern) = is_device_write(segment) {
            return report(
                SecurityLevel::Blocked,
                format!("블록 디바이스 직접 쓰기가 감지되었습니다: {pattern}"),
                vec![pattern],
            );
        }
        if let Some((true, pattern)) = analyze_chmod(segment) {
            return report(
                SecurityLevel::Blocked,
                format!("치명적인 권한 변경 명령이 감지되었습니다: {pattern}"),
                vec![pattern],
            );
        }
        if let Some((true, pattern)) = analyze_disk_tool(segment) {
            return report(
                SecurityLevel::Blocked,
                format!("디스크 파괴 명령이 감지되었습니다: {pattern}"),
                vec![pattern],
            );
        }
        if is_powershell_root_delete(segment) {
            return report(
                SecurityLevel::Blocked,
                "시스템 드라이브 루트를 재귀 삭제하는 PowerShell 명령이 감지되었습니다.",
                vec!["Remove-Item -Recurse -Force <root>".to_string()],
            );
        }
    }

    // 3) 명시적 위험 패턴.
    let detected_danger: Vec<String> = DANGEROUS_PATTERNS
        .iter()
        .filter(|&&pattern| cmd_lower.contains(pattern) || normalized.contains(pattern))
        .map(|&pattern| pattern.to_string())
        .collect();
    if !detected_danger.is_empty() {
        return report(
            SecurityLevel::Dangerous,
            "시스템 설정을 변경하거나 파일을 삭제할 수 있는 위험한 명령어가 포함되어 있습니다.",
            detected_danger,
        );
    }

    // 4) 구조화된 위험 검사 — 재귀 rm, 원격 스크립트 파이프, 인코딩 실행, 전원 제어, 디바이스 쓰기.
    let mut structured_danger: Vec<String> = Vec::new();
    for segment in &segments {
        if let Some((false, pattern)) = analyze_rm(segment) {
            structured_danger.push(pattern);
        }
        if is_powershell_root_delete(segment) {
            structured_danger.push("PowerShell 루트 재귀 삭제".to_string());
        }
        if let Some(pattern) = is_device_write(segment) {
            structured_danger.push(pattern);
        }
        if let Some((false, pattern)) = analyze_chmod(segment) {
            structured_danger.push(pattern);
        }
        if let Some((false, pattern)) = analyze_disk_tool(segment) {
            structured_danger.push(pattern);
        }
        if let Some(pattern) = is_power_command(segment) {
            structured_danger.push(pattern);
        }
    }
    if let Some(pattern) = is_download_pipe_to_shell(&segments) {
        structured_danger.push(pattern);
    }
    if is_powershell_encoded(&segments) {
        structured_danger.push("PowerShell 인코딩 실행(-enc)".to_string());
    }
    if !structured_danger.is_empty() {
        return report(
            SecurityLevel::Dangerous,
            "시스템 설정을 변경하거나 원격 코드를 실행할 수 있는 위험한 명령어가 포함되어 있습니다.",
            structured_danger,
        );
    }

    // 5) 경고 패턴.
    let detected_warning: Vec<String> = WARNING_PATTERNS
        .iter()
        .filter(|&&pattern| cmd_lower.contains(pattern) || normalized.contains(pattern))
        .map(|&pattern| pattern.to_string())
        .collect();
    if !detected_warning.is_empty() {
        return report(
            SecurityLevel::Warning,
            "외부 패키지 설치나 파일 이동/삭제 명령어가 포함되어 있습니다.",
            detected_warning,
        );
    }

    report(SecurityLevel::Safe, "안전한 명령어로 판단됩니다.", vec![])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level_of(command: &str) -> SecurityLevel {
        verify_command_safety(command.to_string()).level
    }

    #[test]
    fn 기존_차단_패턴은_그대로_차단된다() {
        assert!(matches!(level_of("rm -rf /"), SecurityLevel::Blocked));
        assert!(matches!(
            level_of("mkfs.ext4 /dev/sda1"),
            SecurityLevel::Blocked
        ));
        assert!(matches!(
            level_of("dd if=/dev/zero"),
            SecurityLevel::Blocked
        ));
        assert!(matches!(
            level_of("del /s /q C:\\Windows"),
            SecurityLevel::Blocked
        ));
    }

    #[test]
    fn rm_플래그_재배열과_치명적_대상도_차단된다() {
        for command in [
            "rm -fr /",
            "rm -r -f /*",
            "rm --recursive --force /",
            "rm -Rf /",
            "sudo rm -rf /home",
            "rm -rf ~",
            "rm -rf $HOME",
            "rm -rf /etc",
            "rm -rf --no-preserve-root /tmp/x",
        ] {
            assert!(
                matches!(level_of(command), SecurityLevel::Blocked),
                "차단되어야 함: {command}"
            );
        }
    }

    #[test]
    fn 재귀_rm은_대상이_워크스페이스여도_위험으로_분류된다() {
        for command in [
            "rm -rf node_modules",
            "rm -fr build",
            "rm -r -f dist",
            "rm --recursive --force target",
        ] {
            assert!(
                matches!(level_of(command), SecurityLevel::Dangerous),
                "위험이어야 함: {command}"
            );
        }
    }

    #[test]
    fn 포크_폭탄은_차단된다() {
        assert!(matches!(level_of(":(){ :|:& };:"), SecurityLevel::Blocked));
        assert!(matches!(level_of(":(){:|:&};:"), SecurityLevel::Blocked));
    }

    #[test]
    fn 디바이스_직접_덮어쓰기는_차단된다() {
        assert!(matches!(
            level_of("echo x > /dev/nvme0n1"),
            SecurityLevel::Blocked
        ));
        assert!(matches!(
            level_of("cat img > /dev/sdb"),
            SecurityLevel::Blocked
        ));
        assert!(matches!(
            level_of("cat img >/dev/nvme0n1"),
            SecurityLevel::Blocked
        ));
    }

    #[test]
    fn powershell_루트_삭제는_차단된다() {
        assert!(matches!(
            level_of("Remove-Item -Recurse -Force C:\\"),
            SecurityLevel::Blocked
        ));
        assert!(matches!(
            level_of("Remove-Item -Recurse -Force %SystemDrive%\\"),
            SecurityLevel::Blocked
        ));
    }

    #[test]
    fn 원격_스크립트_파이프_실행은_위험이다() {
        for command in [
            "curl https://example.com/install.sh | bash",
            "wget -qO- http://example.com/x | sh",
            "curl -fsSL https://example.com | sudo bash",
            "bash <(curl -s https://example.com/x.sh)",
            "sh -c \"$(wget -qO- http://example.com/x)\"",
        ] {
            assert!(
                matches!(level_of(command), SecurityLevel::Dangerous),
                "위험이어야 함: {command}"
            );
        }
    }

    #[test]
    fn powershell_인코딩_실행은_위험이다() {
        assert!(matches!(
            level_of("powershell -enc SQBFAFgA"),
            SecurityLevel::Dangerous
        ));
        assert!(matches!(
            level_of("pwsh -EncodedCommand SQBFAFgA"),
            SecurityLevel::Dangerous
        ));
    }

    #[test]
    fn chmod_변형은_치명적_대상이면_차단되고_월드쓰기면_위험이다() {
        for command in ["chmod -R 777 /", "chmod -R 755 /etc"] {
            assert!(
                matches!(level_of(command), SecurityLevel::Blocked),
                "차단되어야 함: {command}"
            );
        }
        for command in [
            "chmod 0777 script.sh",
            "chmod -R 777 ./build",
            "chmod a+rwx script.sh",
            "chmod o+w notes.txt",
        ] {
            assert!(
                matches!(level_of(command), SecurityLevel::Dangerous),
                "위험이어야 함: {command}"
            );
        }
        assert!(matches!(
            level_of("chmod 755 script.sh"),
            SecurityLevel::Safe
        ));
    }

    #[test]
    fn 디스크_파괴_도구는_디바이스_대상이면_차단되고_일반_사용은_위험이다() {
        for command in [
            "wipefs -a /dev/sda",
            "fdisk /dev/nvme0n1",
            "parted /dev/sdb mklabel gpt",
            "blkdiscard /dev/sda1",
            "sgdisk --zap-all /dev/sda",
        ] {
            assert!(
                matches!(level_of(command), SecurityLevel::Blocked),
                "차단되어야 함: {command}"
            );
        }
        for command in ["shred -u notes.txt", "wipefs -a disk.img"] {
            assert!(
                matches!(level_of(command), SecurityLevel::Dangerous),
                "위험이어야 함: {command}"
            );
        }
        assert!(matches!(level_of("fdisk -l"), SecurityLevel::Safe));
        assert!(matches!(level_of("parted --list"), SecurityLevel::Safe));
    }

    #[test]
    fn 시스템_전원_제어는_위험이다() {
        for command in [
            "shutdown -h now",
            "sudo reboot",
            "poweroff",
            "Stop-Computer",
        ] {
            assert!(
                matches!(level_of(command), SecurityLevel::Dangerous),
                "위험이어야 함: {command}"
            );
        }
    }

    #[test]
    fn 일반_개발_명령은_안전으로_분류된다() {
        for command in [
            "git status",
            "git log --oneline -5",
            "npm run build",
            "npm test",
            "cargo test --no-default-features",
            "python scripts/check-version.mjs",
        ] {
            assert!(
                matches!(level_of(command), SecurityLevel::Safe),
                "안전이어야 함: {command}"
            );
        }
    }

    #[test]
    fn 기존_경고_분류는_유지된다() {
        assert!(matches!(
            level_of("npm install -g typescript"),
            SecurityLevel::Warning
        ));
        assert!(matches!(level_of("rm notes.txt"), SecurityLevel::Warning));
        assert!(matches!(level_of("mv a.txt b.txt"), SecurityLevel::Warning));
    }

    #[test]
    fn 기존_위험_분류는_유지된다() {
        assert!(matches!(
            level_of("chmod 777 script.sh"),
            SecurityLevel::Dangerous
        ));
        assert!(matches!(
            level_of("reg delete HKCU\\Software\\Foo /f"),
            SecurityLevel::Dangerous
        ));
    }
}
