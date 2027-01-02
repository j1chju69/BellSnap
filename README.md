# BellSnap

*Produced by Chun Jong-Un*

Windows용 단일 실행 파일(`BellSnap.exe`) 화면 캡쳐, 편집 및 병원 EMR **Lab. 요약** 도구입니다.

## 소개 및 사용 안내

- Windows의 시작과 함께 시스템 트레이에 실행하여서 시스템 트레이에 상주시켜 놓고 사용하실 수도 있고, 필요할 때에만 실행하여 띄워놓고 화면의 일부분을 캡처하여 clipboard에 저장하는 프로그램입니다.
- 기존의 clipboard에 화면을 캡처하여 저장하면 `Ctrl+C`, `Ctrl+V`로 방금 저장한 것만 불러서 붙일 수 있었지만, 이 프로그램에서는 캡처 히스토리와 편집 기능이 있어서 지나간 clipboard의 내용을 불러올 수도 있고, 간단한 화살표나 comment 등을 넣어서 편집하여 자신이 원하는 곳에 붙여 넣을 수도 있습니다.
- 특히 병원에서 환자를 돌보는 일을 하는 제게 EMR에 뜨는 환자분의 검사결과를 선택하여 `Ctrl+C`로 clipboard에 읽어 들인 다음에 **‘Lab. 요약’** 기능을 이용하면 경과기록에 붙이기 좋은 형식으로 변환하고 이상이 있는 부분에 붉은 색깔로 화살표를 달아서 표시해 주기 때문에 편하게 쓸 수 있습니다.
- 시스템 트레이에 상주하지 않을 때에는 **‘완전종료’**를 눌러서 끄시면 깔끔하게 메모리에서 비워집니다. 이처럼 프로그램 자체의 크기도 극히 작은 데다가 메모리도 거의 사용하지 않으니 일상적으로 편하게 쓰실 수 있습니다.

## 다운로드 (Download)

최신 Windows x64 실행 파일(`BellSnap.exe`)과 압축 파일(`BellSnap-windows-x64.zip`)은 [GitHub Releases](https://github.com/j1chju69/BellSnap/releases/latest)에서 바로 내려받아 실행할 수 있습니다.

## 미리보기 (Preview)

![BellSnap Main Window](docs/preview_main.png)

## 주요 기능

- **단일 GUI 앱**: `BellSnap.exe` 하나만 실행하면 모든 기능을 GUI 창에서 바로 쓸 수 있습니다.
- **ClearType 선명한 UI**: Windows 네이티브 ClearType(맑은 고딕) 렌더링으로 글자가 또렷하게 표시됩니다.
- **앱 아이콘 내장**: 탐색기, 바로가기, 작업 표시줄, Alt+Tab, 시스템 트레이에 전용 아이콘이 표시됩니다.
- **트레이 최소화 / 상주 선택**: **시스템 트레이로 최소화**하거나 **시스템 트레이에 상주** 옵션을 켜서 전역 단축키로 즉시 실행할 수 있습니다.
- **EMR Lab. 요약**: 클립보드에 복사한 EMR 검사결과 표를 경과기록용 포맷으로 자동 변환해 다시 클립보드에 복사합니다.
- **편집기 / OCR / 화면 위 띄우기 / 텍스트 히스토리**

## 실행 방법

Windows 10/11 (64비트)에서 별도 설치 없이 **`BellSnap.exe`를 더블클릭**하면 메인 창이 열립니다.

이미 실행 중(또는 트레이에 숨겨진 상태)일 때 `BellSnap.exe`를 다시 실행하면 기존 메인 창을 앞으로 가져옵니다.

## 메인 창 기능

| 영역 | 기능 |
|---|---|
| **캡쳐** | 영역 캡쳐 (`1`), 영역 캡쳐 후 편집 (`2`), 같은 영역 다시 캡쳐 (`3`), 주 모니터 전체 캡쳐 (`4`), **Lab. 요약 (`L`)** |
| **도구 및 기록** | 캡쳐 히스토리 / 편집기 (`5`/`H`), 복사한 텍스트 히스토리 (`6`/`T`), 저장 폴더 열기, 설정 파일 열기, 설정 다시 불러오기 |
| **실행 설정** | **시스템 트레이에 상주** ON/OFF, **Windows 시작 시 자동 실행** ON/OFF |
| **하단 버튼** | **시스템 트레이로 최소화** (`M`), **완전 종료** |

## Lab. 요약 사용법

1. 병원 EMR 검사결과 화면에서 표를 선택해 `Ctrl+C`로 클립보드에 복사합니다. (머리글 포함 여부와 관계없이 인식합니다.)
2. **BellSnap** 메인 창에서 **Lab. 요약**(`L`)을 누르거나 트레이 활성화 시 `Ctrl+Alt+L`을 누릅니다.
3. 아래와 같은 형식으로 변환되어 클립보드에 자동 복사되며, 미리보기 확인 창이 표시됩니다.

```text
Lab.
CBC: 3510↓ - 9.3↓ - 228k
Seg: 57.5%
Electrolyte: 144 - 3.6 - 105
sAlbu = 3.5, tChol = 104, TG = 93
OT/PT = 13 / 8
BUN/sCr = 10.5 / 0.7
CRP = 0.64↑
U/A: nitrite (-), RBC 소수 WBC 다수 bacteria 다수
```

- 소변검사(`U/A1`)의 `R.B.C` / `W.B.C`는 5 초과(또는 `Many`/`다수`/`TNTC`)이면 `다수`, 1~5이면 `소수`로 표시합니다.
- `Bacteria`, `Others`(`yeast like cell` 등) 소견도 자동으로 반영됩니다.
- 클립보드에 **RTF + HTML + 일반 텍스트** 3가지 형식을 동시에 복사하므로, 서식을 지원하는 EMR 입력창에서는 **`↑`/`↓`가 붙은 수치만 빨간색**으로 붙여넣어지고 일반 텍스트 입력창에서는 깨짐 없이 텍스트로 붙여넣어집니다. (명시적 검정 `\cf1` / `#000000` 복귀 처리로 빨간색 번짐 방지)

## 전역 단축키 (트레이 활성화 시)

| 단축키 | 동작 |
|---|---|
| `Ctrl+Alt+A` | 영역 캡쳐 |
| `Ctrl+Alt+S` | 같은 영역 다시 캡쳐 |
| `Ctrl+Alt+E` | 영역 캡쳐 후 편집 |
| `Ctrl+Alt+L` | 클립보드 EMR Lab. 요약 |
| `Ctrl+Alt+D` | 캡쳐 히스토리 (편집기) |
| `Ctrl+Alt+Q` | 복사한 텍스트 히스토리 |

## 설정

설정 파일 위치: `%APPDATA%\BellSnap\config\config.toml`

| 항목 | 기본값 | 설명 |
|---|---|---|
| `run_mode` | `"standalone"` | `standalone` (실행 시에만 작동) / `tray` (시스템 트레이 상주) |
| `save_dir` | 비어 있음 (`사진\Captures`) | 캡쳐 저장 폴더 |
| `copy` | `"image"` | `image`, `path`, `none` |
| `sound` | `true` | 캡쳐 효과음 |
| `history_size` | `20` | 편집기 최근 캡쳐 표시 수 |
| `history_layout` | `"right"` | `right`, `top` |
| `text_history_size` | `30` | 기억할 복사 텍스트 수 |
| `[hotkeys]` | 위 표 참고 | 전역 단축키 |

## 직접 빌드하기

```powershell
cargo build --release --locked
```

빌드 산출물은 `target\release\BellSnap.exe` 하나입니다.

## Credit

- **Produced by Chun Jong-Un**
- Based on [chalkak](https://github.com/kimjkeun/chalkak)
