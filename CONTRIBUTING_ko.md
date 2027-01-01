# classpath-surfer 기여 가이드

classpath-surfer에 관심을 가져주셔서 감사합니다! 이 가이드는 기여를 시작하는 데 필요한 정보를 제공합니다.

## 개발 환경 설정

- **Rust 1.94+** (MSRV) — [rustup](https://rustup.rs/)으로 설치
- **protoc** (Protocol Buffers 컴파일러) — 빌드 시 필요 (`brew install protobuf` / `apt install protobuf-compiler`)
- **JDK** (선택) — Gradle을 호출하는 E2E 테스트 실행 시 필요
- **[mise](https://mise.jdx.dev/)** (선택) — 자동 툴체인 관리

## 빌드 & 테스트

```bash
cargo build              # 빌드 (proto 자동 컴파일 포함)
cargo clippy             # 린트
cargo fmt -- --check     # 포맷 검사
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps  # 문서 빌드 검증
```

### 테스트 실행

```bash
# 유닛 + 순수 로직 (JDK 불필요, 모든 환경)
cargo test --test unit

# 인테그레이션 (JDK 21 필요)
cargo test --test integration --test integration_mutation --test cli

# JDK/Gradle 호환성 매트릭스 (CI에서 자동 실행)
JAVA_11_HOME=/path/to/jdk11 \
JAVA_17_HOME=/path/to/jdk17 \
JAVA_21_HOME=/path/to/jdk21 \
cargo test --locked --test matrix -- --test-threads=1
```

PR을 제출하기 전에 모든 검사가 통과해야 합니다.

## 아키텍처 개요

classpath-surfer는 파이프라인 아키텍처를 따릅니다:

1. **Gradle init script** (`src/gradle/`) — 대상 빌드에 주입되어 설정된 프로젝트/configuration classpath를 각각 해석합니다. `ArtifactResolutionQuery`로 정확한 의존성 버전의 source JAR를 요청하고 해석 실패를 기록합니다.
2. **Classpath 매니페스트** (`src/manifest/`) — 각 아티팩트를 한 번씩 저장하고, 정확한 Gradle classpath를 순서가 있는 아티팩트 목록에 연결하며, 실패를 기록합니다. 아티팩트는 GAV만이 아니라 JAR로 식별하며 로컬 JAR는 파일 크기와 수정 시각도 비교합니다.
3. **JAR 파싱** (`src/parser/`) — 고유한 각 JAR를 스캔하고 `cafebabe`로 `.class` 파일을 파싱하여 클래스, 메서드, 필드, 디스크립터, 접근 플래그를 추출합니다. Kotlin `@kotlin.Metadata`는 protobuf(prost)로 디코딩하여 코틀린 네이티브 시그니처를 생성합니다.
4. **Tantivy 인덱싱** (`src/index/`) — 심볼을 FQN, 이름, 종류, 시그니처, JAR 식별자와 함께 기록합니다. 정확한 classpath 소속 정보는 모든 심볼에 복제하지 않고 매니페스트에 유지합니다.
5. **소스 해석** (`src/source/`) — source JAR가 있으면 원본을 사용하고, 없으면 `config.json` 설정에 따라 CFR 또는 Vineflower로 필요할 때 디컴파일합니다.
6. **출력 렌더링** (`src/cli/`, `src/output.rs`) — 기본적으로 크기가 제한된 텍스트를 출력하고 전역 `--json` 옵션으로 구조화 JSON을 출력합니다. 데이터와 진단·출력 제한 안내는 각각 stdout과 stderr로 출력합니다.
7. **변경 감지** (`src/staleness/`) — 수집할 `configurations` 해시, lockfile, Gradle properties와 wrapper 버전, 프로젝트 빌드 파일, included build의 convention plugin 스크립트를 `sync` 때 저장한 스냅숏과 비교합니다. Decompiler 전용 설정과 timeout은 인덱스를 무효화하지 않습니다.
8. **에러 처리** (`src/error.rs`) — 분류된 종료 코드, 기계 판독 가능한 에러 코드, 에이전트가 다음에 실행할 수 있는 구체적인 행동을 제공합니다. 알 수 없거나 해석에 실패한 classpath와 모호한 `show` 일치 항목은 빈 결과나 임의 선택 대신 오류로 처리합니다.

인덱스 레이아웃과 업데이트 불변 조건은 [인덱싱 문서](docs/indexing.md)를 참고하세요.

## 새 서브커맨드 추가

1. `src/cli/`에 새 모듈을 생성합니다(예: `src/cli/my_command.rs`).
2. `src/cli/mod.rs`의 `Commands` enum에 variant를 추가합니다.
3. 직렬화 가능한 `XxxOutput` 구조체를 정의하고 핸들러가 `Result<XxxOutput>`을 반환하도록 합니다.
4. `src/cli/render.rs`에 크기가 제한된 텍스트 렌더러를 추가합니다.
5. `main.rs`에 텍스트/JSON 분기를 추가합니다. 전역 `--json` 옵션이 구조화 출력을 선택합니다.
6. stdout 데이터, stderr 진단, 안정적인 결과 순서, 빈 결과 동작, 종료 코드를 문서화합니다. 사용자 작업 흐름이 바뀌면 Claude Code 스킬과 에이전트도 함께 업데이트합니다.

CLI는 에이전트 중심으로 유지하세요. 조회 커맨드가 Gradle을 암묵적으로 실행해서는 안 되며, 출력은 기본적으로 또는 명시적 옵션으로 제한되어야 하고, 오류에는 구체적인 다음 커맨드를 제안해야 합니다.

## 인덱스 스키마 변경

`src/index/schema.rs`의 Tantivy 인덱스 스키마를 수정하는 경우, **반드시** reader(`src/index/reader.rs`), writer(`src/index/writer.rs`), `src/index/compat.rs`의 `REQUIRED_FIELDS` 상수를 함께 업데이트해야 합니다.

기존 문서를 다시 만들어야 하는 스키마, 심볼 추출 방식, classpath 수집 방식 변경 시 **스키마 자체가 그대로인 경우에도** `src/index/compat.rs`의 정수 `INDEX_VERSION`을 1 올립니다. 호환되는 릴리스에서는 값을 유지합니다. 호환되지 않는 인덱스에서 실행 가능한 오류를 반환하는지, `sync`가 필요한 리빌드를 수행하는지 확인하세요.

업데이트 방식을 변경할 때는 다음 불변 조건을 유지하세요:

- JAR의 새 심볼을 추가하기 전에 기존 심볼을 삭제하여 재시도 시 문서가 중복되지 않게 합니다.
- classifier나 같은 GAV의 파일이 누락되지 않도록 아티팩트를 GAV만이 아니라 JAR로 식별합니다.
- 인덱스 커밋이 성공한 뒤에만 매니페스트를 교체합니다.
- 정확한 classpath 소속 정보는 매니페스트에 유지하고 심볼 필터링 전에 적용합니다.

## 코드 스타일

- **Rust edition 2024**, MSRV 1.94
- 실패 가능한 모든 함수의 반환 타입으로 `anyhow::Result`를 사용합니다.
- 사용자 대면 메시지는 **stderr** (`eprintln!`), 데이터 출력은 **stdout** (`println!`)으로 분리합니다.
- CLI 인자 파싱에는 **clap derive 매크로**를 사용합니다.
- `#![deny(missing_docs)]` 적용 — 모든 `pub` 아이템에 `///` 문서 주석이 필요합니다.
- 사용자 대면 문서(README, CONTRIBUTING, GitHub 템플릿 등)는 영어와 한국어를 공동으로 유지합니다.

## PR 프로세스

1. 저장소를 포크하고 기능 브랜치를 생성합니다.
2. 변경 사항을 작성합니다.
3. 모든 검사를 통과하는지 확인합니다: `cargo fmt -- --check && cargo clippy -- -D warnings && cargo test --test unit`.
4. `master` 브랜치를 대상으로 PR을 엽니다.

## 프로젝트 구조

```text
project root
├── .claude-plugin/      # Claude Code 플러그인 매니페스트 및 마켓플레이스 설정
├── agents/              # 통합 Claude Code 에이전트 정의
├── skills/              # 통합 Claude Code 스킬(SKILL.md)
├── build.rs             # Proto 컴파일(prost-build)
├── docs/                # 인덱싱 설계 및 개발 문서
├── proto/               # Kotlin 메타데이터 protobuf 스키마
├── scripts/             # 도우미 스크립트(proto 동기화)
└── src/
    ├── main.rs          # CLI 진입점(clap)
    ├── cli/             # 서브커맨드 핸들러 + 텍스트 렌더러
    ├── config.rs        # .classpath-surfer/config.json
    ├── error.rs         # 분류된 CLI 에러 타입(종료 코드, 에러 코드)
    ├── gradle/          # Init script 및 Gradle 실행기
    ├── index/           # Tantivy 스키마, 리더, 라이터
    ├── manifest/        # 아티팩트, 정확한 classpath, 실패 매니페스트 모델
    ├── model/           # 핵심 타입 및 구조화 커맨드 출력
    ├── output.rs        # 텍스트/JSON 출력 도우미
    ├── parser/          # JAR / .class / 디스크립터 / Kotlin 메타데이터 파싱
    ├── source/          # 소스 리졸버 및 디컴파일러 통합
    └── staleness/       # Lockfile 및 빌드 스크립트 변경 감지
```

## 프로젝트 루트 파일

| 경로 | 설명 |
|------|------|
| `build.rs` | prost-build를 통한 proto 컴파일(`cargo build` 시 자동 실행) |
| `proto/` | Kotlin 메타데이터 protobuf 스키마(`kotlin_metadata.proto`) |
| `scripts/` | 도우미 스크립트(예: upstream proto 동기화용 `sync-kotlin-proto.sh`) |
| `docs/indexing.md` | 매니페스트 레이아웃, 인덱싱 흐름, 리빌드 불변 조건 |

## 종료 코드 규칙

| 코드 | 의미 |
|------|------|
| 0 | 성공. `find`와 `deps`의 빈 결과 포함 |
| 1 | 일반 실패 |
| 2 | 사용법 오류(잘못된 인자) |
| 3 | 리소스 없음. 인덱스나 매니페스트가 없거나 호환되지 않는 경우와 `show` 심볼이 없는 경우 포함 |
