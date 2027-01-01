/// Gradle Groovy init script that registers a `classpathSurferExport` task in every
/// JVM subproject (those applying the `java`, `java-library`, or `kotlin("jvm")` plugin).
///
/// The task resolves the requested configurations, collects binary and source JAR
/// paths along with their Maven coordinates, and writes per-module JSON manifests
/// in the shared export directory.
pub const INIT_SCRIPT: &str = r#"
allprojects { project ->
    project.afterEvaluate {
        def hasJvmPlugin = project.plugins.hasPlugin('java') ||
            project.plugins.hasPlugin('java-library') ||
            project.plugins.hasPlugin('org.jetbrains.kotlin.jvm')

        if (hasJvmPlugin) {
            project.tasks.register('classpathSurferExport') {
                description = 'Exports resolved classpath for classpath-surfer tool'
                group = 'classpath-surfer'

                doLast {
                    def outputDir = new File(System.getProperty('classpathSurfer.exportDir'), 'classpath-surfer')
                    outputDir.mkdirs()
                    def outputFile = File.createTempFile('classpath-', '.json', outputDir)
                    def modulePath = project.path
                    if (project.gradle.parent != null) {
                        modulePath = ":" + project.rootProject.name + (project.path == ":" ? "" : project.path)
                    }

                    def configNames = (project.findProperty('classpathSurfer.configurations')
                        ?: 'compileClasspath,runtimeClasspath').split(',')

                    def configs = []

                    // Phase 1: Collect binary artifacts from all configurations
                    def allBinaryArtifacts = [:]  // GAV -> info (shared across configs)
                    def configBinaryKeys = [:]    // configName -> list of GAV keys

                    configNames.each { configName ->
                        configName = configName.trim()
                        def config = project.configurations.findByName(configName)
                        if (config == null || !config.isCanBeResolved()) return

                        def keys = []
                        try {
                            config.incoming.artifacts.artifacts.each { artifact ->
                                def componentId = artifact.id.componentIdentifier
                                if (componentId instanceof org.gradle.api.artifacts.component.ModuleComponentIdentifier) {
                                    def key = "${componentId.group}:${componentId.module}:${componentId.version}"
                                    if (!allBinaryArtifacts.containsKey(key)) {
                                        allBinaryArtifacts[key] = [
                                            group: componentId.group,
                                            artifact: componentId.module,
                                            version: componentId.version,
                                            jar_path: artifact.file.absolutePath
                                        ]
                                    }
                                    keys.add(key)
                                }
                            }
                        } catch (Exception e) {
                            project.logger.warn("classpath-surfer: Could not resolve ${configName}: ${e.message}")
                            return
                        }
                        configBinaryKeys[configName] = keys
                    }

                    // Phase 2: Single source JAR resolution for all collected artifacts
                    def sourceFiles = [:]
                    if (!allBinaryArtifacts.isEmpty()) {
                        try {
                            def sourceConfig = project.configurations.detachedConfiguration()
                            allBinaryArtifacts.each { key, info ->
                                sourceConfig.dependencies.add(
                                    project.dependencies.create("${info.group}:${info.artifact}:${info.version}:sources")
                                )
                            }
                            sourceConfig.transitive = false
                            sourceConfig.resolvedConfiguration.lenientConfiguration
                                .artifacts.each { artifact ->
                                    def compId = artifact.moduleVersion.id
                                    def key = "${compId.group}:${compId.name}:${compId.version}"
                                    sourceFiles[key] = artifact.file.absolutePath
                                }
                        } catch (Exception e) {
                            project.logger.info("classpath-surfer: Could not resolve some source JARs: ${e.message}")
                        }
                    }

                    // Phase 3: Build per-config manifests using shared source mappings
                    configBinaryKeys.each { configName, keys ->
                        def deps = []
                        keys.each { key ->
                            def info = allBinaryArtifacts[key].clone()
                            info['source_jar_path'] = sourceFiles[key]
                            info['classpath'] = configName
                            deps.add(info)
                        }
                        configs.add([
                            name: configName,
                            dependencies: deps
                        ])
                    }

                    def manifest = [
                        module_path: modulePath,
                        configurations: configs
                    ]

                    outputFile.text = groovy.json.JsonOutput.prettyPrint(
                        groovy.json.JsonOutput.toJson(manifest)
                    )
                    project.logger.lifecycle("classpath-surfer: Wrote ${outputFile}")
                }
            }
        }
    }
}

// IncludedBuild.task targets a single task, so each build root aggregates
// its JVM subprojects, even when the root itself has no JVM plugin.
gradle.projectsEvaluated {
    def root = gradle.rootProject
    def taskName = 'classpathSurferExport'
    if (!root.tasks.names.contains(taskName)) {
        root.tasks.register(taskName)
    }
    root.tasks.named(taskName).configure { task ->
        root.subprojects.each { sub ->
            if (sub.tasks.names.contains(taskName)) {
                task.dependsOn(sub.tasks.named(taskName))
            }
        }
        // Report actual project directories, including remapped subprojects.
        task.doLast {
            def dir = new File(System.getProperty('classpathSurfer.exportDir'))
            def paths = root.allprojects.collect { it.projectDir.absolutePath }
            File.createTempFile('projects-', '.json', dir).text = groovy.json.JsonOutput.toJson(paths)
        }
        if (gradle.parent == null) {
            gradle.includedBuilds.each { build ->
                task.dependsOn(build.task(":classpathSurferExport"))
            }
        }
    }
}
"#;
