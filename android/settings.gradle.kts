// Jmail Android — settings.gradle.kts
// 对齐 docs/05-android.md §2 工程结构（jmail-android）。
// 开发阶段 骨架阶段仅挂 :app；后续模块按 05 §2 分批落地（core / data / feature/* / push/* / service / design）。
pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
        // TODO(开发阶段, 05 §7.3): cn flavor 打包时评估接入国内镜像（阿里云 maven 占位坐标，禁静默偏离 05 文档口径）：
        // maven("https://maven.aliyun.com/repository/public")
    }
}

rootProject.name = "jmail-android"
include(":app")

// 目标模块拓扑（05 §2，逐步启用，不提前建空壳模块）：
// include(":core")            // UniFFI 生成的 Kotlin 绑定 + KeyStore 桥
// include(":data")            // Repository 层：core 事件流 -> StateFlow；Room 投影缓存
// include(":feature:mailbox") // 聚合收件箱/文件夹/列表
// include(":feature:reader")  // 阅读器（禁 JS WebView + WebViewAssetLoader，05 §4.1）
// include(":feature:compose") // 撰写
// include(":feature:search")  // 全文搜索（核心 FTS5）
// include(":feature:settings")
// include(":feature:onboarding")
// include(":push:push-api")   // PushTransport 接口（05 §5.3）
// include(":push:push-huawei") // 仅 cn flavor
// include(":push:push-xiaomi")
// include(":push:push-oppo")
// include(":push:push-vivo")
// include(":push:push-honor")
// include(":push:push-fcm")   // 仅 global flavor
// include(":service")         // IdleForegroundService(dataSync) + WorkManager 调度器（05 §5）
// include(":design")          // design/tokens.json 生成的 Compose Theme
