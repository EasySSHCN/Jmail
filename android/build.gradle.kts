// Jmail Android — 根 build.gradle.kts
// 版本单一来源：gradle/libs.versions.toml（当前稳定版快照，见 docs/m04-mobile-skeleton-report.md）。
plugins {
    alias(libs.plugins.android.application) apply false
    // AGP 9.0 起内置 Kotlin 支持（org.jetbrains.kotlin.android 不再需要，见 AGP 9.4 release notes）；
    // Compose 编译器插件仍由 Kotlin 发行提供，在 app 模块应用。
    alias(libs.plugins.kotlin.compose) apply false
    // TODO(开发阶段): Hilt（05 §1 选型确认表 设计决策）在 core/data 模块接入时启用
    // alias(libs.plugins.hilt) apply false
}
