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

## 빠른 시작

> [!NOTE]
> 현재 사전 빌드된 바이너리는 **Apple Silicon (aarch64)** 에서만 제공됩니다. 다른 플랫폼이나 소스 빌드 방법은 [CONTRIBUTING_ko.md](CONTRIBUTING_ko.md)를 참고하세요.

```bash
brew install rscarrera27/tap/classpath-surfer
```

Homebrew로 설치하면 `cpsurf`라는 짧은 명령도 쓸 수 있습니다. 아래 예시는 Gson을 사용하는 `:app` 모듈이 있는 Gradle 프로젝트를 기준으로 합니다.

```bash
cd your-gradle-project
classpath-surfer sync
classpath-surfer deps gson --classpath :app:runtimeClasspath
classpath-surfer find Gson --kind class --classpath :app:runtimeClasspath
classpath-surfer show com.google.gson.Gson.fromJson --classpath :app:runtimeClasspath
```

프로젝트에서 `sync`를 실행하면 의존성을 해석하고 로컬 인덱스를 만듭니다. 이어서 실제 버전을 확인하고 클래스를 찾은 뒤 메서드 소스를 읽습니다. `:app:runtimeClasspath`를 프로젝트에 맞게 바꾸거나 필터를 생략해 여러 모듈을 함께 검색하세요.

## CLI

```text
classpath-surfer find [NAME]   [--classpath] [--dependency] [--kind] [--access] [--limit]
classpath-surfer show <FQN>    [--classpath] [--dependency] [--lines <START:END>]
classpath-surfer deps [NAME]   [--classpath] [--limit]
classpath-surfer sync          [--rebuild]

Global:                        [--project-dir] [--json]
```

다른 Gradle 루트를 선택할 때는 `--project-dir <PATH>`를 사용합니다. 모든 필터는 AND로 결합합니다. `--classpath`에는 `:app:compileClasspath`처럼 Gradle 프로젝트 경로와 configuration 이름을 함께 지정합니다. 생략하면 수집한 모든 classpath를 조회하므로 같은 심볼이 여러 버전에서 나올 수 있습니다.

### `deps`로 버전 확인

한 줄에 하나씩 해석된 모듈의 그룹·아티팩트·버전(GAV) 또는 로컬 파일 식별자를 출력합니다. 부분 문자열이나 따옴표로 감싼 glob으로 검색합니다. `deps`와 `find`는 기본으로 최대 20개를 반환합니다.

```bash
classpath-surfer deps gson
classpath-surfer deps "io.netty:*" --classpath :app:runtimeClasspath --limit 50
```

### `find`로 심볼 검색

이름, CamelCase 토큰, 패키지를 포함한 전체 이름(FQN), glob으로 검색합니다. 이름을 생략하면 특정 의존성에 들어 있는 심볼을 볼 수 있습니다. Java, Kotlin, Scala, Groovy, Clojure 등 JVM 언어로 만든 라이브러리를 지원합니다.

```bash
classpath-surfer find Immutable
classpath-surfer find "com.google.common.collect.Immutable*" --kind class
classpath-surfer find launch --kind method --dependency "org.jetbrains.kotlinx:*"
classpath-surfer find --dependency "com.google.guava:guava:*" --access all --limit 10
```

- `--kind`는 `class`, `method`, `field`를 받습니다. 여러 값을 쉼표로 구분할 수 있습니다.
- `--access`의 기본값은 `public`입니다. `protected`, `package-private`, `private`도 지정할 수 있고, 여러 값은 쉼표로 구분합니다. `all`은 모든 접근 수준을 포함합니다.
- 텍스트는 **FQN, GAV, 종류, 시그니처** 순으로 탭을 넣어 출력합니다. `@kotlin.Metadata`에서 복원한 Kotlin 시그니처는 JSON에서도 확인할 수 있습니다.

### `show`로 소스 읽기

`find` 결과의 FQN을 전달합니다. 버전을 고르려면 GAV를 `--dependency`에 지정하세요. 여러 JAR가 일치하면 `show`가 후보 명령을 나열합니다. 의존성이나 정확한 classpath를 지정해 범위를 좁히세요.

```bash
classpath-surfer show com.google.gson.Gson --dependency com.google.code.gson:gson:2.11.0
classpath-surfer show com.google.gson.Gson.fromJson
classpath-surfer show com.google.gson.Gson --lines 201:400
```

클래스는 선언부부터 최대 200줄, 메서드와 필드는 앞뒤로 각각 25줄을 보여 줍니다. `--lines START:END`는 1부터 세며 양 끝 줄을 포함합니다. 일치하는 소스가 없으면 CFR 또는 Vineflower로 디컴파일할 수 있습니다.

### `sync`로 인덱스 갱신

의존성을 변경했거나 조회 결과가 오래된 것 같으면 `classpath-surfer sync`를 실행하세요. 매번 Gradle로 classpath를 해석하고, 새로 추가되거나 변경된 JAR만 인덱싱합니다. 사라진 심볼을 삭제하고 classpath 구성도 갱신합니다. 전체 리빌드를 강제하려면 `sync --rebuild`를 사용하세요.

| 상황 | 대응 방법 |
|---|---|
| stderr에 `The index may be stale` 경고 | 마지막으로 동기화한 인덱스를 계속 조회합니다. 최신 결과가 필요하면 동기화하세요. 경고가 없어도 변경을 놓칠 수 있습니다. |
| 인덱스나 매니페스트 누락 또는 비호환 | `sync`를 실행한 뒤 다시 조회하세요. 이전 인덱스 포맷은 자동으로 다시 빌드합니다. |
| 알 수 없는 classpath | 안내된 프로젝트와 configuration 조합에서 선택하세요. |
| 의존성 해석 실패 | 종료 코드가 0이어도 stderr 또는 JSON의 `failures`를 확인하세요. Gradle 문제를 해결하고 다시 동기화하세요. 실패한 classpath를 포함하는 조회는 오류를 반환합니다. |

**0.11.0에서 업그레이드** — 인덱스 포맷 3을 그대로 사용합니다. 파일 변경 감지 기준을 저장하려면 `sync`를 한 번 실행하세요. 기존 설정은 유지됩니다.

### JSON 및 자동화

구조화된 결과와 오류 정보가 필요하면 `--json`을 사용하세요.

```bash
classpath-surfer --json find Gson --classpath :app:runtimeClasspath --limit 20
classpath-surfer --json show com.google.gson.Gson --lines 1:200
classpath-surfer --project-dir /path/to/gradle-project --json deps gson
```

stdout에는 데이터만 출력합니다. 진단 메시지, 일치 건수 요약, 출력 제한 안내는 stderr로 출력합니다. 결과 순서는 항상 같으며, 파이프가 일찍 닫혀도 broken-pipe 패닉이 발생하지 않습니다.

| Exit code | 의미 |
|-----------|------|
| 0 | 성공. `find`와 `deps`는 결과가 없어도 0 반환 |
| 1 | 일반 실패 |
| 2 | 잘못된 인자 같은 사용법 오류 |
| 3 | 리소스 없음. 인덱스나 매니페스트가 없거나 호환되지 않는 경우와 `show` 심볼이 없는 경우 포함 |

JSON 모드에서 `sync`는 `full`, `incremental`, `up_to_date` 중 하나를 반환합니다. `up_to_date`는 Gradle을 실행한 결과 매니페스트가 그대로였다는 뜻입니다. classpath 구성만 바뀌면 처리한 JAR가 0개여도 `incremental`입니다.

## Claude Code 통합

```bash
# Claude Code 내에서
/plugin marketplace add https://github.com/rscarrera27/classpath-surfer
/plugin install classpath-surfer
```

CLI와 플러그인을 설치하면 [Claude Code](https://claude.ai/claude-code)에서 `/classpath-surfer` 스킬을 사용할 수 있습니다.

```text
/classpath-surfer find Gson --classpath :app:runtimeClasspath
/classpath-surfer show com.google.gson.Gson --lines 1:200
/classpath-surfer deps gson
/classpath-surfer sync
```

코딩 에이전트는 의존성을 변경하면 다음 조회 또는 작업 완료 전에 해당 빌드별로 `classpath-surfer sync`를 한 번 실행합니다. 브랜치를 바꿨거나 예상과 다른 버전이 나오거나 있어야 할 API가 보이지 않아 최신성이 의심되면 경고가 없어도 직접 동기화하고 다시 조회할 수 있습니다.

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

클래스패스를 추출할 때만 Gradle 설정 캐시와 프로젝트 격리(Isolated Projects)를 끕니다. 일반 빌드에는 기존 설정을 그대로 적용합니다. init script는 `.classpath-surfer/`에 저장되며 추출할 때만 불러옵니다.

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

## 기여

기여를 환영합니다! 자세한 내용은 [CONTRIBUTING_ko.md](CONTRIBUTING_ko.md)를 참고하세요.

## 라이선스

[Apache License, Version 2.0](LICENSE)으로 배포됩니다.

---

<div align="center">
<sub>Designed by a human. Built by <a href="https://claude.ai/claude-code">Claude Code</a>.</sub>
</div>
