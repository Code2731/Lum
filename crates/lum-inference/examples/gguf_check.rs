use std::path::Path;
use std::time::Duration;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let argument = std::env::args_os()
        .nth(1)
        .ok_or("GGUF 파일 경로가 필요합니다")?;
    let path = Path::new(&argument);
    let directory = path
        .parent()
        .and_then(Path::to_str)
        .ok_or("모델 폴더가 올바르지 않습니다")?;
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("모델 파일 이름이 올바르지 않습니다")?;
    if !path.is_file() {
        return Err("모델 파일이 없습니다".into());
    }
    tokio::time::timeout(
        Duration::from_secs(180),
        lum_inference::load_model(directory, filename, |message| eprintln!("{message}")),
    )
    .await??;
    eprintln!("모델 로드 완료. 짧은 추론 중");
    let result = tokio::time::timeout(
        Duration::from_secs(90),
        lum_inference::infer_once("한 단어로 인사해 주세요."),
    )
    .await??;
    if result.is_empty() {
        return Err("모델 응답이 비어 있습니다".into());
    }
    println!("기존 엔진 GGUF 로딩 및 추론 통과");
    Ok(())
}
