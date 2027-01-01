/// Gradle Groovy init script that exports exact project/configuration classpaths.
///
/// Binary artifacts are keyed by JAR path, not GAV, so classifiers and file
/// dependencies survive. Source JARs are resolved with `ArtifactResolutionQuery`,
/// which preserves every requested version instead of applying conflict resolution.
pub const INIT_SCRIPT: &str = r#"
import org.gradle.api.artifacts.component.ModuleComponentIdentifier
import org.gradle.api.artifacts.component.ProjectComponentIdentifier
import org.gradle.jvm.JvmLibrary
import org.gradle.language.base.artifact.SourcesArtifact

allprojects { project ->
    project.afterEvaluate {
        def hasJvmPlugin = project.plugins.hasPlugin('java') ||
            project.plugins.hasPlugin('java-library') ||
            project.plugins.hasPlugin('org.jetbrains.kotlin.jvm')

        if (hasJvmPlugin) {
            project.tasks.register('classpathSurferExport') {
                description = 'Exports resolved classpaths for classpath-surfer'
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
                    def allBinaryArtifacts = [:]  // absolute JAR path -> artifact info
                    def exportedClasspaths = [:] // exact classpath -> local artifact indices
                    def failures = []

                    configNames.each { configName ->
                        configName = configName.trim()
                        def config = project.configurations.findByName(configName)
                        if (config == null || !config.isCanBeResolved()) return

                        def classpathName = modulePath == ":" ? ":${configName}" : "${modulePath}:${configName}"
                        try {
                            // Do not publish partial results if this configuration fails.
                            def resolvedArtifacts = [:]
                            def orderedPaths = []
                            config.incoming.artifacts.artifacts.each { artifact ->
                                def componentId = artifact.id.componentIdentifier
                                // Index external/file dependencies, not classes produced by
                                // projects in this build (or substituted included builds).
                                if (componentId instanceof ProjectComponentIdentifier) return
                                def file = artifact.file
                                // Other artifacts can also be directories on compile classpaths.
                                if (!file.isFile()) return
                                def path = file.absolutePath
                                if (!resolvedArtifacts.containsKey(path)) {
                                    def isModule = componentId instanceof ModuleComponentIdentifier
                                    def gav = isModule
                                        ? "${componentId.group}:${componentId.module}:${componentId.version}"
                                        : "local:${file.name}"
                                    resolvedArtifacts[path] = [
                                        gav: gav,
                                        jar: path,
                                        group: isModule ? componentId.group : null,
                                        artifact: isModule ? componentId.module : null,
                                        version: isModule ? componentId.version : null,
                                        local: !isModule
                                    ]
                                    orderedPaths.add(path)
                                }
                            }
                            resolvedArtifacts.each { path, info ->
                                if (!allBinaryArtifacts.containsKey(path)) allBinaryArtifacts[path] = info
                            }
                            exportedClasspaths[classpathName] = orderedPaths
                        } catch (Exception e) {
                            failures.add([classpath: classpathName, cause: e.message ?: e.toString()])
                        }
                    }

                    // Resolve sources for exact module versions. Unlike a detached
                    // configuration, this query does not select one winning version.
                    def sourceFiles = [:]
                    def moduleArtifacts = allBinaryArtifacts.values().findAll { it.group != null }.unique { it.gav }
                    if (!moduleArtifacts.isEmpty()) {
                        try {
                            def query = project.dependencies.createArtifactResolutionQuery()
                            moduleArtifacts.each { info ->
                                query = query.forModule(info.group, info.artifact, info.version)
                            }
                            query.withArtifacts(JvmLibrary, SourcesArtifact)
                                .execute()
                                .resolvedComponents
                                .each { component ->
                                    def id = component.id
                                    def key = "${id.group}:${id.module}:${id.version}"
                                    component.getArtifacts(SourcesArtifact).each { artifact ->
                                        sourceFiles[key] = artifact.file.absolutePath
                                    }
                                }
                        } catch (Exception e) {
                            project.logger.info("classpath-surfer: Could not resolve some source JARs: ${e.message}")
                        }
                    }

                    def sortedPaths = new java.util.TreeSet(allBinaryArtifacts.keySet()).toList()
                    def artifactIndices = [:]
                    sortedPaths.eachWithIndex { path, index -> artifactIndices[path] = index }
                    def artifacts = sortedPaths.collect { path ->
                        def info = allBinaryArtifacts[path]
                        [
                            gav: info.gav,
                            jar: info.jar,
                            sourceJar: sourceFiles[info.gav],
                            local: info.local
                        ]
                    }
                    def classpaths = [:]
                    exportedClasspaths.each { classpath, paths ->
                        classpaths[classpath] = paths.collect { artifactIndices[it] }
                    }

                    def manifest = [
                        module_path: modulePath,
                        artifacts: artifacts,
                        classpaths: classpaths,
                        failures: failures
                    ]
                    outputFile.text = groovy.json.JsonOutput.prettyPrint(
                        groovy.json.JsonOutput.toJson(manifest)
                    )
                }
            }
        }
    }
}

// Each build root aggregates its JVM subprojects and reports actual project
// directories so Rust can track build files and convention plugin scripts.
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
