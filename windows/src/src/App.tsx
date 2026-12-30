// Jmail Windows UI（开发阶段 三栏 + 开发阶段 布局状态机）：主题/语言 + 弹层编排。
// 开发阶段 相关改进：界面布局三模式（right 默认/bottom/list）+ 边缘缩放条 +
// 收起态边缘条；相关改进：多选态内容区自动缩回（隐藏态统一触发）——
// 生效布局 = 多选 ? hidden : (list | collapsed) ? hidden : right|bottom。
import React from "react";
import { LangContext, useT, type Lang } from "./i18n";
import { applyTokensToDom } from "./tokens";
import { splitPair } from "./layoutSplit";
import { api, onMailAlertOpen, onWinMoveAsyncResult } from "./api/client";
import { useStore } from "./store";
import { readerLayoutVisibility, planReaderExpand } from "./readerState";
import { useHotkeys } from "./hooks/useHotkeys";
import { toForwardInit, toReplyInit } from "./components/composeInit";
import { TopBar } from "./components/TopBar";
import { Toolbar } from "./components/Toolbar";
import { Sidebar } from "./components/Sidebar";
import { ThreadList } from "./components/ThreadList";
import { ReaderPane } from "./components/ReaderPane";
import { ComposeWindow } from "./components/ComposeWindow";
import { AccountWizard } from "./components/AccountWizard";
import { SettingsView } from "./components/SettingsView";
import { OutboxView } from "./components/OutboxView";
import { StatusBar } from "./components/StatusBar";
import { ErrorDialog } from "./components/ErrorDialog";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { CloseWindowDialog } from "./components/CloseWindowDialog";
import { CommandPalette } from "./components/CommandPalette";
import { MoveDialog } from "./components/FolderDialogs";
import { UpdateBanner } from "./components/UpdateBanner";
import { startAutoUpdateCheck } from "./updateBanner";

/** 开发阶段 相关改进：内容区边缘缩放条——右侧布局 = 左缘竖条（水平拖调宽）；
 * 底部布局 = 上缘横条（垂直拖调高）；单击（非拖拽）= 收起内容区。 */
function ReaderResizer({ bottom }: { bottom: boolean }) {
  const t = useT();
  const movedRef = React.useRef(false);
  const onDown = (e: React.MouseEvent) => {
    e.preventDefault();
    movedRef.current = false;
    const startX = e.clientX;
    const startY = e.clientY;
    const w0 = useStore.getState().readerWidth;
    const h0 = useStore.getState().readerHeight;
    // 2026-12-19 验收反馈缺陷：只重分配分隔栏两侧两栏（列表 ↔ 阅读区），记录起点像素尺寸；
    // 拖动中不触碰 sidebarWidth / 另一模式的高度，其它分隔栏位置保持不动。
    const listEl = document.querySelector(".threadlist") as HTMLElement | null;
    const listW = listEl ? listEl.getBoundingClientRect().width : Math.max(0, window.innerWidth - w0);
    const listH = listEl ? listEl.getBoundingClientRect().height : Math.max(0, window.innerHeight - h0);
    const onMove = (ev: MouseEvent) => {
      if (Math.abs(ev.clientX - startX) + Math.abs(ev.clientY - startY) > 3) movedRef.current = true;
      if (!movedRef.current) return;
      if (bottom) {
        // 开发阶段 相关改进：调高下限 = 正文三行保底 240；上限 720；列表（上栏）吸收增量。
        const next = splitPair(listH, h0, ev.clientY - startY, { minA: 0, minB: 240, maxB: 720 });
        useStore.setState({ readerHeight: next.b });
      } else {
        // 右缘模式：拖动向右 = 列表增、阅读区减；阅读区 320..900 clamp。
        const next = splitPair(listW, w0, ev.clientX - startX, { minA: 0, minB: 320, maxB: 900 });
        useStore.setState({ readerWidth: next.b });
      }
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      const st = useStore.getState();
      void st.saveUiPatch(bottom ? { readerHeight: st.readerHeight } : { readerWidth: st.readerWidth });
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };
  return (
    <div
      className={`reader-resizer ${bottom ? "resizer-h" : "resizer-v"}`}
      onMouseDown={onDown}
      onClick={() => {
        if (movedRef.current) return;
        const st = useStore.getState();
        useStore.setState({ readerCollapsed: true });
        void st.saveUiPatch({ readerCollapsed: true });
      }}
      title={t("layout.resizeHint")}
    />
  );
}

/** 开发阶段：内容区隐藏态边缘条（右缘竖条 / 底部横条）——点击展开。
 * 多选缩回态点击 = 清除多选并展开（相关改进）；用户收起态点击 = 恢复（相关改进）。 */
function ReaderEdge({ bottom, onExpand }: { bottom: boolean; onExpand: () => void }) {
  const t = useT();
  return (
    <div
      className={`reader-edge ${bottom ? "edge-h" : "edge-v"}`}
      onClick={onExpand}
      title={t("layout.expandHint")}
    />
  );
}

function Shell() {
  useHotkeys();
  const t = useT();
  const s = useStore();
  // 开发阶段 相关改进：命令面板开关（顶栏 Ctrl+K 按钮触发）
  const [paletteOpen, setPaletteOpen] = React.useState(false);
  // 2026-12-17 项目负责人：主窗关闭行为询问（壳侧 CloseRequested → emit close-requested）
  const [closeDialogOpen, setCloseDialogOpen] = React.useState(false);
  React.useEffect(() => {
    const open = () => setPaletteOpen(true);
    window.addEventListener("jmail-open-palette", open);
    return () => window.removeEventListener("jmail-open-palette", open);
  }, []);

  React.useEffect(() => {
    applyTokensToDom(s.theme);
  }, [s.theme]);
  // VIP 到期感知：effectiveLimit 是启动时拉的缓存值，许可到期后 UI 会滞后
  // （实测约 5s 窗口内左栏仍显示「✚ 添加账户」）。权威拦截在 core add_account（fail-closed），
  // 这里只做「窗口重新获得焦点时静默刷新一次」，把过期/续费后的状态尽快对齐，不引入轮询。
  React.useEffect(() => {
    const onFocus = () => {
      void useStore.getState().refreshVipState();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);
  React.useEffect(() => {
    void (async () => {
      await s.init();
      // 开发阶段 相关改进：folders_ready 真实阶段（开发阶段 起 init 数据面就绪即打点——
      // folders 树/首屏列表已异步化不阻塞，语义 = 数据面可渲染）
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        const { emit } = await import("@tauri-apps/api/event");
        await invoke("boot_marker", { stage: "main_ready" });
        await emit("boot-stage", "folders_ready");
        await api.mainWindowReady();
      } catch {
        /* 非 Tauri 环境（纯浏览器 dev）静默 */
      }
    })();
    // init 仅一次
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // 相关改进：全局拦截 WebView 默认右键菜单（邮件区默认菜单不再出现；自绘菜单在
  // ThreadList）。输入框/文本域保留原生编辑菜单（复制粘贴可用性）。
  React.useEffect(() => {
    const h = (e: MouseEvent) => {
      const el = e.target as HTMLElement | null;
      const editable =
        !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable);
      if (!editable) e.preventDefault();
    };
    document.addEventListener("contextmenu", h, true);
    return () => document.removeEventListener("contextmenu", h, true);
  }, []);

  // 相关改进⑬：独立阅读窗联动——子窗「回复/转发」请求主窗开撰写预填；
  // 子窗标记/转移/删除后广播刷新主窗列表（事件广播联动，报告说明）。
  React.useEffect(() => {
    let unCompose: (() => void) | undefined;
    let unChanged: (() => void) | undefined;
    let dead = false;
    const probe = (window as unknown as { __jmailEventProbe?: Record<string, string> });
    void (async () => {
      try {
        const { listen } = await import("@tauri-apps/api/event");
        if (dead) {
          probe.__jmailEventProbe = { ...(probe.__jmailEventProbe ?? {}), compose: "dead-before-reg" };
          return;
        }
        unCompose = await listen<{ mode: "reply" | "forward"; mid: number }>(
          "reader-win-compose",
          async (e) => {
            probe.__jmailEventProbe = { ...(probe.__jmailEventProbe ?? {}), lastCompose: JSON.stringify(e.payload) };
            try {
              const mv = await api.getMessage(e.payload.mid);
              const st = useStore.getState();
              st.setComposeTo(
                e.payload.mode === "reply" ? toReplyInit(mv.record) : toForwardInit(mv.record),
              );
            } catch (err) {
              useStore.getState().showError(err);
            }
          },
        );
        unChanged = await listen("jmail-reader-changed", () => {
          void useStore.getState().loadThreads(true);
        });
        probe.__jmailEventProbe = { ...(probe.__jmailEventProbe ?? {}), compose: "registered", changed: "registered" };
      } catch (e) {
        probe.__jmailEventProbe = { ...(probe.__jmailEventProbe ?? {}), compose: "reg-error", err: String(e).slice(0, 200) };
      }
    })();
    return () => {
      dead = true;
      unCompose?.();
      unChanged?.();
    };
  }, []);

  // ── 2026-12-27 相关改进：同账号异步移动失败事件（成功静默不发事件）──────────
  // 后台 IMAP 失败 → 后端已本地回滚并 emit win-move-async-result；store 按 batchId
  // 去重、展示后端 message（含具体报错与已移回提示）并按本地库刷新当前列表/未读。
  React.useEffect(() => {
    let unMoveAsync: (() => void) | undefined;
    let dead = false;
    void onWinMoveAsyncResult((ev) => {
      void useStore.getState().handleWinMoveAsyncResult(ev);
    })
      .then((f) => {
        if (dead) f();
        else unMoveAsync = f;
      })
      .catch(() => {
        /* 非 Tauri 环境（纯浏览器 dev）静默 */
      });
    return () => {
      dead = true;
      unMoveAsync?.();
    };
  }, []);

  // ── 开发阶段：系统托盘事件联动（项目负责人 指令，Foxmail 模式）─────────────────────────
  // 壳侧托盘菜单 emit 三事件；前端 store 复用既有链路（选型理由见 main.rs
  // build_tray 注释）：fetch-all → syncAllAccounts 全量编排（F8 错误浮出链 +
  // 进度子窗 + 智能通知计数全复用）；fetch-new → 选中账户（聚合态取首账户）
  // 单账户 syncAccount（同一条 sync_all_sequential 编排链）；compose-new →
  // openCompose 弹窗。窗口隐藏态下 WebView2 存活，监听不丢。
  React.useEffect(() => {
    let unAll: (() => void) | undefined;
    let unNew: (() => void) | undefined;
    let unCompose: (() => void) | undefined;
    let dead = false;
    void (async () => {
      try {
        const { listen } = await import("@tauri-apps/api/event");
        if (dead) return;
        unAll = await listen("tray-fetch-all", () => {
          void useStore.getState().syncAllAccounts();
        });
        unNew = await listen("tray-fetch-new", () => {
          const st = useStore.getState();
          const id = st.selectedAccountId ?? st.accounts[0]?.id ?? null;
          if (id != null) void st.syncAccount(id);
          else void st.syncAllAccounts(); // 无账户 → 全量编排自然空转收尾
        });
        unCompose = await listen("tray-compose-new", () => {
          useStore.getState().openCompose();
        });
      } catch {
        /* 非 Tauri 环境（纯浏览器 dev）静默 */
      }
    })();
    return () => {
      dead = true;
      unAll?.();
      unNew?.();
      unCompose?.();
    };
  }, []);

  // ── 2026-12-26 新邮件浮动提醒联动（相关改进）───────────────────────────
  // 提醒框点击 → Rust mail_alert_activate（置前主窗）→ emit `mail-alert-open` →
  // 主窗切回邮件页并定位账号/文件夹/线程（或平铺邮件）；卸载时清理监听。
  React.useEffect(() => {
    let unOpen: (() => void) | undefined;
    let dead = false;
    void onMailAlertOpen((target) => {
      void useStore.getState().openMailFromAlert(target);
    })
      .then((f) => {
        if (dead) f();
        else unOpen = f;
      })
      .catch(() => {
        /* 非 Tauri 环境（纯浏览器 dev）静默 */
      });
    return () => {
      dead = true;
      unOpen?.();
    };
  }, []);

  // ── 2026-12-17 项目负责人：主窗关闭行为询问（偏好=ask 时点 X 由壳侧 emit 本事件）────
  // 对话框选择 → store.setCloseBehavior（记忆）+ 壳侧隐藏/退出命令；下次点 X
  // 壳侧直接按 ui-config 的 closeBehavior 执行，不再 emit 本事件。
  React.useEffect(() => {
    let unClose: (() => void) | undefined;
    let dead = false;
    void (async () => {
      try {
        const { listen } = await import("@tauri-apps/api/event");
        if (dead) return;
        unClose = await listen("close-requested", () => {
          setCloseDialogOpen(true);
        });
      } catch {
        /* 非 Tauri 环境（纯浏览器 dev）静默 */
      }
    })();
    return () => {
      dead = true;
      unClose?.();
    };
  }, []);

  // ── 开发阶段 任务1：托盘菜单三语联动（语言跟随软件语言）───────────────────────
  // 语言真源 = 前端 i18n 引擎（store.lang，localStorage "jmail.lang"）；启动
  // 初始化（App 首帧 setState 回填）与设置页切换（store.setLang）都收敛到
  // store.lang —— 订阅该值变化即 invoke 壳侧原地重建托盘菜单（首次挂载亦触发
  // =「启动即调」；reader 子窗不渲染 Shell，单写者 = 主窗）。失败静默：
  // 托盘菜单文案退化为壳侧默认 zh，不影响任何功能路径。
  React.useEffect(() => {
    void api.setTrayLanguage(s.lang).catch(() => {
      /* 非 Tauri 环境（纯浏览器 dev）静默 */
    });
  }, [s.lang]);

  // ── 项目负责人 2026-12-14：主界面新版本横幅（参照 EasySSH initUpdater）────────────
  // 启动 3s 后静默首检 + 按 updateCheckIntervalHours 周期复查（计时锚定
  // lastCheckAt；失败静默不打断用户）。检查入口与设置页共用（updateBanner.ts
  // 互斥 + 共享状态源）；「启动时自动检查更新」关闭则不调度（与设置页口径一致）。
  const autoUpdateOn = localStorage.getItem("jmail.updater.auto") !== "0";
  React.useEffect(() => {
    if (!autoUpdateOn) return;
    return startAutoUpdateCheck(s.updateCheckIntervalHours);
  }, [autoUpdateOn, s.updateCheckIntervalHours]);

  // ── 开发阶段 布局状态机（相关改进 多选缩回 + 相关改进 三模式统一）────────────────
  const bottom = s.readerLayout === "bottom";
  const multiMode = s.multiSelectedIds.length > 0;
  // 2026-12-27 相关改进：多选时阅读区布局/分栏/宽度/可见性不变——显隐只由
  // readerLayout / readerCollapsed 决定；multiMode 仅清空阅读内容（空态占位）。
  const { readerShown, edgeShown } = readerLayoutVisibility({
    multiMode,
    readerLayout: s.readerLayout,
    readerCollapsed: s.readerCollapsed,
  });
  const expandReader = () => {
    const st = useStore.getState();
    const plan = planReaderExpand({ multiMode: st.multiSelectedIds.length > 0 });
    if (plan.clearMultiSelect) st.clearMultiSelect();
    useStore.setState({ readerCollapsed: plan.readerCollapsed });
    void st.saveUiPatch({ readerCollapsed: plan.readerCollapsed });
  };

  return (
    <LangContext.Provider value={s.lang}>
      <div className="app">
        <TopBar />
        {/* 项目负责人 2026-12-14：新版本横幅（无新版返回 null；forced 不可关闭） */}
        <UpdateBanner />
        {s.view === "mail" && <Toolbar />}
        <div className="app-body">
          {s.view === "settings" ? (
            <SettingsView />
          ) : s.view === "outbox" ? (
            /* 开发阶段 开发阶段#3：发件箱独立页（列表口径与主列表一致；Toolbar 仅邮件视图） */
            <OutboxView />
          ) : (
            <>
              <Sidebar />
              <div className={`main-area ${bottom ? "main-bottom" : ""}`}>
                <ThreadList />
                {readerShown && (
                  <div
                    className="reader-wrap"
                    style={bottom ? { height: s.readerHeight } : { width: s.readerWidth }}
                  >
                    {/* 开发阶段 相关改进：把手在内容区左缘（列表与内容区之间）——
                        resizer-h（底部模式上缘条）为 absolute 不受顺序影响 */}
                    <ReaderResizer bottom={bottom} />
                    <ReaderPane />
                  </div>
                )}
                {edgeShown && <ReaderEdge bottom={bottom} onExpand={expandReader} />}
              </div>
            </>
          )}
        </div>
        <StatusBar />
        {s.composeOpen && <ComposeWindow />}
        {s.wizardOpen && <AccountWizard />}
        <ErrorDialog />
        {/* 2026-12-17 项目负责人：关闭行为询问对话框（两选项，选择即记忆） */}
        {closeDialogOpen && <CloseWindowDialog onDismiss={() => setCloseDialogOpen(false)} />}
        {/* 开发阶段 相关改进：批量删除确认框（多选态 Toolbar 删除/操作条触发） */}
        {s.batchDeleteAsk && s.multiSelectedIds.length > 0 && (
          <ConfirmDialog
            title={t("list.confirmBatchDeleteTitle")}
            body={t("list.confirmBatchDeleteBody", { n: s.multiSelectedIds.length })}
            confirmKey="list.batchDelete"
            onConfirm={() => void s.batchDeleteSelected()}
            onCancel={() => s.setBatchDeleteAsk(false)}
          />
        )}
        {/* 开发阶段 P1-⑤（相关改进）：标记垃圾确认框——Toolbar junk → setJunkAsk("junk")；
            确定后 runJunkMove（远端 MOVE，离线降级软删口径）。 */}
        {s.junkAsk && s.junkAskKind === "junk" && (s.message || s.multiSelectedIds.length > 0 || s.junkAskThreadId != null) && (
          <ConfirmDialog
            title={t("junk.confirmTitle")}
            body={
              s.multiSelectedIds.length > 0
                ? t("junk.confirmBodyBatch", { n: s.multiSelectedIds.length })
                : t("junk.confirmBody")
            }
            confirmKey="junk.confirmOk"
            onConfirm={() => void s.runJunkMove()}
            onCancel={() => s.setJunkAsk(null)}
          />
        )}
        {/* 相关改进⑧：垃圾夹内「取消标记垃圾」确认框——unjunkAsk 链路
            （runJunkMove kind=unjunk → 目标=收件箱 MOVE）。 */}
        {s.junkAsk && s.junkAskKind === "unjunk" && (s.message || s.multiSelectedIds.length > 0 || s.junkAskThreadId != null) && (
          <ConfirmDialog
            title={t("junk.unjunkTitle")}
            body={
              s.multiSelectedIds.length > 0
                ? t("junk.unjunkBodyBatch", { n: s.multiSelectedIds.length })
                : t("junk.unjunkBody")
            }
            confirmKey="junk.unjunkOk"
            onConfirm={() => void s.runJunkMove()}
            onCancel={() => s.setJunkAsk(null)}
          />
        )}
        {/* 开发阶段 相关改进：转移/复制对话框（Toolbar moveTo / multibar / 右键 → runMoveAsk）
            P0 2026-12-22：渲染门补「右键所指行」形态（moveAskThreadId != null）——
            行未打开态（s.message==null）且无多选时也能弹出（junkAsk 门同形）。 */}
        {s.moveAsk && (s.message || s.multiSelectedIds.length > 0 || s.moveAskThreadId != null) && s.folders.length > 0 && (
          <MoveDialog
            folders={s.folders}
            mode={s.moveAskMode}
            onConfirm={(target) => {
              void s.runMoveAsk(target);
              return Promise.resolve();
            }}
            onCancel={() => s.setMoveAsk(false)}
          />
        )}
        {/* 开发阶段 相关改进：拖拽多选到文件夹确认 */}
        {s.dropAskTarget != null && s.multiSelectedIds.length > 0 && (
          <ConfirmDialog
            title={t("folder.dropTitle")}
            body={t("folder.dropBody", { n: s.multiSelectedIds.length, name: s.folders.find((f) => f.id === s.dropAskTarget)?.displayName ?? "" })}
            confirmKey="common.ok"
            onConfirm={() => {
              const target = s.dropAskTarget;
              s.setDropAskTarget(null);
              if (target != null) void s.runMoveAsk(target);
            }}
            onCancel={() => s.setDropAskTarget(null)}
          />
        )}
        {/* 2026-12-27 相关改进：跨账号拖拽复制确认（仅 IMAP 目标；取消不执行） */}
        {s.crossCopyAsk && (
          <ConfirmDialog
            title={t("folder.crossCopyTitle")}
            body={t("folder.crossCopyBody", {
              from: s.crossCopyAsk.sourceLabel,
              to: s.crossCopyAsk.targetLabel,
              n: s.crossCopyAsk.messageIds.length,
            })}
            confirmKey="folder.crossCopyConfirm"
            onConfirm={() => {
              void s.runCrossCopy();
            }}
            onCancel={() => s.cancelCrossCopy()}
          />
        )}
        {/* 开发阶段 相关改进：命令面板（顶栏 Ctrl+K 按钮/面板动作清单） */}
        {paletteOpen && <CommandPalette onClose={() => setPaletteOpen(false)} />}
        {s.toast && <div className="toast">{t(s.toast, s.toastVars ?? undefined)}</div>}
      </div>
    </LangContext.Provider>
  );
}

export function App() {
  const [lang] = React.useState<Lang>(() => {
    const saved = localStorage.getItem("jmail.lang");
    return saved === "zh" || saved === "zh-TW" || saved === "en" ? saved : "zh";
  });
  const [theme] = React.useState<"light" | "dark">(() => {
    const saved = localStorage.getItem("jmail.theme");
    return saved === "dark" ? "dark" : "light";
  });
  // store 初始值：首帧前从 localStorage 回填（语言/主题持久化）
  React.useEffect(() => {
    useStore.setState({ lang, theme });
    applyTokensToDom(theme);
  }, [lang, theme]);
  return (
    <LangContext.Provider value={lang}>
      <Shell />
    </LangContext.Provider>
  );
}
