import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri2 前端构建（04 §2.3：产物 dist/ 被 tauri 内嵌为 tauri://localhost 资源）
// 开发阶段：多页入口——main(index.html) + 收取进度子窗(sync-progress.html, 相关改进)
//      + 启动画面(splash.html, 相关改进)。
// 开发阶段：+ 主密码解锁窗(unlock.html, 开发阶段#2 便携模式首视觉)。
// 2026-12-26：+ 新邮件浮动提醒窗(mail-alert.html, 相关改进；独立入口不拉主 App 大包)。
import { resolve } from "path";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    target: "chrome105",
    outDir: "dist",
    emptyOutDir: true,
    rollupOptions: {
      input: {
        main: resolve(__dirname, "index.html"),
        sync: resolve(__dirname, "sync-progress.html"),
        splash: resolve(__dirname, "splash.html"),
        unlock: resolve(__dirname, "unlock.html"),
        mailAlert: resolve(__dirname, "mail-alert.html"),
      },
    },
  },
});
