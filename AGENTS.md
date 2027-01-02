# classpath-surfer

Gradle Java/Kotlin 프로젝트의 의존성 심볼을 정확한 classpath 단위로 인덱싱하고 조회하는 에이전트 전용 Rust CLI 도구.

## Project Status

- 알파 단계 — API, CLI 인터페이스, 구현 세부 사항, 기술 스택 모두 자유롭게 변경 가능
- 하위 호환성 보장 불필요, 과감한 리팩터링 환영
- 현재 CLI는 코딩 에이전트와 자동화만 지원하며 `find`, `show`, `sync` 세 커맨드만 제공

## Build & Test

### Prerequisites

`protoc` (Protocol Buffers compiler) — Kotlin metadata proto 컴파일에 필요:

```bash
# macOS
brew install protobuf
# Ubuntu/Debian
sudo apt install protobuf-compiler
# 확인
protoc --version
```

### Commands

```bash
cargo build                        # 빌드 (proto 자동 컴파일 포함)
cargo test --lib --test unit       # 유닛 테스트 (JDK 불필요)
cargo test --doc                   # 문서 예제
cargo test --test integration \
  --test integration_mutation \
  --test cli                       # 인테그레이션 + E2E (JDK 21 필요)
cargo test --test matrix \
  -- --test-threads=1              # JDK/Gradle 호환 매트릭스
cargo clippy -- -D warnings        # 린트
cargo fmt -- --check               # 포맷 검사
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps  # 문서 빌드 검증
```

## Architecture

- Gradle init script(`src/gradle/init_script.rs`)로 프로젝트/configuration별 classpath를 추출하고, `cafebabe`로 JAR의 `.class`를 파싱하여 심볼을 Tantivy 인덱스에 저장한다.
- 매니페스트는 각 JAR 아티팩트를 한 번씩 저장하고, 정확한 Gradle classpath를 순서가 있는 JAR 목록에 연결하며, 해석 실패도 기록한다.
- 아티팩트는 GAV만이 아니라 JAR 파일로 식별한다. 로컬 JAR는 크기와 mtime도 비교한다.
- 증분 인덱싱은 JAR 단위 diff를 사용한다. JAR의 기존 심볼을 삭제한 뒤 추가하고, 인덱스 커밋 후에만 매니페스트를 교체한다.
- Source JAR는 `ArtifactResolutionQuery`로 정확한 버전에 대해 요청한다.
- 조회 시 `configurations`, `sync_hint_paths`, 해당 파일 목록·크기·수정 시각을 비교한다. 기본 패턴은 최초 설정 파일에 기록한다. 명시한 목록은 기본값을 대체하고 `[]`는 파일 검사를 끈다. 로컬 JAR도 경고를 원할 때만 패턴에 넣는다.
- 기본 출력은 텍스트이며 전역 `--json`만 구조화 JSON을 선택한다. TTY 여부로 인터페이스를 바꾸지 않는다.

## Code Style

- Rust edition 2024, MSRV 1.94
- `anyhow::Result`를 모든 fallible 함수의 반환 타입으로 사용
- 사용자 대면 메시지는 `eprintln!`, 데이터 출력은 `println!`으로 stdout/stderr를 분리
- CLI 파싱에 clap derive 매크로 사용 (`ValueEnum`으로 열거형 옵션 검증)
- `#![deny(missing_docs)]` 적용 — 모든 `pub` 아이템에 `///` 문서 주석 필수
- 디컴파일러, 수집할 configuration, `sync_hint_paths`, Gradle timeout은 `.classpath-surfer/config.json`으로 설정

## CLI Contract

```text
classpath-surfer find [FQN_GLOB]      [--classpath] [--dependency] [--kind] [--access] [--limit]
classpath-surfer show <GAV> <FQN_OR_SYMBOL> [--classpath] [--lines START:END]
classpath-surfer sync                 [--rebuild]

Global:                               [--project-dir] [--json]
```

### Classpath 및 버전 선택

- `--classpath` 값은 `:app:runtimeClasspath`처럼 Gradle 프로젝트 경로와 configuration 이름의 정확한 조합이다.
- `find`와 `show`에서 `--classpath`가 없으면 수집한 모든 classpath를 조회한다.
- 알 수 없는 classpath는 유효한 값을 나열하는 오류로 처리한다.
- Gradle 해석에 실패한 classpath도 빈 결과가 아니라 오류로 처리한다.
- 모든 필터는 AND로 결합한다. `find`는 파라미터를 제외한 FQN 전체에 대소문자를 구분해 glob(`*`, `?`)을 적용한다. `--dependency`에도 glob을 허용한다.
- `show`는 정확한 GAV와 심볼(FQN 또는 파라미터 포함)을 순서대로 받는다. `--classpath`는 선택 사항이다. `Class#member`가 유일하면 파라미터를 생략할 수 있다. 둘 이상의 심볼이 일치하면 임의로 고르지 않고, 선택 가능한 명령을 모두 포함한 모호성 오류를 반환한다.

### 출력

- 데이터는 stdout, 진단·진행·경고·출력 제한 안내는 stderr로만 출력한다.
- `find`는 헤더 없는 8열 TSV로 심볼당 한 행을 출력한다. 열 순서는 `gav`, `symbol`, `kind`, `signature`, `classpaths`, `jar`, `source_jar`, `source_path`이다. classpaths는 쉼표로 구분하고 소스 경로가 없으면 해당 열을 비워 둔다. JSON은 평면 `results[]` 배열이다.
- `show`는 원본 클래스 선언부터 최대 200줄, 멤버는 앞뒤 각각 25줄을 출력한다. 디컴파일 결과나 위치를 모르는 파일은 기본으로 전체를 출력한다. `--lines START:END`는 1부터 세고 양 끝을 포함한다.
- 소스 stdout에는 줄 번호를 붙이지 않는다. ANSI 색상은 터미널 stderr 진단에만 사용하며 `NO_COLOR`를 존중한다.
- 결과 순서를 안정적으로 유지하고, 닫힌 파이프에서 패닉 없이 종료한다.
- 구조화 출력은 `Serialize` 가능한 `XxxOutput`을 사용하고 JSON 필드는 snake_case로 유지한다.

### 동기화와 조회

- `sync`는 항상 Gradle을 실행하고 이전 매니페스트와 비교해 증분 갱신한다. `sync --rebuild`는 전체를 다시 빌드한다.
- 조회 명령은 Gradle을 실행하지 않는다. 변경 감지 또는 최신성 확인 실패 시 stderr에 경고하고 기존 인덱스를 조회한다.
- 인덱스나 매니페스트가 없거나 호환되지 않으면 `classpath-surfer sync`를 안내한다.
- 에이전트는 의존성을 바꾼 뒤 다음 조회 또는 작업 완료 전에 빌드별로 한 번 동기화한다. 브랜치를 전환했거나 예상과 다른 버전이 나와 최신성이 의심되면 경고가 없어도 직접 동기화하고 다시 조회한다.
- `sync`의 종료 코드가 0이어도 stderr 또는 JSON의 `failures`에서 configuration 해석 실패를 확인한다.

### Exit code

- 0 = 성공. `find`의 빈 결과도 성공
- 1 = 일반 실패
- 2 = 사용법 오류(잘못된 인자)
- 3 = 리소스 없음(인덱스·매니페스트 없음/비호환, `show` 대상 없음 등)

## Key Paths

- `proto/kotlin_metadata.proto` — Kotlin 메타데이터 protobuf 스키마(prost-build로 자동 생성)
- `build.rs` — prost-build 설정(proto 컴파일)
- `scripts/sync-kotlin-proto.sh` — upstream Kotlin proto 동기화 도우미
- `src/cli/` — `find`, `show`, `sync` 핸들러와 공통 인덱스/classpath 검증
- `src/cli/render.rs` — 텍스트 렌더러
- `src/error.rs` — 분류된 CLI 에러 타입(`CliError`: exit code, error_code, retryable)
- `src/gradle/` — Gradle init script 및 실행기
- `src/index/` — Tantivy 스키마 정의, 읽기/쓰기
- `src/index/compat.rs` — 스키마 호환성 필수 필드 상수(`REQUIRED_FIELDS`)
- `src/manifest/` — JAR 아티팩트, 정확한 classpath, 해석 실패 매니페스트와 차분
- `src/output.rs` — 텍스트/JSON 출력 도우미
- `src/model/mod.rs` — 도메인 타입(`SymbolKind`, `AccessLevel`, `SearchResult` 등)
- `src/parser/` — JAR, classfile, descriptor 파싱, Kotlin 메타데이터 디코딩
- `src/source/decompiler.rs` — `Decompiler` enum(`Cfr`/`Vineflower`) 및 디컴파일 실행
- `src/staleness/` — 수집 설정과 `sync_hint_paths` 기반 변경 경고
- `.claude-plugin/` — Claude Code 플러그인 매니페스트(`plugin.json`, `marketplace.json`)
- `agents/classpath-surfer.md` — 통합 Claude Code 에이전트
- `skills/classpath-surfer/SKILL.md` — 세 커맨드를 모두 다루는 통합 Claude Code 스킬
- `tests/common/mod.rs` — 테스트 공유 인프라(LazyLock 공유 인덱스, 헬퍼, 매크로)
- `tests/unit.rs` — JDK 불필요 유닛 테스트
- `tests/integration.rs` — 공유 인덱스 기반 읽기 전용 인테그레이션 테스트
- `tests/integration_mutation.rs` — 프로젝트 수정이 필요한 인테그레이션 테스트
- `tests/matrix.rs` — JDK/Gradle 호환성 매트릭스 테스트
- `tests/cli.rs` — CLI 바이너리 서브프로세스 E2E 테스트

## Conventions

- 새 서브커맨드 추가 시 `src/cli/`에 모듈 생성 → `Commands` enum에 variant 추가 → `main.rs`에서 매칭
- Handler는 `Result<XxxOutput>`을 반환하고, 텍스트 렌더러와 `--json` 분기를 함께 추가
- CLI 계약이 바뀌면 영어/한국어 README와 통합 Claude Code 스킬·에이전트를 함께 갱신
- 인덱스 스키마 변경 시 `src/index/schema.rs` 수정 후 reader/writer를 동기화하고 `src/index/compat.rs`의 `REQUIRED_FIELDS`를 갱신
- Exporter, 파서, 인덱서 동작 변경 시 스키마가 그대로여도 `INDEX_VERSION`을 올려 기존 문서를 전체 리빌드
- 커밋 전 `cargo clippy && cargo fmt -- --check` 통과 확인
- 사용자 대면 문서(README, CONTRIBUTING, GitHub 템플릿 등)는 영어와 한국어를 공동 제1언어로 유지
- CHANGELOG 파일 없음 — 릴리즈 노트는 GitHub Releases로 관리
