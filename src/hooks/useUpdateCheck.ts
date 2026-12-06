import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";

interface UpdateInfo {
  latest: string;
  releaseUrl: string;
  releaseName: string;
}

/**
 * 업데이트 확인 전용 훅.
 * 인앱 자동 설치(서명 키 필요)는 사용하지 않고, 새 버전이 있으면 릴리스 페이지로 안내한다.
 */
export function useUpdateCheck() {
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checking, setChecking] = useState(true);
  const [checkError, setCheckError] = useState<string | null>(null);

  useEffect(() => {
    invoke<{ has_update: boolean; latest: string; release_url: string; release_name: string }>(
      "check_for_update",
    )
      .then((info) => {
        if (info.has_update) {
          setUpdateInfo({
            latest: info.latest,
            releaseUrl: info.release_url,
            releaseName: info.release_name,
          });
        }
      })
      .catch((error) => {
        setCheckError(String(error));
      })
      .finally(() => {
        setChecking(false);
      });
  }, []);

  return {
    updateInfo,
    checking,
    checkError,
    dismissUpdate: () => {
      setUpdateInfo(null);
      setCheckError(null);
    },
  };
}
