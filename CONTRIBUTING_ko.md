# classpath-surfer 기여 가이드

[English](CONTRIBUTING.md) | [한국어](CONTRIBUTING_ko.md)

## 개발 환경 설정

- **Rust 1.94+** (MSRV) — [rustup](https://rustup.rs/)으로 설치
- **protoc** (Protocol Buffers 컴파일러) — 빌드 시 필요 (`brew install protobuf` / `apt install protobuf-compiler`)
- **JDK** (선택) — Gradle을 호출하는 E2E 테스트 실행 시 필요
- **[mise](https://mise.jdx.dev/)** (선택) — 자동 툴체인 관리

## 빌드 & 테스트

```bash
cargo build --release
cargo clippy -- -D warnings
cargo fmt -- --check
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
```

`target/release/classpath-surfer --version`으로 빌드를 확인합니다. `classpath-surfer`와 `cpsurf`를 로컬에 설치하려면 `cargo install --locked --path .`을 실행합니다.

### 테스트 실행

```bash
# 유닛 + 순수 로직 (JDK 불필요, 모든 환경)
cargo test --lib --test unit
cargo test --doc

# 인테그레이션 (JDK 21 필요)
cargo test --test integration --test integration_mutation --test cli

# JDK/Gradle 호환성 매트릭스 (CI에서 자동 실행)
JAVA_11_HOME=/path/to/jdk11 \
JAVA_17_HOME=/path/to/jdk17 \
JAVA_21_HOME=/path/to/jdk21 \
cargo test --locked --test matrix -- --test-threads=1
```

Gradle 테스트는 `JAVA_21_HOME`, `JAVA_17_HOME`, `JAVA_11_HOME` 또는 mise에 설치된 해당 버전의 Temurin을 찾습니다. JDK가 없으면 관련 테스트를 건너뛸 수 있습니다. `-- --nocapture`로 생략 사유를 확인하세요.

## 작업별 코드 위치

| 작업 | 관련 파일 |
|---|---|
| CLI 파싱과 출력 | `src/main.rs`, `src/cli/`, `src/output.rs`, `src/error.rs` |
| Gradle 수집과 JAR 식별 | `src/gradle/`, `src/manifest/` |
| 심볼 추출과 소스 조회 | `src/parser/`, `src/model/`, `src/source/` |
| Kotlin 메타데이터 | `proto/kotlin_metadata.proto`, `build.rs`, `scripts/sync-kotlin-proto.sh` |
| 검색과 인덱스 호환성 | `src/index/` |
| 설정과 변경 경고 | `src/config.rs`, `src/staleness/` |
| Claude Code 플러그인 | `.claude-plugin/`, `skills/classpath-surfer/SKILL.md`, `agents/classpath-surfer.md` |

인덱스 레이아웃과 업데이트 불변 조건은 [인덱싱 문서](docs/indexing.md)를 참고하세요.

## 새 서브커맨드 추가

1. `src/cli/`에 새 모듈을 생성합니다(예: `src/cli/my_command.rs`).
2. `src/main.rs`의 `Commands` enum에 variant를 추가합니다.
3. 직렬화 가능한 `XxxOutput` 구조체를 정의하고 핸들러가 `Result<XxxOutput>`을 반환하도록 합니다.
4. `src/cli/render.rs`에 크기가 제한된 텍스트 렌더러를 추가합니다.
5. `main.rs`에 텍스트/JSON 분기를 추가합니다. 전역 `--json` 옵션이 구조화 출력을 선택합니다.
6. stdout 데이터, stderr 진단, 안정적인 결과 순서, 빈 결과 동작, 종료 코드를 문서화합니다. 사용자 작업 흐름이 바뀌면 Claude Code 스킬과 에이전트도 함께 업데이트합니다.

CLI는 에이전트 중심으로 유지하세요. 조회 커맨드가 Gradle을 암묵적으로 실행해서는 안 되며, 출력은 기본적으로 또는 명시적 옵션으로 제한되어야 하고, 오류에는 구체적인 다음 커맨드를 제안해야 합니다.

## 종료 코드 규칙

| 코드 | 의미 |
|------|------|
| 0 | 성공. `find`와 `deps`의 빈 결과 포함 |
| 1 | 일반 실패 |
| 2 | 사용법 오류(잘못된 인자) |
| 3 | 리소스 없음. 인덱스나 매니페스트가 없거나 호환되지 않는 경우와 `show` 심볼이 없는 경우 포함 |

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
3. 위 검사를 실행하고 사용한 JDK와 건너뛴 테스트를 명시합니다.
4. `master` 브랜치를 대상으로 PR을 엽니다.
