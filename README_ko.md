<div align="center">

# classpath-surfer

**Gradle Java/Kotlin 프로젝트를 위한 고속 의존성 심볼 검색**

[![CI](https://github.com/rscarrera27/classpath-surfer/actions/workflows/ci.yml/badge.svg)](https://github.com/rscarrera27/classpath-surfer/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.94%2B-orange.svg)](https://www.rust-lang.org/)

해석된 classpath에 포함된 모든 클래스, 메서드, 필드를 인덱싱하고,<br>
CLI나 [Claude Code](https://claude.ai/claude-code)에서 즉시 검색할 수 있습니다.

[English](README.md) | [한국어](README_ko.md)

<!-- TODO: 데모 GIF 추가 — asciinema + agg로 TUI 검색 + show 녹화 -->

</div>

> [!WARNING]
> 이 프로젝트는 **알파** 단계입니다. API, CLI 플래그, 인덱스 포맷, 설정 스키마가 예고 없이 호환성이 깨지는 방식으로 변경될 수 있습니다. 사용에 유의하시고, 버그 리포트와 피드백은 언제든 환영합니다!

---

## 왜 필요한가요?

코딩 에이전트(Claude Code 등)가 Gradle Java/Kotlin 프로젝트에서 외부 라이브러리 심볼을 탐색할 때, `~/.gradle/caches/`를 무차별 탐색하거나, 실제 classpath와 무관한 아티팩트에 접근하거나, source JAR이 있는데도 디컴파일을 시도하는 등 비효율적인 행동을 반복합니다. 게다가 이 과정을 매번 처음부터 추론해야 합니다.

**classpath-surfer**는 해석된 classpath의 모든 심볼을 [Tantivy](https://github.com/quickwit-oss/tantivy) 기반 로컬 전문 검색 인덱스로 만들어 이 문제를 해결합니다. 에이전트와 사람 모두 심볼 검색과 소스 코드 열람을 즉시 수행할 수 있습니다.

## 주요 기능

| | 기능 | 설명 |
|---|------|------|
| :mag: | **심볼 검색** | 자동 FQN 감지, CamelCase 토큰 분리, 접두사 매칭을 지원하는 스마트 검색 — 종류, 의존성, 접근 수준, classpath별 필터링 |
| :zap: | **고속 인덱싱** | Gradle 프로젝트의 classpath를 자동 추출하여 rayon 병렬 JAR 파싱으로 수초 내 전체 인덱싱, GAV 단위 diff로 변경분만 증분 갱신 |
| :globe_with_meridians: | **코틀린 시그니처** | `@kotlin.Metadata` protobuf 디코딩으로 `suspend fun`, `data class` 등 코틀린 네이티브 시그니처 제공 |
| :package: | **JVM 언어 범용** | Java, Kotlin, Scala, Groovy, Clojure — 어떤 JVM 언어로 작성된 의존성이든 심볼 검색 가능 |
| :page_facing_up: | **소스 코드 조회** | 심볼에 자동 포커싱하여 전후 컨텍스트 표시; source JAR이 있으면 원본 소스, 없으면 CFR/Vineflower로 온디맨드 디컴파일 — Kotlin은 원본 `.kt` 소스와 디컴파일된 Java 뷰 함께 제공 |
| :robot: | **AI 에이전트 연동** | 모든 AI 에이전트를 위한 `--agentic` JSON 출력과 분류된 exit code; Claude Code 플러그인으로 스킬 추가 가능 |

## 빠른 시작

### 설치

> [!NOTE]
> 현재 사전 빌드된 바이너리는 **Apple Silicon (aarch64)** 에서만 제공됩니다. 다른 플랫폼이나 소스 빌드 방법은 [CONTRIBUTING_ko.md](CONTRIBUTING_ko.md)를 참고하세요.

```bash
brew install rscarrera27/tap/classpath-surfer
```

바이너리는 **`cpsurf`** 라는 단축 명령어로도 설치됩니다. `classpath-surfer` 대신 어디서든 사용할 수 있습니다:

```bash
cpsurf search symbol ImmutableList   # classpath-surfer search symbol ImmutableList과 동일
```

### 프로젝트 설정

```bash
cd your-gradle-project
classpath-surfer index init      # 설정 파일, Gradle init script 설치 후 초기 refresh 실행

# 인덱스가 정상적으로 생성되었는지 확인
classpath-surfer index status
# → 38 dependencies, 77,219 symbols indexed, 2.1 MB on disk
```

클래스패스를 추출하는 명령에서만 Gradle 설정 캐시와 프로젝트 격리(Isolated Projects)를 끕니다. 일반 빌드에는 기존 설정을 그대로 적용합니다. 초기화 스크립트는 `.classpath-surfer/`에 저장하며 추출할 때만 불러옵니다.

첫 추출이 실패하면 `index init`은 오류로 종료됩니다. Gradle 오류를 해결한 뒤 `classpath-surfer index refresh`로 다시 시도하세요.

### 기존 프로젝트에서 업그레이드하기

**0.7.0 이전에 만든 모든 인덱스**에는 버전 정보가 없습니다. CLI를 업그레이드한 뒤 각 프로젝트의 루트에서 한 번 갱신하세요.

```bash
classpath-surfer index refresh
classpath-surfer index status
```

첫 갱신은 의존성이 그대로여도 전체 인덱스를 다시 만듭니다. `--force`나 `index clean`은 필요 없습니다. 갱신 후에는 `Index version: 1`과 `Stale: no`가 표시됩니다. 이후 앱을 업데이트해도 인덱스 버전이 같으면 기존 인덱스를 계속 사용합니다.

`index status --agentic`에서 `index_version`은 저장된 정수 버전이며 버전 정보가 없으면 `null`입니다. `required_index_version`은 현재 CLI가 요구하는 버전입니다. 두 값이 다르면 검색과 소스 조회는 `INDEX_OUTDATED`를 반환합니다. `index refresh`를 실행한 뒤 원래 명령을 다시 실행하세요.

### 심볼 찾기

```bash
# "ImmutableList가 어떤 패키지에 있지?" — 이름만으로 검색
classpath-surfer search symbol ImmutableList

# "Immutable 뭔가가 있었는데…" — CamelCase 토큰 단위로 매칭
# ImmutableList, ImmutableMap, ImmutableSet 등이 모두 검색됨
classpath-surfer search symbol Immutable

# "kotlinx-coroutines에서 코루틴 시작하는 함수가 뭐였지?"
classpath-surfer search symbol launch --type method --dependency "org.jetbrains.kotlinx:*"

# "Guava에 어떤 심볼이 있는지 전부 보여줘"
classpath-surfer search symbol --dependency "com.google.guava:guava:*"

# "HTTP 클라이언트 관련 클래스 전부 보여줘"
classpath-surfer search symbol "Http*Client" --type class

# "compile에서만 보이는 어노테이션 찾기" (compile, runtime, testCompile, testRuntime, ...)
classpath-surfer search symbol Annotation --type class --classpath compile

# FQN도 그대로 넣으면 자동 감지
classpath-surfer search symbol com.google.common.collect.ImmutableList
```

### 소스 코드 보기

```bash
# 심볼 소스 보기 — 해당 심볼 전후 25줄에 자동 포커싱
classpath-surfer show com.google.common.collect.ImmutableList
classpath-surfer show com.google.common.collect.ImmutableList.of

# 컨텍스트 넓히기 / 전체 파일 보기
classpath-surfer show com.google.common.collect.ImmutableList --context 50
classpath-surfer show com.google.common.collect.ImmutableList --full

# Kotlin 소스는 원본 .kt 파일로 표시 (suspend fun, data class 등)
classpath-surfer show kotlinx.coroutines.CoroutineScope
```

Source JAR가 있으면 원본 소스를, 없으면 CFR/Vineflower로 자동 디컴파일합니다.

### 의존성 탐색

```bash
# 인덱스된 의존성 목록 — 각 의존성의 심볼 수와 classpath 표시
classpath-surfer search dep

# Netty 관련 의존성만 필터
classpath-surfer search dep "io.netty:*"

# runtime에만 포함된 의존성 확인
classpath-surfer search dep --classpath runtime
```

### 패키지 탐색

```bash
# 인덱스된 Java 패키지 목록 — 심볼 수 포함
classpath-surfer search pkg

# 패키지 패턴으로 필터
classpath-surfer search pkg "com.google.*"

# 특정 의존성의 패키지만 표시
classpath-surfer search pkg --dependency "com.google.code.gson:gson:*"

# classpath별 필터
classpath-surfer search pkg --classpath compile
```

패키지 검색 결과가 없으면 빈 목록을 반환합니다. 의존성을 제거하고 갱신하면 심볼이 남아 있지 않은 의존성과 패키지는 탐색 목록에서 사라집니다.

### AI 에이전트 / 스크립트 연동

```bash
# 모든 커맨드에 --agentic을 붙이면 구조화 JSON 출력
classpath-surfer search symbol ImmutableList --agentic
classpath-surfer show com.google.common.collect.ImmutableList --agentic

# 비-TTY에서는 자동으로 Plain 텍스트 출력 (파이프 친화적)
classpath-surfer search symbol ImmutableList | head
```

## 커맨드

| 커맨드 | 설명 |
|--------|------|
| `search symbol <query>` | 인덱스에서 심볼 검색 |
| `search dep [pattern]` | 인덱스된 의존성 목록과 심볼 수 표시 |
| `search pkg [pattern]` | 인덱스된 Java 패키지 목록 표시 |
| `show <fqn>` | 특정 심볼의 소스 코드 표시 (기본적으로 대상 심볼에 포커싱) |
| `index init` | Gradle init script, 기본 설정 후 초기 refresh 실행 |
| `index refresh` | Gradle로 classpath 추출 후 심볼 인덱스 빌드/업데이트 (인덱스 최신 시 Gradle 생략; `--force`로 강제) |
| `index status` | 인덱스 버전, 갱신 필요 여부, 의존성 수, 심볼 수, 디스크 사용량 확인 |
| `index clean` | 인덱스 데이터 삭제 |
| `--agentic` | 글로벌 플래그: AI 에이전트 및 스크립트용 구조화 JSON 출력 |

## 성능

Macbook Pro 2023(M2 Pro, 32GB)에서 42개 의존성 프로젝트(156,116 심볼 — Guava, Spring Core, Ktor, kotlinx-coroutines, OkHttp 등 포함) 기준 벤치마크:

### 검색 지연 시간

| 쿼리 유형 | 지연 시간 |
|----------|----------|
| 단순 키워드 (`ImmutableList`) | **872 µs** |
| FQN 정확 매칭 | **14 µs** |
| Glob (`Immutable*`) | **476 µs** |
| 타입 필터 적용 | **848 µs** |
| 의존성 필터 적용 | **873 µs** |

### 인덱싱 속도

| 작업 | 소요 시간 |
|------|----------|
| 전체 refresh (42개 의존성, 156K 심볼) | **1.88 s** |
| 증분 refresh (1개 의존성 제거) | **638 ms** |
| No-op refresh (변경 없음) | **177 µs** |

<details>
<summary>벤치마크 재현 방법</summary>

```bash
cargo bench --bench search
cargo bench --bench refresh
```

</details>

## 동작 원리

```mermaid
graph TD
    A["Gradle 프로젝트\n(gradlew)"] -- "init script가\nclasspathSurferExport 태스크 주입" --> B["classpath-manifest.json"]
    B --> C1["JAR #1"]
    B --> C2["JAR #2"]
    B --> CN["JAR #N"]
    C1 -- "cafebabe .class\n+ Kotlin 메타데이터" --> D
    C2 -- "심볼 추출" --> D
    CN --> D
    D["Tantivy 전문 검색 인덱스\nFQN · 이름 · camelCase 토큰"]
    D --> E1["search\n(TUI / Plain / JSON)"]
    D --> E2["show\n(소스 코드)"]
    D --> E3["status\n(변경 감지)"]
```

1. **추출** — 기본 빌드와 `includeBuild`로 포함한 빌드의 JVM 모듈에서 `compileClasspath`와 `runtimeClasspath`를 수집합니다. 이번 실행에서 생성된 모듈별 결과만 `classpath-manifest.json`에 병합합니다.
2. **파싱** — `cafebabe` 크레이트로 각 JAR을 열어 모든 `.class` 파일에서 클래스명, 메서드, 필드, 디스크립터, 접근 플래그를 추출합니다. Kotlin 클래스의 경우 `@kotlin.Metadata` 어노테이션을 protobuf(prost)로 디코딩하여 Kotlin 네이티브 시그니처를 생성합니다. `SourceFile` 속성으로 소스 언어를 판별합니다.
3. **인덱싱** — 추출된 심볼을 FQN, 단순 이름, camelCase 분리 토큰, 종류, 시그니처, GAV 필드와 함께 Tantivy 인덱스에 기록합니다.
4. **검색** — 전체 일치 건수를 계산하고 결과를 페이지로 나누기 전에 클래스패스 필터를 적용합니다.
5. **변경 감지** — 인덱스 버전을 먼저 확인합니다. 버전이 같으면 루트 잠금 파일 해시와 참여 프로젝트의 빌드 파일 수정 시각을 확인합니다. 입력이 바뀌면 `index refresh`가 의존성 목록을 다시 수집해 증분 갱신합니다.

## Claude Code 통합

classpath-surfer는 CLI 커맨드와 1:1로 대응하는 세 개의 [Claude Code 플러그인](https://claude.ai/claude-code) 스킬을 제공합니다:

| 스킬 | 용도 |
|------|------|
| `/search-classpath <query>` | 심볼, 의존성, 패키지 검색 |
| `/show-classpath-source <fqn>` | 정규화된 이름으로 소스 코드 표시 |
| `/classpath-index [action]` | 심볼 인덱스 관리 (init, refresh, status, clean) |

### 플러그인 설치

```bash
# Claude Code 내에서
/plugin marketplace add https://github.com/rscarrera27/classpath-surfer
/plugin install classpath-surfer
```

Claude Code가 외부 의존성 API를 직접 탐색하고 읽을 수 있게 해줍니다.

## 설정

`classpath-surfer index init`을 실행하면 `.classpath-surfer/config.json`이 없을 때만 아래 기본값으로 생성합니다. 기존 설정은 유지합니다.

```json
{
  "decompiler": "cfr",
  "decompiler_jar": null,
  "configurations": ["compileClasspath", "runtimeClasspath"],
  "no_decompile": false,
  "gradle_timeout": null
}
```

| 필드 | 설명 |
|------|------|
| `decompiler` | `"cfr"` 또는 `"vineflower"` |
| `decompiler_jar` | 디컴파일러 JAR 경로. 미설정 시 `CFR_JAR` 또는 `VINEFLOWER_JAR` 환경 변수 사용 |
| `configurations` | 해석할 Gradle 설정 |
| `no_decompile` | `false` (기본값). `true`이면 source JAR이 없을 때 디컴파일 대신 실패 |
| `gradle_timeout` | Gradle 실행 타임아웃 (초 단위). 기본값: 300 (5분). `--timeout` 플래그로도 설정 가능 |

CLI 플래그(`--decompiler`, `--configurations`, `--no-decompile`)가 설정 파일 값을 오버라이드합니다.

## 요구사항

- **Gradle 7.x, 8.x, 9.x** JVM 프로젝트를 지원합니다. 프로젝트의 `gradlew`를 우선 사용하고, 없으면 `PATH`의 `gradle`을 실행합니다.
- 인덱싱에는 프로젝트의 [Gradle 버전과 호환되는 JDK](https://docs.gradle.org/current/userguide/compatibility.html)가 필요합니다. `show`에서 디컴파일할 때도 Java를 사용합니다.

### 호환성 테스트

| Gradle | 테스트한 JDK | 검증 대상 |
|---|---|---|
| 7.0 | 11 | 복합 빌드와 증분 갱신 |
| 7.6.4 | 17 | Java 및 Kotlin 의존성 |
| 8.0 | 17 | 복합 빌드와 증분 갱신 |
| 8.5, 8.14 | 17, 21 | Java 및 Kotlin 의존성 |
| 8.14, 9.9.4 | 21 | 복합 빌드와 증분 갱신 |

[Spring Boot 4](https://docs.spring.io/spring-boot/system-requirements.html)는 Java 17 이상과 Gradle 8.14 이상인 8.x 또는 9.x가 필요합니다. 아래 조합에서는 Kotlin DSL에 Boot 플러그인과 의존성 BOM을 적용해 Spring MVC와 런타임 전용 H2 드라이버를 인덱싱합니다.

| JDK | Gradle | Spring Boot |
|---|---|---|
| 21 | 8.14 | 4.0.11 |
| 17 | 9.0.0 | 4.0.11 |
| 21 | 9.9.4 | 4.2.1 |

소스 빌드 요구사항은 [CONTRIBUTING_ko.md](CONTRIBUTING_ko.md)를 참고하세요.

## 기여

기여를 환영합니다! 자세한 내용은 [CONTRIBUTING_ko.md](CONTRIBUTING_ko.md)를 참고하세요.

## 라이선스

[Apache License, Version 2.0](LICENSE)으로 배포됩니다.

---

<div align="center">
<sub>Designed by a human. Built by <a href="https://claude.ai/claude-code">Claude Code</a>.</sub>
</div>
