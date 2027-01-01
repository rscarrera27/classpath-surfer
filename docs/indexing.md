# Indexing Process

> Living document — 인덱싱 관련 코드 변경 시 함께 업데이트할 것.

## `sync` 생애주기

`sync`는 최초 설정과 이후 갱신을 모두 담당한다. `.classpath-surfer/config.json`이 없으면 기존 파일을 덮어쓰지 않고 기본 설정을 생성하며, `.classpath-surfer/init-script.gradle`을 준비한다. Gradle export 호출에서만 설정 캐시와 프로젝트 격리를 해제한다.

`sync`는 항상 Gradle로 classpath를 다시 해석하고 변경된 아티팩트만 갱신한다. 전체 리빌드를 강제하려면 `sync --rebuild`를 사용한다.

`find`, `show`, `deps`는 Gradle을 실행하지 않는다. 인덱스나 매니페스트가 없거나 호환되지 않으면 `classpath-surfer sync`를 안내하는 오류를 반환한다. 변경이 감지되거나 최신성 확인에 실패하면 stderr에 경고하고 마지막으로 동기화한 인덱스를 조회한다.

## 정확한 classpath와 매니페스트

classpath의 식별자는 Gradle 프로젝트 경로와 configuration 이름의 조합이다(예: `:app:runtimeClasspath`). 빌드 전체에서 합친 `compile`/`runtime` 레이블로 대체하지 않는다.

```text
.classpath-surfer/
├── manifest.json
└── index/
```

`manifest.json`은 논리적으로 다음 정보를 가진다.

```text
artifacts:  [{ gav, jar, sourceJar }]
classpaths: { ":app:runtimeClasspath": [3, 0, 17, ...] }  # classpath 순서 유지
failures:   [{ classpath, cause }]
```

- **artifacts** — 각 JAR를 한 번만 기록하고 GAV, 바이너리 JAR, source JAR를 연결한다. classifier가 다르거나 test-fixtures처럼 GAV를 공유하는 JAR도 별도 파일로 보존한다.
- **classpaths** — 정확한 프로젝트/configuration마다 아티팩트 목록을 Gradle classpath 순서대로 저장한다. `--classpath`는 이 목록으로 조회 범위를 제한한다.
- **failures** — Gradle 해석 실패를 classpath 및 원인과 함께 기록하고 `sync`가 보고한다. 실패를 빈 classpath로 취급하지 않는다.

아티팩트는 GAV만이 아니라 JAR 파일로 식별한다. 로컬 JAR는 파일 크기와 수정 시각도 비교하여 같은 경로의 내용이 바뀐 경우를 감지한다. 심볼 문서에는 classpath 목록을 복제하지 않고 JAR를 참조한다. 따라서 의존성이 configuration 사이를 이동만 한 경우에는 매니페스트 연결을 갱신하고 JAR 심볼은 다시 인덱싱하지 않는다.

`--classpath`가 없으면 수집한 모든 classpath를 조회하므로 같은 FQN이 여러 버전에서 나올 수 있다. 알 수 없는 classpath는 유효한 값 목록과 함께 오류를 반환하고, 해석에 실패한 classpath도 빈 결과 대신 오류를 반환한다.

## Gradle 수집과 source JAR

루트 태스크는 JVM 하위 프로젝트와 `includeBuild`로 연결된 빌드의 export 태스크를 실행한다. 각 모듈은 실행별 임시 디렉터리에 고유한 파일을 작성한다. 같은 이름의 모듈도 서로 덮어쓰지 않으며 이전 실행 결과가 섞이지 않는다. Gradle이 보고한 프로젝트 경로를 사용해 빌드 파일의 수정 시각을 기록한다.

Source JAR는 `ArtifactResolutionQuery`로 요청한다. 쿼리에 정확한 group, artifact, version을 지정하므로 compile/runtime configuration의 버전이 다를 때도 conflict resolution으로 한 버전만 선택되지 않는다. 각 바이너리 아티팩트는 자신의 정확한 버전에 대응하는 source JAR와 연결된다.

해석하지 못한 configuration은 경고 후 생략하지 않고 `failures`에 기록한다. 이후 조회에서 해당 classpath를 선택하면 불완전한 결과를 정상 결과처럼 보이지 않도록 오류를 반환한다.

## 전체 인덱싱 흐름

```text
Artifact { gav, jar, sourceJar }
  │
  ├─ sourceJar ──▶ build_source_table()
  │                  각 .kt/.java 파일의 package 선언 파싱
  │                  ──▶ SourceTable: (package, filename) → SourceEntry
  │
  └─ jar ──▶ process_class_files()
                │
                └─ 각 .class 파일:
                    extract_symbols(bytes, artifact identity) ──▶ Vec<SymbolDoc>
                      │
                      └─ (package, source_file_name)으로 SourceTable 조회
                          → has_source / source_path 설정
                    add_symbol_doc() ──▶ Tantivy document
```

JAR 내용은 자주 바뀌지 않고 프로젝트가 사용하는 JAR 목록은 자주 바뀌므로 두 정보를 분리한다. 심볼 인덱스는 FQN, 이름, 종류, 접근 수준, 시그니처, JAR를 저장하고, 정확한 classpath와 해석 실패는 매니페스트가 관리한다.

## 소스 조인

### SourceTable (`src/parser/jar.rs`)

```rust
type SourceTable = HashMap<(String, String), SourceEntry>;
//                          ^package  ^filename

struct SourceEntry {
    path: String,             // JAR 내 전체 경로 (예: "commonMain/CoroutineScope.kt")
    language: SourceLanguage, // Java | Kotlin
}
```

**조인 키**는 `(package, filename)`이며 classfile의 `package`와 `SourceFile` 속성으로 구성한다. 디렉터리 구조(KMP source set, 표준 패키지 경로 등)에 의존하지 않으므로 모든 JAR 레이아웃에서 동일하게 동작한다.

```text
Source JAR:  commonMain/CoroutineScope.kt  → 파싱: "package kotlinx.coroutines"
Binary JAR:  CoroutineScope.class          → package=kotlinx.coroutines, SourceFile=CoroutineScope.kt

Key: ("kotlinx.coroutines", "CoroutineScope.kt") → match
```

같은 `(package, filename)` 쌍이 여러 경로에 있으면 `jvmMain/`을 우선한다.

### package 선언 파싱

`extract_package_declaration()`은 블록 주석, 라인 주석, `@file:` 어노테이션, BOM을 처리하는 상태 머신이다.

- `in_block_comment` 플래그로 `/* */`를 추적한다.
- 빈 줄, `//`, `@` 줄은 무시한다.
- `package `를 찾으면 세미콜론을 제거한 뒤 반환한다.
- `import`, `class` 등 코드 시작 줄에 도달하면 빈 문자열을 반환한다.

## Tantivy 스키마와 모듈 역할

심볼 문서는 다음 범주를 포함한다.

| 카테고리 | 내용 | 용도 |
|---------|------|------|
| Identity | FQN, package, class name, JAR identity, GAV | 정확한 심볼 및 아티팩트 식별 |
| Kind/access | symbol kind, access level, access flags | 필터링과 결과 표시 |
| Search | simple name, CamelCase 분리 토큰, reversed name/package | 이름·FQN·glob 검색 |
| Source/signature | JVM descriptor, Java/Kotlin signature, source metadata | `find` 시그니처와 `show` 소스 해석 |

classpath 배열은 심볼 문서의 필수 필드가 아니다. `--classpath` 필터는 매니페스트에서 선택한 JAR 집합을 먼저 적용한다.

| 파일 | 역할 |
|------|------|
| `parser/jar.rs` | SourceTable 구축, package 선언 파싱, binary JAR 순회 |
| `parser/classfile.rs` | `.class`에서 심볼 및 SourceFile 속성 추출 |
| `index/writer.rs` | 아티팩트 심볼 추가·삭제와 인덱스 커밋 |
| `index/schema.rs` | Tantivy 필드 정의 |
| `index/compat.rs` | `INDEX_VERSION` 비교와 `REQUIRED_FIELDS` 필수 필드 목록 |
| `manifest/` | 아티팩트, 정확한 classpath, 해석 실패 기록 및 차분 |

## 갱신 방식 결정

인덱스 버전은 CLI 릴리스와 독립적인 정수다. 스키마, 심볼 추출 방식, classpath 수집 방식이 기존 문서와 호환되지 않게 바뀌면 버전을 올린다.

| 조건 | `sync` 동작 |
|------|-------------|
| Gradle 해석 결과가 이전과 같음 | 심볼 재인덱싱 없이 변경 감지 정보 갱신 |
| 인덱스/매니페스트가 없거나 버전·필수 필드가 호환되지 않음 | 전체 리빌드 |
| `--rebuild` 지정 | 입력이 같아도 전체 리빌드 |
| 이전 매니페스트와 해석 결과가 다름 | 매니페스트를 갱신하고 변경된 JAR만 인덱스에 반영 |
| 일부 configuration 해석 실패 | 실패와 원인을 매니페스트에 기록하고 보고 |

변경 감지는 조회 시 참고용이다. 의존성을 변경한 에이전트는 경고가 없어도 직접 `sync`를 실행한다. 갱신할 때는 인덱스를 커밋한 뒤 매니페스트와 변경 감지 정보를 교체한다.

## 증분 인덱싱과 재시도 안전성

이전 매니페스트와 새 매니페스트를 **JAR 아티팩트 단위**로 비교한다.

```text
compute_diff(current_manifest, previous_manifest)
  → added:     새 JAR       → 아티팩트 심볼 인덱싱
  → removed:   제거된 JAR   → 해당 JAR의 심볼 삭제
  → unchanged: 변경 없음    → 심볼 인덱싱 생략
  → remapped:  classpath만 변경 → 매니페스트 연결만 갱신
```

같은 작업을 재시도해도 문서가 중복되지 않도록 JAR의 새 심볼을 추가하기 전에 기존 심볼을 삭제한다. 인덱스 커밋이 성공하기 전에는 새 매니페스트를 활성화하지 않는다. 이 순서를 통해 실패 후 다시 `sync`를 실행해도 이전의 일관된 상태를 사용하거나 작업을 안전하게 반복할 수 있다.

## 변경 감지

수집할 `configurations`의 SHA-256 해시(`export-config-hash`), lockfile 해시, 참여 프로젝트 빌드 파일의 수정 시각을 비교한다. `gradle.properties`와 wrapper 버전 파일도 추적하며, included build의 convention plugin 스크립트도 포함하여 의존성 버전이 convention plugin에서 바뀐 경우를 감지한다. Decompiler, `no_decompile`, timeout처럼 수집 결과와 무관한 설정은 해시에서 제외한다. 이 검사는 조회 경고에만 사용한다. 환경 변수처럼 추적하지 않는 입력도 있으므로 `sync`는 검사 결과와 관계없이 Gradle을 실행한다.

Exporter, 파서, 인덱서의 동작 변경은 스키마가 그대로여도 기존 문서를 재생성해야 하므로 `INDEX_VERSION`을 올린다. 설정 해시는 프로젝트별 수집 설정 변경을 감지하는 용도이며, 라이브러리 코드의 동작 변경을 대신하지 않는다.
