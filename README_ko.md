<div align="center">

# classpath-surfer

**Gradle Java/Kotlin 프로젝트를 위한 고속 의존성 심볼 검색**

[![CI](https://github.com/rscarrera27/classpath-surfer/actions/workflows/ci.yml/badge.svg)](https://github.com/rscarrera27/classpath-surfer/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.94%2B-orange.svg)](https://www.rust-lang.org/)

Gradle이 해석한 classpath의 클래스, 메서드, 필드를 한 번 인덱싱하면<br>
CLI나 [Claude Code](https://claude.ai/claude-code)에서 로컬 검색으로 심볼과 소스 코드를 바로 찾을 수 있습니다.

[English](README.md) | [한국어](README_ko.md)

</div>

> [!WARNING]
> 이 프로젝트는 **알파** 단계입니다. API, CLI 플래그, 인덱스 포맷, 설정 스키마가 하위 호환성 없이 변경될 수 있습니다. 버그 리포트와 피드백은 언제든 환영합니다.

---

## 왜 필요한가요?

`:app:runtimeClasspath`는 라이브러리의 어느 버전을 쓸까요? 그 버전에서 메서드는 어디에 선언돼 있을까요? Gradle 캐시에는 같은 라이브러리의 여러 버전이 섞여 있고, 모듈마다 사용하는 버전도 다를 수 있습니다.

**classpath-surfer**는 Gradle이 프로젝트와 configuration별로 해석한 JAR를 [Tantivy](https://github.com/quickwit-oss/tantivy)로 인덱싱합니다. 심볼 이름으로 검색하고 특정 classpath로 범위를 좁혀 해당 버전의 소스를 읽을 수 있습니다. 조회할 때는 Gradle을 실행하지 않습니다.

코딩 에이전트와 자동화를 위한 네 가지 CLI 명령을 제공합니다. 기본 출력은 간결한 텍스트이며 `--json`을 지정하면 구조화된 JSON을 반환합니다.

## 주요 기능

| | 기능 | 설명 |
|---|------|------|
| :mag: | **심볼 검색** | 이름, FQN, glob으로 심볼을 찾고 종류, 의존성, 접근 수준, 정확한 classpath로 필터링 |
| :dart: | **classpath에 맞는 정확한 버전** | 빌드 전체의 `compile`/`runtime` 레이블 대신 `:app:runtimeClasspath` 같은 Gradle 프로젝트 경로와 configuration 조합 선택 |
| :zap: | **증분 동기화** | `sync` 실행마다 Gradle로 classpath를 해석하고 새로 추가되거나 변경된 JAR만 인덱싱 |
| :globe_with_meridians: | **코틀린 시그니처** | `@kotlin.Metadata` protobuf 디코딩으로 `suspend fun`, `data class` 같은 코틀린 네이티브 시그니처 제공 |
| :package: | **JVM 언어 범용** | Java, Kotlin, Scala, Groovy, Clojure 등 JVM 언어로 작성된 의존성의 심볼 조회 |
| :page_facing_up: | **제한된 소스 조회** | source JAR를 우선 사용하고 없으면 CFR/Vineflower로 디컴파일하며, 클래스와 멤버 출력을 기본적으로 제한 |
| :robot: | **에이전트 중심 출력** | 안정적인 순서의 파이프 친화적 텍스트, 데이터 stdout/진단 stderr 분리, 선택적 JSON과 분류된 exit code 제공 |

## 빠른 시작

### 설치

> [!NOTE]
> 현재 사전 빌드된 바이너리는 **Apple Silicon (aarch64)** 에서만 제공됩니다. 다른 플랫폼이나 소스 빌드 방법은 [CONTRIBUTING_ko.md](CONTRIBUTING_ko.md)를 참고하세요.

```bash
brew install rscarrera27/tap/classpath-surfer
```

바이너리는 **`cpsurf`**라는 단축 명령어로도 설치되며 `classpath-surfer` 대신 사용할 수 있습니다:

```bash
cpsurf find ImmutableList   # classpath-surfer find ImmutableList와 동일
```

### 프로젝트 설정 및 업데이트

```bash
cd your-gradle-project
classpath-surfer sync
```

`sync`는 추적하는 파일에 변화가 없어도 매번 Gradle을 실행합니다. 최초 설정을 처리하고 classpath 구성을 갱신하며, 사라진 심볼을 삭제하고 새로 추가되거나 변경된 JAR만 인덱싱합니다. JSON의 `up_to_date`는 Gradle 실행 결과 매니페스트가 그대로였다는 뜻입니다.

`find`, `show`, `deps`는 Gradle을 실행하지 않고 마지막으로 동기화한 인덱스를 조회합니다. 추적하는 입력이 바뀌었거나 최신 여부를 확인할 수 없으면 stderr에 경고를 출력하고 조회를 계속합니다. 경고는 출력 데이터나 종료 코드에 영향을 주지 않습니다. 모든 변경을 감지할 수는 없으므로 의존성을 바꾼 뒤에는 경고가 없어도 `classpath-surfer sync`를 실행하세요. 인덱스나 매니페스트가 없거나 호환되지 않으면 조회할 수 없습니다.

클래스패스를 추출할 때만 Gradle 설정 캐시와 프로젝트 격리(Isolated Projects)를 끕니다. 일반 빌드에는 기존 설정을 그대로 적용합니다. init script는 `.classpath-surfer/`에 저장되며 추출할 때만 불러옵니다.

Gradle 해석 실패는 `sync`가 기록하고 보고하며, 빈 classpath로 조용히 처리하지 않습니다. 해석에 실패한 classpath를 선택하면 오류가 발생합니다.

### 0.12.0으로 업그레이드

0.12.0은 0.11.0의 인덱스(포맷 3)를 그대로 읽습니다. 새 변경 감지 기준을 저장하고 최초 경고를 해소하려면 `classpath-surfer sync`를 한 번 실행하세요. 이전 포맷은 자동으로 다시 빌드합니다. 전체 리빌드를 강제할 때만 `sync --rebuild`를 사용하세요.

## CLI

```text
classpath-surfer find [NAME]   [--classpath] [--dependency] [--kind] [--access] [--limit]
classpath-surfer show <FQN>    [--classpath] [--dependency] [--lines <START:END>]
classpath-surfer deps [NAME]   [--classpath] [--limit]
classpath-surfer sync          [--rebuild]

Global:                        [--project-dir] [--json]
```

| 커맨드 | 용도 |
|--------|------|
| `find` | 이름, FQN, glob으로 심볼 검색. `NAME`이 없으면 필터를 통과하는 심볼 나열 |
| `show` | 정규화된 심볼 하나의 소스 코드 출력 |
| `deps` | 의존성을 한 줄에 GAV 하나씩 나열. `NAME`은 부분 문자열 또는 glob으로 매칭 |
| `sync` | 매번 Gradle로 classpath를 해석하고 인덱스를 증분 갱신 |

`--project-dir <PATH>`는 Gradle 프로젝트 디렉터리를 선택하고, `--json`은 구조화 JSON 출력을 선택합니다. 전역 옵션은 이 두 개뿐이며 모든 커맨드의 기본 출력은 텍스트입니다.

### 정확한 classpath 선택

classpath는 하나의 Gradle 프로젝트와 하나의 configuration에 속합니다. `--classpath`에 그 조합을 정확히 전달하세요:

```bash
classpath-surfer find CircuitBreaker --classpath :app:runtimeClasspath
classpath-surfer deps httpclient --classpath :app:compileClasspath
```

값은 Gradle 자체와 같은 표기법으로 프로젝트 경로 뒤에 configuration 이름을 붙입니다. 정확한 classpath는 해당 프로젝트와 configuration에서 해석된 의존성 버전을 식별하므로, 다른 프로젝트 버전에 포함된 동명 클래스를 읽는 문제를 피할 수 있습니다.

`--classpath`가 없으면 커맨드는 빌드에서 수집한 **모든 classpath**를 대상으로 합니다. 넓은 탐색에는 유용하지만 같은 FQN이 여러 의존성 버전에서 발견될 수 있습니다.

알 수 없는 classpath를 지정하면 해당 프로젝트에서 유효한 classpath 목록과 함께 오류를 반환합니다. Gradle이 해석하지 못한 classpath도 빈 결과가 아니라 오류입니다.

### 심볼 찾기

```bash
# 단순 이름으로 검색
classpath-surfer find ImmutableList

# CamelCase 토큰 매칭으로 ImmutableList, ImmutableMap, ImmutableSet 등 검색
classpath-surfer find Immutable

# FQN 또는 FQN glob 검색
classpath-surfer find com.google.common.collect.ImmutableList
classpath-surfer find "com.google.common.collect.Immutable*"

# 모든 필터를 AND로 결합
classpath-surfer find launch --kind method --dependency "org.jetbrains.kotlinx:*"
classpath-surfer find "Http*Client" --kind class --access public

# NAME 없이 의존성의 심볼 나열
classpath-surfer find --dependency "com.google.guava:guava:*"

# 에이전트 컨텍스트와 스크립트 입력 크기 제한
classpath-surfer find CircuitBreaker --classpath :app:runtimeClasspath --kind class --limit 20
```

`--dependency`는 GAV 패턴, `--kind`는 심볼 종류, `--access`는 접근 수준으로 결과를 제한합니다. 지정한 모든 필터는 AND로 결합됩니다.

텍스트 출력은 한 줄에 탭으로 구분된 결과 하나씩을 표시합니다. 열 순서는 **FQN**, **GAV**, **종류**, **시그니처**입니다. 처음 두 열은 `show`에 바로 전달할 수 있습니다:

```bash
classpath-surfer find CircuitBreaker --classpath :app:runtimeClasspath --kind class |
  while IFS=$'\t' read -r fqn gav _; do
    classpath-surfer show "$fqn" --dependency "$gav"
  done
```

### 소스 코드 보기

```bash
# 클래스: 선언부부터 최대 200줄
classpath-surfer show com.google.common.collect.ImmutableList

# 메서드나 필드: 멤버를 기준으로 앞뒤 각각 25줄
classpath-surfer show com.google.common.collect.ImmutableList.of

# 소스 파일의 범위를 명시적으로 조회
classpath-surfer show com.google.common.collect.ImmutableList --lines 201:400

# 의존성 버전 하나와 정확한 classpath 하나로 조회 제한
classpath-surfer show io.github.resilience4j.circuitbreaker.CircuitBreaker \
  --dependency io.github.resilience4j:resilience4j-circuitbreaker:2.1.0 \
  --classpath :app:runtimeClasspath
```

`show`는 source JAR가 있으면 원본을 사용하고, 없으면 CFR(기본값) 또는 Vineflower로 디컴파일합니다. Kotlin 원본이 있으면 Kotlin 소스를 표시합니다.

`show`는 `--classpath`와 `--dependency`를 AND로 결합하며 후보를 임의로 선택하지 않습니다:

- **일치 항목 하나:** 소스를 출력합니다.
- **일치 항목 없음:** not-found 오류를 반환합니다.
- **일치 항목 여러 개:** 각 후보에 대해 실행 가능한 커맨드가 포함된 모호성 오류를 반환합니다.

예를 들어 빌드 전체를 조회하면 두 버전이 발견될 수 있습니다:

```text
error: 2 dependencies contain io.github.resilience4j.circuitbreaker.CircuitBreaker
  classpath-surfer show io.github.resilience4j.circuitbreaker.CircuitBreaker --dependency io.github.resilience4j:resilience4j-circuitbreaker:2.1.0
  classpath-surfer show io.github.resilience4j.circuitbreaker.CircuitBreaker --dependency io.github.resilience4j:resilience4j-circuitbreaker:2.2.0
```

원하는 GAV를 선택하거나 원래 쿼리에 정확한 `--classpath`를 추가한 뒤 해당 커맨드를 실행하세요.

### 의존성 목록 보기

```bash
# 인덱싱된 모든 의존성을 한 줄에 GAV 하나씩 출력
classpath-surfer deps

# 부분 문자열 매칭
classpath-surfer deps httpclient

# Glob 매칭
classpath-surfer deps "io.netty:*"

# 정확한 classpath 하나에 포함된 의존성만 출력
classpath-surfer deps --classpath :app:runtimeClasspath --limit 50
```

### JSON 및 자동화

텍스트보다 구조화된 출력이 편한 경우 전역 `--json` 플래그를 사용하세요:

```bash
classpath-surfer --json find CircuitBreaker --classpath :app:runtimeClasspath --limit 20
classpath-surfer --json show com.google.common.collect.ImmutableList --lines 1:200
classpath-surfer --project-dir /path/to/gradle-project deps guava
```

stdout에는 데이터만 출력합니다. 진단 메시지, 일치 건수 요약, 출력 제한 안내는 stderr로 출력합니다. 결과 순서는 항상 같으며, 파이프가 일찍 닫혀도 broken-pipe 패닉이 발생하지 않습니다.

| Exit code | 의미 |
|-----------|------|
| 0 | 성공. `find`와 `deps`는 결과가 없어도 0 반환 |
| 1 | 일반 실패 |
| 2 | 잘못된 인자 같은 사용법 오류 |
| 3 | 리소스 없음. 인덱스나 매니페스트가 없거나 호환되지 않는 경우와 `show` 심볼이 없는 경우 포함 |

## 동작 원리

```mermaid
graph TD
    A["sync\nGradle init script"] --> B[".classpath-surfer/manifest.json"]
    B --> B1["artifacts: JAR + source JAR"]
    B --> B2["classpaths: 정확한 프로젝트/configuration"]
    B --> B3["failures: 해석 오류"]
    B1 --> C["cafebabe .class 파싱\n+ Kotlin 메타데이터"]
    C --> D["Tantivy 심볼 인덱스\nFQN · 이름 · 종류 · 시그니처 · JAR"]
    B2 --> E["classpath 인식 필터링"]
    D --> E
    E --> F1["find / deps"]
    E --> F2["show\nsource JAR 또는 디컴파일러"]
```

1. **해석** — `sync`가 기본 빌드와 included build의 JVM 모듈에서 설정한 Gradle configuration을 수집합니다. `ArtifactResolutionQuery`로 정확한 의존성 버전의 source JAR를 요청합니다.
2. **기록** — 매니페스트는 각 아티팩트를 한 번씩 나열하고, 정확한 프로젝트/configuration classpath마다 순서가 유지된 JAR 목록을 연결합니다. 해석 실패도 명시적으로 기록합니다.
3. **파싱 및 인덱싱** — 고유한 각 JAR에서 클래스명, 메서드, 필드, 디스크립터, 접근 플래그, Kotlin 메타데이터를 추출합니다. 심볼은 자신의 JAR를 참조하고 classpath 소속 정보는 매니페스트에 둡니다.
4. **조회** — `--classpath`가 있으면 해당 프로젝트/configuration의 JAR 목록을 먼저 선택한 뒤 심볼을 필터링합니다. 없으면 수집한 모든 classpath를 조회합니다.
5. **안전한 갱신** — 동기화할 때 이전 매니페스트와 JAR를 비교하고 더 이상 쓰지 않는 심볼을 삭제합니다. 인덱스를 커밋한 뒤 매니페스트를 교체하며, 포맷이 바뀌면 자동으로 다시 빌드합니다.

## Claude Code 통합

classpath-surfer는 네 커맨드를 모두 다루는 `/classpath-surfer` 스킬 하나를 포함한 [Claude Code 플러그인](https://claude.ai/claude-code)을 제공합니다:

```text
/classpath-surfer find CircuitBreaker --classpath :app:runtimeClasspath
/classpath-surfer show com.google.common.collect.ImmutableList --lines 1:200
/classpath-surfer deps guava
/classpath-surfer sync
```

### 플러그인 설치

```bash
# Claude Code 내에서
/plugin marketplace add https://github.com/rscarrera27/classpath-surfer
/plugin install classpath-surfer
```

코딩 에이전트는 의존성을 변경하면 경고가 없어도 다음 조회 또는 작업 완료 전에 해당 빌드별로 `classpath-surfer sync`를 한 번 실행합니다. 브랜치를 바꿨거나 예상과 다른 버전이 나오거나 있어야 할 API가 보이지 않아 최신성이 의심되면 경고가 없어도 직접 동기화하고 다시 조회할 수 있습니다.

## 설정

`sync`는 `.classpath-surfer/config.json`이 없을 때만 생성하며 기존 설정을 보존합니다:

```json
{
  "decompiler": "cfr",
  "decompiler_jar": null,
  "configurations": ["compileClasspath", "runtimeClasspath"],
  "sync_hint_paths": [
    "**/*.gradle",
    "**/*.gradle.kts",
    "**/gradle.properties",
    "**/gradle.lockfile",
    "**/gradle/libs.versions.toml",
    "**/gradle/wrapper/gradle-wrapper.properties",
    "**/buildSrc/src/**",
    "**/build-logic/src/**"
  ],
  "no_decompile": false,
  "gradle_timeout": null
}
```

| 필드 | 설명 |
|------|------|
| `decompiler` | `"cfr"` 또는 `"vineflower"` |
| `decompiler_jar` | 디컴파일러 JAR 경로. 미설정 시 `CFR_JAR` 또는 `VINEFLOWER_JAR` 환경 변수 사용 |
| `configurations` | 프로젝트마다 수집할 Gradle configuration 이름 |
| `sync_hint_paths` | 조회 시 변경 여부를 확인할 파일 경로 또는 glob 목록입니다. 생략하면 위 기본값을 적용하고, 지정하면 목록 전체를 대체합니다. `[]`는 파일 검사를 끕니다. |
| `no_decompile` | 기본값 `false`. `true`이면 source JAR가 없을 때 디컴파일 대신 실패 |
| `gradle_timeout` | Gradle 실행 타임아웃(초). 기본값: 300(5분) |

프로젝트 루트 기준으로 패턴을 작성합니다. 외부 Gradle 프로젝트 루트에도 같은 패턴을 적용합니다. 재귀 탐색 시 `.git`, `.gradle`, `.classpath-surfer`, `build` 디렉터리는 건너뜁니다. 로컬 JAR를 쓰면 `libs/**/*.jar`를, 다른 버전 카탈로그를 쓰면 `gradle/custom.toml` 같은 경로를 목록에 추가하세요.

조회 시 파일 목록, 크기, 수정 시각을 마지막 동기화 시점과 비교합니다. `configurations`나 패턴 목록 자체가 달라져도 경고합니다. 경고로 Gradle이 자동 실행되지는 않습니다. 목록을 바꾼 뒤에는 `sync`로 새 비교 기준을 저장하세요.

## 요구사항

- **Gradle 7.x, 8.x, 9.x** JVM 프로젝트를 지원합니다. 프로젝트의 `gradlew`를 우선 사용하고, 없으면 `PATH`의 `gradle`을 실행합니다.
- 인덱싱에는 프로젝트의 [Gradle 버전과 호환되는 JDK](https://docs.gradle.org/current/userguide/compatibility.html)가 필요합니다. `show`에서 디컴파일할 때도 Java를 사용합니다.

### 호환성 테스트

| Gradle | 테스트한 JDK | 검증 대상 |
|---|---|---|
| 7.0 | 11 | 복합 빌드와 증분 동기화 |
| 7.6.4 | 17 | Java 및 Kotlin 의존성 |
| 8.0 | 17 | 복합 빌드와 증분 동기화 |
| 8.5, 8.14 | 17, 21 | Java 및 Kotlin 의존성 |
| 8.14, 9.9.4 | 21 | 복합 빌드와 증분 동기화 |

[Spring Boot 4](https://docs.spring.io/spring-boot/system-requirements.html)는 Java 17 이상과 Gradle 8.x(8.14 이상) 또는 9.x가 필요합니다. 아래 조합에서는 Kotlin DSL에 Boot 플러그인과 의존성 BOM을 적용해 Spring MVC와 런타임 전용 H2 드라이버를 인덱싱합니다.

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
