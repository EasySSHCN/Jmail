import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri2 前端构建（04 §2.3：产物 dist/ 被 tauri 内嵌为 tauri://localhost 资源）
// W12：多页入口——main(index.html) + 收取进度子窗(sync-progress.html, R-020)
//      + 启动画面(splash.html, R-024)。
// W15：+ 主密码解锁窗(unlock.html, R-W4#2 便携模式首视觉)。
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
      },
    },
  },
});
