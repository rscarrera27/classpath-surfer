# classpath 인덱싱과 갱신

`sync`는 Gradle로 현재 classpath를 해석한다. `find`와 `show`는 마지막 동기화 결과를 읽는다. 파일 변경 검사는 조회 시 경고를 표시하는 데만 사용한다.

## 최초 설정과 조회

`sync`는 기본 설정 파일이 없으면 생성하고 Gradle init script를 준비한다. 설정 캐시와 프로젝트 격리는 classpath를 추출하는 Gradle 호출에서만 해제한다.

인덱스나 매니페스트가 없거나 호환되지 않으면 조회는 종료 코드 3과 함께 `classpath-surfer sync`를 안내한다. 추적 대상이 바뀌거나 파일 검사가 실패하면 stderr에 경고하고 조회를 계속한다.

## 정확한 classpath와 매니페스트

classpath의 식별자는 Gradle 프로젝트 경로와 configuration 이름의 조합이다(예: `:app:runtimeClasspath`). 빌드 전체에서 합친 `compile`/`runtime` 레이블로 대체하지 않는다.

```text
.classpath-surfer/
├── config.json
├── init-script.gradle
├── sync-hints.json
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

루트 태스크는 JVM 하위 프로젝트와 `includeBuild`로 연결된 빌드의 export 태스크를 실행한다. 각 모듈은 실행별 임시 디렉터리에 고유한 파일을 작성한다. 같은 이름의 모듈도 서로 덮어쓰지 않으며 이전 실행 결과가 섞이지 않는다. Gradle이 알려 준 프로젝트 경로 중 기본 루트 바깥에 있는 경로도 변경 감지에 포함한다.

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
                    extract_symbols(bytes, gav) ──▶ Vec<SymbolDoc>
                      │
                      └─ (package, source_file_name)으로 SourceTable 조회
                          → has_source / source_path 설정
                    add_symbol_doc() ──▶ Tantivy document
```

JAR 내용은 자주 바뀌지 않고 프로젝트가 사용하는 JAR 목록은 자주 바뀌므로 두 정보를 분리한다. 심볼 인덱스는 FQN, JVM 디스크립터, 종류, 접근 수준, 시그니처, JAR를 저장하고, 정확한 classpath와 해석 실패는 매니페스트가 관리한다.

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
| Identity | 파라미터 없는 FQN, JAR identity, GAV | 정확한 심볼 및 아티팩트 식별 |
| Kind/access | symbol kind, access level, access flags | 필터링과 결과 표시 |
| Search | `fqn`, `fqn_rev` | 전체 FQN 일치 및 접미사 glob 검색 |
| Source/signature | JVM descriptor, Java/Kotlin signature, source metadata | `find` 시그니처와 `show` 소스 해석 |

검색 순서를 유지하고 `--limit`을 적용한 뒤 각 심볼에 매니페스트의 classpath 목록과 JAR 경로를 붙인다. 같은 JAR가 여러 classpath에 속해도 한 심볼은 한 행만 차지한다. 같은 GAV의 서로 다른 JAR는 구분한다. 텍스트는 8열 TSV, JSON은 평면 `results[]` 배열이다.

포맷 4에서 `find`는 `package.Class#member` 전체에 glob을 적용한다. 메서드는 저장된 JVM 디스크립터에서 파라미터 타입을 읽어 FQN에 붙인 뒤 `symbol`로 출력한다. `show`는 정확한 FQN으로 후보를 찾고 요청한 파라미터나 디스크립터로 좁힌다. 후보가 하나일 때만 해당 JAR의 소스를 열고 메서드 위치를 찾을 때도 디스크립터를 비교한다. 인덱스의 `source_path`로 소스 JAR에서 해당 파일만 읽는다. 위치가 불분명하거나 디컴파일한 경우 기본으로 전체 파일을 반환하며, 명시한 `--lines` 범위가 우선한다. 디컴파일 캐시는 클래스 바이트와 디컴파일러 JAR의 내용으로 검증하고 동기화 시 변경·삭제된 아티팩트의 캐시를 정리한다.

classpath 배열은 심볼 문서의 필수 필드가 아니다. `--classpath` 필터는 매니페스트에서 선택한 JAR 집합을 먼저 적용한다.

| 파일 | 역할 |
|------|------|
| `parser/jar.rs` | SourceTable 구축, package 선언 파싱, binary JAR 순회 |
| `parser/classfile.rs` | `.class`에서 심볼 및 SourceFile 속성 추출 |
| `index/writer.rs` | 아티팩트 심볼 추가·삭제와 인덱스 커밋 |
| `index/schema.rs` | Tantivy 필드 정의 |
| `index/compat.rs` | `INDEX_VERSION` 비교와 `REQUIRED_FIELDS` 필수 필드 목록 |
| `manifest/` | 아티팩트, 정확한 classpath, 해석 실패 기록 및 차분 |

## 증분 갱신과 전체 리빌드

인덱스·매니페스트가 없거나 포맷이 호환되지 않거나 `--rebuild`를 지정한 경우 전체를 다시 만든다. 그 외에는 `compute_diff`가 JAR 경로를 기준으로 이전 매니페스트와 새 매니페스트를 비교한다.

| 분류 | 처리 |
|---|---|
| `added` | 재시도 시 중복되지 않게 같은 경로의 문서를 삭제한 뒤 새 심볼을 추가한다. |
| `changed` | 좌표, 소스 경로 또는 로컬 JAR의 크기·수정 시각이 달라진 파일의 심볼을 교체한다. |
| `removed` | 해당 JAR의 심볼을 삭제한다. |
| `unchanged` | 심볼을 그대로 둔다. classpath 소속이나 순서만 달라졌으면 매니페스트만 갱신한다. |

심볼 변경을 먼저 커밋하고 새 매니페스트를 원자적으로 교체한 뒤 변경 감지 기준을 기록한다. 전체 리빌드는 `full`, 매니페스트만 바뀐 경우를 포함한 증분 갱신은 `incremental`, 해석 결과가 동일하면 `up_to_date`를 반환한다. 모든 모드에서 `failures`를 별도로 확인한다.

`INDEX_VERSION`은 CLI 버전과 독립적이다. 스키마, exporter, 파서, 인덱서의 동작이 바뀌어 기존 문서를 다시 만들어야 할 때 올린다. 조회 경고 기준만 바뀌면 기존 인덱스를 재사용한다.

## 변경 감지

`sync-hints.json`은 `configurations`, `sync_hint_paths`, 외부 프로젝트 루트와 일치한 파일의 경로·크기·수정 시각을 저장한다. 패턴을 생략하면 [기본 설정](../README_ko.md#설정)을 사용한다. 명시한 목록은 기본값을 대체하고, 빈 배열은 파일 검사만 끈다. 로컬 JAR도 조회 시 경고가 필요할 때만 패턴에 넣는다.

환경 변수나 원격 저장소의 변경은 이 검사로 알 수 없다. 에이전트는 의존성을 바꾸거나 최신성이 의심될 때 경고가 없어도 직접 `sync`를 실행한다.
