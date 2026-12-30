/**
 * Jmail（捷妹儿）鸿蒙主壳（开发阶段 真实化线）。
 *
 * 断点（docs/06 §3.1 + docs/10 §1.1/§3）：
 *   compact (<600vp)：单栏推栈 + 底部三 Tab + 抽屉（SideBarContainer，autoHide）
 *   medium   (600–840vp)：邮箱 Tab 内双栏（列表 320vp + 右阅读窗格就地替换，不推栈）+ 底部三 Tab + 抽屉
 *   expanded (≥840vp)：GridRow 三栏（左树常驻复用 DrawerContent / 列表 / 阅读），底部导航退役（A2）
 *
 * 开发阶段 修复要点（项目负责人 鸿蒙 7 真机实测缺陷台账）：
 *   1) 断点死锁：旧实现 @Local bp 只由 lg 分支内的 GridRow.onBreakpointChange 赋值，
 *      而该 GridRow 只在 bp==='lg' 时渲染 → md/lg 永不可达。现改为顶层窗口尺寸订阅
 *      （window.on('windowSizeChange') + 根容器 onAreaChange 双源）在 build 之外赋值，
 *      GridRow 只负责摆放不再拥有 bp 状态；三形态切换不重建页面（列表/阅读状态保活）。
 *   2) 设置页四行接线：SettingsPane 新增 onOpenPage → 本页四个 NavDestination（账户管理/外观/发件箱/关于）。
 *   3) 阅读页底部五动作真实接通：回复/全部回复/转发（撰写预填）+ 归档/删除（moveMessage + 撤销）。
 *   4) 聚合收件箱跨账户合并（多账户 listThreads 归并按时序）+ 行内账户色标。
 *   5) 已读延迟 1s（对齐 Android delay(1000)），期间快速返回不置位。
 *   6) 列表虚拟化 + 触底分页 + 下拉刷新 + 滑动手势/批量/撤销 + 离线芯片 + 空态四类 + 启动错误卡。
 *
 * 架构规范 2（项目工程规范）：UI → commons/core → NAPI so → jmail-api 门面，零协议零 SQL。
 * 状态管理 V2（@ComponentV2/@Local；回调走 @Param 函数）。
 */

import { window } from '@kit.ArkUI';
import { common } from '@kit.AbilityKit';
import { emitter } from '@kit.BasicServicesKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

import { ThreadItem } from '../model/MailModels';
import { AccountDto, AccountFolders, AttachmentDto, ComposeInput, ConflictDto, FolderDto, IdentityDto,
  LabelDto, LicenseVerifyDto, MailAttachmentInput, MessageDto, SyncEventDto, ThreadDto } from '../commons/core/JmailDtos';
import { JmailRepository } from '../commons/core/JmailRepository';
import { VIP_STATE_ACTIVE, VIP_STATE_EXPIRED, VIP_STATE_LOADING, VIP_STATE_REVOKED, atAccountLimit, vipStateOf } from '../commons/VipStatus';
import { CredentialVault } from '../commons/CredentialVault';
import { PrivacyPrefs } from '../components/PrivacyGate';
import { StatsReport } from '../commons/StatsReport';
import { MailDisplayPrefs } from '../commons/MailDisplayPrefs';
import { AccountOrderPrefs } from '../commons/AccountOrderPrefs';
import { mergeAccountOrder, sameAccountOrder } from '../commons/AccountOrder';
import { ThemePrefs, ThemeSettings } from '../commons/ThemePrefs';
import { NotifyPrefs, NotifySettings } from '../commons/NotifyPrefs';
import { Notifier } from '../commons/Notifier';
import { BackgroundSync } from '../commons/BackgroundSync';
import { MovedRef, SpecialUse, foldersOf, invalidateFolders, moveThreadTo, resolveSpecialFolder, setThreadSeen,
  setThreadStarred, undoMove } from '../commons/MailActions';
import { NetWatcher } from '../commons/NetWatcher';
import { bindToastContext, toast } from '../commons/Toast';
import { AppLockGate } from '../security/AppLock';
import { OtaManager } from '../commons/ota/OtaManager';
import { OtaCheckState, OtaPhase } from '../commons/ota/OtaModels';

import { DrawerContent } from '../components/DrawerContent';
import { ThreadDataSource, ThreadListPane, ThreadListView } from '../components/ThreadListPane';
import { MailThreadView, formatBytes, formatMailTime } from '../components/ReadPanes';
import { SearchPane, SettingsPane } from '../components/TabPanes';
import { AccountWizardPane } from '../components/AccountWizardPane';
import { AboutPane, AccountsPane, AppearancePane, OutboxPane, SubPageHeader, VipPane } from '../components/SettingsSubPanes';
import { NotifyPane } from '../components/NotifyPane';
import { PrivacyGate } from '../components/PrivacyGate';
import { DiagnosticsPane } from '../components/DiagnosticsPane';
import { BackupPane, LabelsPane } from '../components/DataPanes';
import { RulesPane } from '../components/RulesPane';
import { OtaUpdatePrompt } from '../components/OtaUpdatePrompt';
import { OtaUpdatePane } from '../components/OtaUpdatePane';
import { baseName, fileSize, mimeOf, openSavedFile, pickFiles, readBase64, saveBytesAs } from '../commons/FilePickers';
import { EffectiveLimit, formatQuota, isProviderBound, resolveSendLimit } from '../commons/SendQuota';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'Index';

const SIDEBAR_MIN_WIDTH: number = 280; // 抽屉最小内容宽（docs/10 §2.2）
const READ_BAR_ICON: number = 22;
const PAGE_SIZE: number = 50; // listThreads 分页（首屏 50）
const BP_MEDIUM: number = 600; // breakpoint.medium = 600vp
const BP_EXPANDED: number = 840; // breakpoint.expanded = 840vp
const SEEN_DELAY_MS: number = 1000; // 已读延迟 1s（docs/10 §5.3，对齐 Android delay(1000)）
const UNDO_WINDOW_MS: number = 5000; // 撤销窗口 5s（docs/10 §5.6）
const QUOTE_PREVIEW_CHARS: number = 200; // 引用原文前 200 字（回应/转发预填口径）
const PARTICIPANT_MAX: number = 3; // 线程条头像堆叠上限
/** 通知深链事件（EntryAbility.onNewWant 发出；应用存活时由 Index 消费）。 */
const DEEP_LINK_EVENT: string = 'jmail.deepLink.thread';
/** 附件上限（与 core sendMail 校验同口径）：单封 10MB / 合计 20MB / 最多 9 个。
 *  注意：这是**客户端**上限；服务商配额（Gmail 25MB / 163 20MB …）见 commons/SendQuota.ets，
 *  实际生效上限取两者较小值（审计 P0：此前只提示客户端上限，服务商配额 0 信号）。 */
const MAX_ATTACH_BYTES: number = 10 * 1024 * 1024;
const MAX_ATTACH_TOTAL_BYTES: number = 20 * 1024 * 1024;
const MAX_ATTACH_COUNT: number = 9;

/** 头像色轮换（五 token 色；零字面色值）。 */
const AVATAR_COLORS: ResourceColor[] = [
  $r('app.color.c_primary'), $r('app.color.c_accent'), $r('app.color.c_success'),
  $r('app.color.c_warning'), $r('app.color.c_danger')
];

/** 地址归一：'张三 <a@b.c>' → 'a@b.c'（撰写预填必须拿裸地址）。 */
function addrOf(text: string): string {
  const m = /<([^<>]+)>/.exec(text);
  if (m !== null && m.length > 1) {
    return m[1].trim();
  }
  return text.trim();
}

/** 收件人串 → 地址数组（逗号/分号分隔，容忍空段）。 */
function splitAddrs(text: string): string[] {
  if (text === '') {
    return [];
  }
  const parts = text.split(/[,;，；]/);
  const out: string[] = [];
  for (const p of parts) {
    const a = addrOf(p);
    if (a !== '' && a.indexOf('@') > 0) {
      out.push(a);
    }
  }
  return out;
}

/** ThreadDto → 列表 UI 模型（含账户色标：AccountDto.color 缺失时按账户索引取 AVATAR_COLORS）。 */
function toThreadItem(t: ThreadDto, idx: number, noSubject: string, accounts: AccountDto[]): ThreadItem {
  const avatar = t.fromText.trim().charAt(0).toUpperCase();
  let accIdx = -1;
  for (let i = 0; i < accounts.length; i++) {
    if (accounts[i].id === t.accountId) {
      accIdx = i;
      break;
    }
  }
  const acc: AccountDto | null = accIdx >= 0 ? accounts[accIdx] : null;
  let accColor: ResourceColor = AVATAR_COLORS[(accIdx >= 0 ? accIdx : 0) % AVATAR_COLORS.length];
  if (acc !== null && acc.color !== null && acc.color !== '') {
    accColor = acc.color;
  }
  return new ThreadItem(t.fromText, t.subject ?? noSubject, t.snippet, formatMailTime(t.lastAt),
    t.unreadCount > 0, t.unreadCount, avatar, AVATAR_COLORS[idx % AVATAR_COLORS.length],
    t.threadId, t.accountId, accColor, t.messageCount, t.starred);
}

/**
 * 文件夹加载目标是否仍属当前上下文：
 * 单账户（currentAccountId >= 0）= 当前账户；聚合态（-1）= 仅首账户预取。
 * 切账户/删除账户后，旧请求结果与旧错误都不得覆盖新上下文。
 */
function isFolderTargetCurrent(accountId: number, currentAccountId: number,
  firstAccountId: number): boolean {
  if (currentAccountId >= 0) {
    return currentAccountId === accountId;
  }
  return firstAccountId >= 0 && firstAccountId === accountId;
}

/** 文件夹加载请求是否仍为最新且目标未切换（序号 + 账户双重校验，过期返回丢弃）。 */
function isFolderLoadCurrent(seq: number, loadSeq: number, accountId: number,
  currentAccountId: number, firstAccountId: number): boolean {
  return seq === loadSeq && isFolderTargetCurrent(accountId, currentAccountId, firstAccountId);
}

/** 错误摘要：单行、截断；仅用于 hilog.warn 与状态文案（不记录凭据/邮件正文）。 */
function folderErrorSummary(raw: string): string {
  const oneLine = raw.replace(/\s+/g, ' ').trim();
  return oneLine.length > 160 ? oneLine.substring(0, 160) : oneLine;
}

/**
 * 解析抽屉文件夹 dest：`folder:<accountId>:<folderId>`。
 * 返回 [accountId, folderId]；格式非法返回 []（调用方据此忽略，不误选其他账户）。
 */
function parseFolderDest(dest: string): number[] {
  if (!dest.startsWith('folder:')) {
    return [];
  }
  const parts = dest.substring('folder:'.length).split(':');
  if (parts.length !== 2) {
    return [];
  }
  const accountId = Number(parts[0]);
  const folderId = Number(parts[1]);
  if (!Number.isInteger(accountId) || !Number.isInteger(folderId) || accountId < 0 || folderId < 0) {
    return [];
  }
  return [accountId, folderId];
}

/**
 * 按 accountId 顺序重排账号对象数组（纯函数）。
 * 不在顺序里的账号按原数组顺序补到末尾（与 mergeAccountOrder 同口径，双保险）。
 */
function orderAccounts(accounts: AccountDto[], order: number[]): AccountDto[] {
  const out: AccountDto[] = [];
  for (let i = 0; i < order.length; i++) {
    for (let j = 0; j < accounts.length; j++) {
      if (accounts[j].id === order[i] && out.indexOf(accounts[j]) < 0) {
        out.push(accounts[j]);
        break;
      }
    }
  }
  for (let i = 0; i < accounts.length; i++) {
    if (out.indexOf(accounts[i]) < 0) {
      out.push(accounts[i]);
    }
  }
  return out;
}

@Entry
@ComponentV2
struct Index {
  // ── 形态（顶层，窗口订阅驱动；见文件头修复要点 1）──
  @Local bp: string = 'sm';
  @Local winWidthVp: number = 0;
  @Local drawerOpen: boolean = false;
  @Local selectedTab: number = 0;
  @Local selectedIndex: number = -1;
  @Local activeDest: string = 'aggregate';
  /** 邮件聚合显示开关（相关改进 · 0.8.22）：false = 各账户独立视图（隐藏聚合收件箱）。 */
  @Local aggregateEnabled: boolean = true;
  /** 会话聚合开关（相关改进 · 0.8.22）：false（默认）= 逐封平铺每封独立一行；
   *  true = 会话线程聚合（同主题同人归并一行，现行为）。区别于账户层 aggregateEnabled。 */
  @Local threadGroupOn: boolean = false;
  @Local listTitle: ResourceStr = $r('app.string.top_bar_title_inbox');

  // ── 核心数据 ──
  @Local accounts: AccountDto[] = [];
  /** 当前账户 folders（兼容 currentFolderName 等既有调用；与抽屉按账户分组同步维护） */
  @Local folders: FolderDto[] = [];
  /** 按账户分组的 folders（抽屉每账户行下渲染；folders/error 按账户隔离） */
  @Local foldersByAccount: AccountFolders[] = [];
  @Local rawThreads: ThreadDto[] = [];
  @Local rowCount: number = 0;
  @Local currentAccountId: number = -1; // -1 = 聚合收件箱（跨账户）
  @Local currentFolderId: number = -1; // -1 = 全部文件夹
  @Local syncState: string = 'idle'; // idle | syncing | failed
  @Local syncText: string = '';
  @Local bootError: string = '';
  @Local bootBusy: boolean = false;
  @Local accountsTick: number = 0; // 向导/删除后账户变更信号（子页重载）
  /**
   * 有效账户上限（方案 §9.4 鸿蒙 P4③：改读 effectiveAccountLimit）。
   * -1 = 不限（VIP 已激活）；>= 0 = 免费档上限。启动取一次，激活/解除 VIP 后刷新一次；
   * 另由 VIP 到期重评定时器周期性刷新（相关改进：到期软降级不重启即生效）。
   */
  @Local accountLimit: number = -1;
  /** VIP 三态（设置页 VIP 行摘要用；判据在 commons/VipStatus）。 */
  @Local vipState: string = VIP_STATE_LOADING;
  @Local vipEmail: string = '';

  // ── 列表态 ──
  @Local refreshing: boolean = false;
  @Local loadingMore: boolean = false;
  @Local hasMore: boolean = false;
  @Local emptyKind: string = 'folder'; // noAccount | offline | folder
  /** 首屏加载态（与空态互斥，避免冷启时"暂无邮件"闪一下）。 */
  @Local listLoading: boolean = false;
  @Local offline: boolean = false;

  // ── 多选/撤销 ──
  @Local selecting: boolean = false;
  @Local checkedIdx: number[] = [];
  @Local undoVisible: boolean = false;
  @Local undoText: string = '';

  // ── 外观（ThemePrefs 透传）──
  @Local fontLarge: boolean = false;
  @Local densityCompact: boolean = false;
  /** 列表手势开关（外观页；关掉后列表行不响应 swipe，长按菜单仍可用）。 */
  @Local gesturesEnabled: boolean = true;

  // ── 阅读态 ──
  @Local readMessages: MessageDto[] = [];
  @Local readSubject: string = '';
  @Local readCount: number = 0;
  /** 按需补正文（header_only → getMessageBody）的 loading / 失败原文。 */
  @Local readLoading: boolean = false;
  @Local readBodyError: string = '';
  /** 会话级「显示图片」记忆（threadId 集合；打开不同会话各自独立）。 */
  @Local imagesAllowed: boolean = false;
  /** 阅读页「更多」半模态（标签 / 稍后 / 显示图片）。 */
  @Local extraSheetVisible: boolean = false;
  @Local labelList: LabelDto[] = [];
  @Local threadLabelIds: number[] = [];
  @Local labelsBusy: boolean = false;

  // ── 冲突（同步冲突卡片）──
  @Local conflicts: ConflictDto[] = [];
  @Local conflictExpanded: boolean = false;

  // ── 移动文件夹半模态 ──
  @Local moveSheetVisible: boolean = false;
  @Local moveTargets: FolderDto[] = [];

  // ── 通知（开发阶段 后台收信线）──
  @Local notifySettings: NotifySettings = new NotifySettings();
  /** 通知深链挂起的会话（EntryAbility 写 AppStorage → 列表就绪后消费）。 */
  @Local pendingThreadId: number = -1;
  /** 首启隐私同意态（H7 / 相关改进）：false = 未同意，渲染全屏同意层且不 init/不联网。 */
  @Local privacyAccepted: boolean = true;
  /** 实时通道冷启恢复只做一次（切账户/刷新不重复挂 IDLE）。 */
  private realtimeRestored: boolean = false;

  // ── 撰写态 ──
  @Local composeTo: string = '';
  @Local composeSubject: string = '';
  @Local composeBody: string = '';
  @Local composeBusy: boolean = false;
  @Local composeTip: string = '';
  @Local composeAccountId: number = -1;
  /** 发件身份（listIdentities；-1 = 默认身份）。 */
  @Local composeIdentities: IdentityDto[] = [];
  @Local composeIdentityId: number = -1;
  /** 附件（头部 10MB / 合计 20MB 上限）；composeAttachNames 与 attachments 下标对齐用于展示。 */
  @Local composeAttachments: MailAttachmentInput[] = [];
  @Local composeAttachNames: string[] = [];
  /** 与 attachments 下标对齐的字节数（合计上限判定用，避免从展示串反解析）。 */
  @Local composeAttachSizes: number[] = [];
  @Local composeAttachError: string = '';
  /** 续写的草稿消息 id（-1 = 新写）：保存草稿时替换旧稿，删除草稿时按此定位。 */
  @Local composeDraftId: number = -1;

  navStack: NavPathStack = new NavPathStack();

  /** 列表数据源（唯一实例贯穿三形态：断点切换不重建、不丢滚动）。 */
  private ds: ThreadDataSource = new ThreadDataSource();
  /** 已放行远程图片的会话（显示图片记忆，进程内有效）。 */
  private allowedImageThreads: Set<number> = new Set<number>();
  /** 已加载游标（分页 offset）。 */
  private pageOffset: number = 0;
  /** 列表加载序号：切账户/文件夹/刷新时递增，过期结果丢弃（复审 P2）。 */
  private loadSeq: number = 0;
  /** 阅读请求序号：clearReading() 与每次 openThreadDto 递增；晚到异步写回前比对此值（防旧会话覆盖新选择）。 */
  private readSeq: number = 0;
  /** 当前阅读态对应的会话 / 账户 id（-1 = 未选中）；晚到写回比对。 */
  private readThreadId: number = -1;
  private readAccountId: number = -1;
  /** 文件夹加载序号：切账户/重载/账户失效时递增，过期返回（含错误）丢弃。 */
  private folderLoadSeq: number = 0;
  /** 按账户的 folder 请求序号（抽屉各账户独立加载；同账户旧请求晚到丢弃）。 */
  private folderAccountSeq: Map<number, number> = new Map<number, number>();
  /** 当前 folders 所属账户（-1 = 无）；防止跨账户旧文件夹混入。 */
  private foldersOwnerId: number = -1;
  /** 文件夹加载错误：与线程 syncState/syncText 分离，loadThreads 成功不清除。 */
  @Local foldersError: string = '';
  /** 待撤销的移动引用（5s 窗口）。 */
  private pendingUndo: MovedRef[] = [];
  private undoTimer: number = -1;
  /** 已读延迟定时器。 */
  private seenTimer: number = -1;
  private netWatcher: NetWatcher | null = null;
  /** 深链事件回调（aboutToAppear 订阅 / aboutToDisappear 反订阅）。 */
  private deepLinkCb: ((data: emitter.EventData) => void) | null = null;
  /** OTA 检查状态回调（0.8.20 开发阶段；事件 jmail.ota.changed → 重读 OtaManager.currentState()）。 */
  private otaCb: ((data: emitter.EventData) => void) | null = null;
  /** OTA 提示层本地快照（只存原始值，避免嵌套对象观测差异）。 */
  @Local otaPhase: string = OtaPhase.IDLE;
  @Local otaCurrentVersion: string = '-';
  @Local otaNewVersion: string = '';
  @Local otaNewVersionCode: number = 0;
  @Local otaMinVersion: string = '';
  @Local otaNotes: string = '';
  @Local otaForcedFlag: boolean = false;
  /** 本次进程内用户点「稍后」隐藏的版本（换新版本号后再次提示）。 */
  @Local otaDismissedCode: number = 0;
  private win: window.Window | null = null;
  private sizeListener: ((size: window.Size) => void) | null = null;
  /**
   * VIP 到期重评定时器（相关改进）。
   *
   * 为什么需要：core 的 `effective_account_limit` 是**每次查询现读现验**（无缓存），
   * 但本页 `accountLimit`/`vipState` 是 @Local 快照，原实现只在启动与激活/解除时刷新——
   * 到期发生在会话中途时软降级不生效，直到冷启。加一个 60s 周期重读即可在不改
   * 门面接口的前提下让降级实时化（设置页 VIP 行/账户上限行随 @Local 自动重渲染）。
   */
  private vipRefreshTimer: number = -1;
  /** 重读周期（毫秒）：到期后最多 60s 内软降级生效。 */
  private static readonly VIP_REFRESH_INTERVAL_MS: number = 60_000;

  /** 资源字符串解析（模板串插值必须先取实际文案，防 [object Object]）。 */
  private resStr(res: Resource, ...args: string[]): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id, ...args);
    } catch (err) {
      // 资源读取失败（resId 非法等）：绝不抛给 UI，留痕后回空串
      hilog.warn(0x0000, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  aboutToAppear(): void {
    bindToastContext(this.getUIContext());
    this.restoreInitialTab();
    this.initBreakpoint();
    // 外观是纯本地偏好（Preferences + 应用级 ColorMode），不含 init/联网；
    // 放在隐私门之前应用，避免同意后首帧闪浅色。
    this.initAppearance();
    // H7 / 相关改进：首启隐私门——未同意前**不调 bootstrap()（不 init 核心）、
    // 不注册网络监听、不读账户/不联网**，只渲染全屏同意层。
    if (!PrivacyPrefs.isAccepted(this.getUIContext().getHostContext())) {
      this.privacyAccepted = false;
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'privacy gate: not accepted, defer bootstrap');
      return;
    }
    this.privacyAccepted = true;
    this.startAfterConsent();
  }

  /** 已同意（或刚同意）后的既有启动链：网络监听 → 通知偏好 → 深链 → 核心 bootstrap。 */
  private startAfterConsent(): void {
    this.initNetwork();
    this.initNotify();
    this.subscribeDeepLink();
    this.pickPendingThread();
    this.bootstrap();
    this.startVipRefreshTimer();
    // 0.8.20 OTA 开发阶段：隐私已同意后订阅检查状态，并安排「启动后延迟 3s 首检 + 退避」
    // （自动检查档位/失败退避均在 OtaManager.autoCheckIfDue 内判定）。
    const otaCtx = this.getUIContext().getHostContext();
    if (otaCtx !== undefined) {
      this.subscribeOta();
      this.applyOtaState(OtaManager.currentState());
      OtaManager.onAppLaunch(otaCtx as common.UIAbilityContext);
    }
  }

  /** OTA 状态订阅（事件只做信号，真实快照从 OtaManager.currentState() 重读）。 */
  private subscribeOta(): void {
    if (this.otaCb !== null) {
      return;
    }
    this.otaCb = (data: emitter.EventData): void => {
      this.applyOtaState(OtaManager.currentState());
    };
    try {
      emitter.on(OtaManager.EVENT_CHANGED, this.otaCb);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'ota emitter.on failed: %{public}s', (e as Error).message);
    }
  }

  private unsubscribeOta(): void {
    if (this.otaCb === null) {
      return;
    }
    try {
      emitter.off(OtaManager.EVENT_CHANGED, this.otaCb);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'ota emitter.off failed: %{public}s', (e as Error).message);
    }
    this.otaCb = null;
  }

  private applyOtaState(s: OtaCheckState): void {
    this.otaPhase = s.phase;
    if (s.currentVersionName !== '') {
      this.otaCurrentVersion = s.currentVersionName;
    }
    if (s.candidate !== null) {
      this.otaNewVersion = s.candidate.version;
      this.otaNewVersionCode = s.candidate.versionCode;
      this.otaMinVersion = s.candidate.minVersion;
      this.otaNotes = s.candidate.notes;
      this.otaForcedFlag = s.candidate.forced;
    } else if (s.phase !== OtaPhase.CHECKING) {
      this.otaNewVersion = '';
      this.otaNewVersionCode = 0;
      this.otaMinVersion = '';
      this.otaNotes = '';
      this.otaForcedFlag = false;
    }
  }

  /** 新版/强制提示层是否显示：强制（minVersion 不满足）不可关闭；普通新版可「稍后」。 */
  private otaPromptVisible(): boolean {
    if (!this.privacyAccepted) {
      return false;
    }
    if (this.otaPhase === OtaPhase.MANUAL_REQUIRED) {
      return true;
    }
    if (this.otaPhase === OtaPhase.AVAILABLE) {
      return this.otaNewVersionCode > 0 && this.otaNewVersionCode !== this.otaDismissedCode;
    }
    return false;
  }

  /** 设置页「检查更新」行摘要（可用新版/需要更新；其余空）。 */
  private otaSummaryText(): string {
    if (this.otaPhase === OtaPhase.AVAILABLE) {
      return this.resStr($r('app.string.ota_status_available_fmt'), this.otaNewVersion);
    }
    if (this.otaPhase === OtaPhase.MANUAL_REQUIRED) {
      return this.resStr($r('app.string.ota_status_short_manual'));
    }
    if (this.otaPhase === OtaPhase.CHECKING) {
      return this.resStr($r('app.string.ota_checking'));
    }
    return '';
  }

  private openOtaOfficial(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    OtaManager.openOfficialDownload(ctx as common.UIAbilityContext).catch((e: Error) => {
      toast(e.message);
    });
  }

  private ignoreOtaCurrent(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    OtaManager.ignoreCurrent(ctx as common.UIAbilityContext);
  }

  /** 隐私同意层回调（H7）：落偏好 → 关层 → 走启动链。 */
  private acceptPrivacy(): void {
    const ctx = this.getUIContext().getHostContext();
    PrivacyPrefs.accept(ctx);
    this.privacyAccepted = true;
    this.startAfterConsent();
  }

  /** 启动 VIP 到期重评定时器（相关改进）：周期重读 effectiveAccountLimit + proStatus。 */
  private startVipRefreshTimer(): void {
    if (this.vipRefreshTimer >= 0) {
      return; // 幂等：重复调用不叠加定时器
    }
    this.vipRefreshTimer = setInterval(() => {
      this.loadVipAndLimit();
    }, Index.VIP_REFRESH_INTERVAL_MS);
  }

  private stopVipRefreshTimer(): void {
    if (this.vipRefreshTimer >= 0) {
      clearInterval(this.vipRefreshTimer);
      this.vipRefreshTimer = -1;
    }
  }

  aboutToDisappear(): void {
    this.clearSeenTimer();
    this.clearUndoTimer();
    this.stopVipRefreshTimer();
    this.unsubscribeDeepLink();
    this.unsubscribeOta();
    // 长时任务必须显式停（页面销毁/后台回收）；失败只留痕（BackgroundSync 内部已 catch）
    const hostCtx = this.getUIContext().getHostContext();
    if (hostCtx !== undefined && BackgroundSync.isRunning()) {
      BackgroundSync.stopLongTask(hostCtx as common.UIAbilityContext);
    }
    if (this.netWatcher !== null) {
      this.netWatcher.stop();
      this.netWatcher = null;
    }
    if (this.win !== null && this.sizeListener !== null) {
      try {
        this.win.off('windowSizeChange', this.sizeListener);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'off windowSizeChange failed: %{public}s', JSON.stringify(e));
      }
    }
    this.win = null;
    this.sizeListener = null;
  }

  /** 语言切换重建链消费端（TabPanes.applyLanguage 写 jmailInitialTab → replaceUrl 重建本页）。 */
  private restoreInitialTab(): void {
    const initialTab = AppStorage.get<number>('jmailInitialTab');
    if (initialTab !== undefined && initialTab >= 0 && initialTab <= 2) {
      this.selectedTab = initialTab;
    }
    AppStorage.setOrCreate('jmailInitialTab', 0);
  }

  // ─────────────────────────────────────────────────────────────
  // 断点（顶层赋值：window 尺寸订阅 + 根容器 onAreaChange 兜底）
  // ─────────────────────────────────────────────────────────────

  private initBreakpoint(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    window.getLastWindow(ctx).then((w: window.Window) => {
      this.win = w;
      const rect = w.getWindowProperties().windowRect;
      const ui = this.getUIContext();
      this.applyWidth(ui.px2vp(rect.width));
      const cb = (size: window.Size): void => {
        this.applyWidth(ui.px2vp(size.width));
      };
      this.sizeListener = cb;
      w.on('windowSizeChange', cb);
    }).catch((e: Error) => {
      // 窗口 API 不可用：退回 onAreaChange 单源（根容器已挂），不阻断 UI
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'getLastWindow failed: %{public}s', e.message);
    });
  }

  /** 宽度 → 三态（sm<600 / md 600–840 / lg≥840）；状态切换不重建页面、不清数据。 */
  private applyWidth(widthVp: number): void {
    if (widthVp <= 0) {
      return;
    }
    this.winWidthVp = widthVp;
    let next = 'sm';
    if (widthVp >= BP_EXPANDED) {
      next = 'lg';
    } else if (widthVp >= BP_MEDIUM) {
      next = 'md';
    }
    if (next === this.bp) {
      return;
    }
    this.bp = next;
    // 形态切换保状态（UC-1）：列表数据源/选中项/阅读内容/撰写草稿缓冲全部保持；
    // 仅当形态落到 lg（抽屉退役）时强制收起抽屉，避免 md→lg 后残留遮罩。
    if (next === 'lg') {
      this.drawerOpen = false;
    }
    // compact → medium/expanded：已推入的阅读页自动回栈（docs/10 §3 断点细则；
    // 阅读改由右窗格就地渲染，避免 md/lg 上残留一层全屏阅读页挡住双栏）
    if (next !== 'sm') {
      const names = this.navStack.getAllPathName();
      if (names.length > 0 && names[names.length - 1] === 'read') {
        this.navStack.pop();
      }
    }
  }

  // ─────────────────────────────────────────────────────────────
  // 外观 + 网络
  // ─────────────────────────────────────────────────────────────

  private initAppearance(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    const s = ThemePrefs.readSync(ctx);
    ThemePrefs.applyTheme(ctx, s.themeMode);
    this.applyAppearance(s);
  }

  private applyAppearance(s: ThemeSettings): void {
    this.fontLarge = s.fontScale === ThemePrefs.FONT_LARGE;
    this.densityCompact = s.density === ThemePrefs.DENSITY_COMPACT;
    this.gesturesEnabled = s.gesturesEnabled;
  }

  private initNetwork(): void {
    this.offline = NetWatcher.isOfflineSync();
    this.netWatcher = new NetWatcher((offline: boolean): void => {
      this.offline = offline;
      if (offline && this.syncState === 'syncing') {
        // 同步中被断网：芯片转失败提示（原文由核心事件给出，此处仅复位态）
        this.syncState = 'failed';
        this.syncText = this.resStr($r('app.string.offline_blocked'));
      }
    });
    this.netWatcher.start();
  }

  // ─────────────────────────────────────────────────────────────
  // 通知与后台收信（开发阶段）
  // ─────────────────────────────────────────────────────────────

  private initNotify(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.notifySettings = NotifyPrefs.readSync(ctx);
  }

  /** 通知深链：EntryAbility 把 jmailThreadId 写进 AppStorage，这里取走后复位（一次性信号）。 */
  private pickPendingThread(): void {
    const v = AppStorage.get<number>('jmailOpenThreadId');
    if (v !== undefined && v >= 0) {
      this.pendingThreadId = v;
      AppStorage.setOrCreate('jmailOpenThreadId', -1);
    }
  }

  /** 应用存活时点通知：EntryAbility.onNewWant → emitter → 这里直接跳会话（复审 P1-4）。 */
  private subscribeDeepLink(): void {
    this.unsubscribeDeepLink();
    this.deepLinkCb = (data: emitter.EventData): void => {
      const payload: Record<string, Object> | undefined = data.data;
      if (payload === undefined) {
        return;
      }
      const raw: Object = payload['threadId'];
      if (typeof raw === 'number' && raw >= 0) {
        this.openByThreadId(raw);
      }
    };
    try {
      emitter.on(DEEP_LINK_EVENT, this.deepLinkCb);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'emitter.on failed: %{public}s', (e as Error).message);
    }
  }

  private unsubscribeDeepLink(): void {
    if (this.deepLinkCb === null) {
      return;
    }
    try {
      emitter.off(DEEP_LINK_EVENT, this.deepLinkCb);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'emitter.off failed: %{public}s', (e as Error).message);
    }
    this.deepLinkCb = null;
  }

  /** 按 threadId 直接打开（列表里没有则挂起，等下次加载就绪再消费）。 */
  private openByThreadId(threadId: number): void {
    const idx = this.rawThreads.findIndex((t: ThreadDto): boolean => t.threadId === threadId);
    if (idx >= 0) {
      this.selectedTab = 0;
      this.openThread(idx);
      return;
    }
    this.pendingThreadId = threadId;
  }

  /** 列表就绪后打开挂起会话（通知点击直达；跨账户亦可，threadId 全局唯一）。 */
  private consumePendingThread(): void {
    if (this.pendingThreadId < 0) {
      return;
    }
    const target = this.pendingThreadId;
    this.pendingThreadId = -1;
    const idx = this.rawThreads.findIndex((t: ThreadDto): boolean => t.threadId === target);
    if (idx >= 0) {
      this.openThread(idx);
    } else {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'pending thread %{public}d not in current list', target);
    }
  }

  /**
   * 新邮件通知（**按会话折叠**，H5 / 相关改进）：尊重 总开关 / 免打扰 / 静音账户 /
   * 锁屏隐藏；只在同步报告 pulledNew>0 时调用。
   */
  private async notifyNewMail(count: number): Promise<void> {
    const s = this.notifySettings;
    if (!s.newMailEnabled) {
      return;
    }
    if (NotifyPrefs.isInDnd(s, new Date())) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'dnd active, skip new-mail notification');
      return;
    }
    const newest: ThreadDto | null = this.rawThreads.length > 0 ? this.rawThreads[0] : null;
    let accIdx = -1;
    if (newest !== null) {
      accIdx = this.accounts.findIndex((a: AccountDto): boolean => a.id === newest.accountId);
    }
    if (accIdx >= 0 && s.mutedAccounts.indexOf(this.accounts[accIdx].id) >= 0) {
      return; // 该账户已静音
    }
    const label = accIdx >= 0 ? this.accountLabel(this.accounts[accIdx].id) : '';
    const subject = newest !== null
      ? (newest.subject ?? this.resStr($r('app.string.read_no_subject')))
      : this.resStr($r('app.string.read_no_subject'));
    const threadId = newest !== null ? newest.threadId : -1;
    const title = this.resStr($r('app.string.notify_new_mail_title_fmt'), `${count}`);
    await Notifier.publishNewMail(threadId, label, subject, s.lockScreenHide, title,
      this.resStr($r('app.string.notify_new_mail_hidden')));
  }


  // ─────────────────────────────────────────────────────────────
  // 启动 / 账户
  // ─────────────────────────────────────────────────────────────

  private async bootstrap(): Promise<void> {
    if (this.bootBusy) {
      return;
    }
    this.bootBusy = true;
    this.bootError = '';
    try {
      if (!JmailRepository.isInitialized()) {
        const dataDir = AppStorage.get<string>('jmailDataDir') ?? '';
        // H1 / 相关改进：主密码由 CredentialVault 提供（Asset Store 优先，
        // Preferences 显式降级并留痕）→ core 走 PortableStore + secrets.enc 持久库，
        // 冷启不再丢数据（EntryAbility 已并发发起同一次 ensure，单飞只跑一次）。
        const hostCtx = this.getUIContext().getHostContext();
        let pw: string | undefined = undefined;
        if (hostCtx !== undefined) {
          const v = await CredentialVault.ensure(hostCtx);
          pw = v === '' ? undefined : v;
          AppStorage.setOrCreate('jmailCredentialKind', CredentialVault.kindLabel());
        }
        await JmailRepository.init(dataDir, pw);
      }
      // 匿名统计延迟 init 一行接线（相关改进）：首启未同意隐私时 EntryAbility 不 init
      // （提前 return），同意后由本 bootstrap 补调 onCoreReady——保证「未同意隐私前不 init 上报」。
      const statsCtx = this.getUIContext().getHostContext();
      if (statsCtx !== undefined) {
        StatsReport.onCoreReady(statsCtx);
      }
      await this.loadAccounts();
      // 账户上限 + VIP 三态（启动取一次；激活/解除后由 VipPane.onVipChanged 再刷新一次）
      await this.loadVipAndLimit();
      // ── S11 §11.5④：撤销清单同步（鸿蒙无更新检查钩子 → 启动一次；失败/404/超时
      // 静默保留旧表，绝不阻塞启动、绝不把已激活用户判无效）。
      JmailRepository.syncRevokeManifest().then(() => this.loadVipAndLimit());
      // H4 ② 冷启恢复实时通道（账户列表就绪后补一次 IDLE；失败降级 60s 轮询）
      await this.restoreRealtime();
    } catch (e) {
      // 启动失败原文上浮 + 错误卡（开发阶段：旧实现只赋值 bootError 从不渲染）
      this.bootError = (e as Error).message;
      this.syncState = 'failed';
      this.syncText = this.bootError;
    }
    this.bootBusy = false;
  }

  /**
   * H4 ②（相关改进）冷启恢复实时通道：
   * 账户列表就绪后，若「实时收信」仍开着且前台长时任务可用，则逐账户补一次 startIdle；
   * startIdle 内部失败自动降级 60s 轮询（语义同 runSync，不改变既有降级口径）。
   * 只在页面实例首次 bootstrap 后执行一次（切账户/刷新不重复挂 IDLE）。
   */
  private async restoreRealtime(): Promise<void> {
    if (this.realtimeRestored) {
      return;
    }
    if (!this.notifySettings.realtimeEnabled || this.accounts.length === 0 || this.offline) {
      return;
    }
    const hostCtx = this.getUIContext().getHostContext();
    if (hostCtx === undefined) {
      return;
    }
    const abilityCtx = hostCtx as common.UIAbilityContext;
    this.realtimeRestored = true;
    // 周期兜底任务在位（设置页关闭时 cancelPeriodic 已摘除；同 workId 重复注册幂等）
    await BackgroundSync.schedulePeriodic(this.notifySettings.syncIntervalMin);
    const longTask = await BackgroundSync.startLongTask(abilityCtx);
    if (!longTask) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG,
        'restoreRealtime: long task unavailable, skip idle restore');
      return;
    }
    for (const a of this.accounts) {
      const mode = await JmailRepository.startIdle(a.id, (ev: SyncEventDto): void => {
        this.syncText = ev.kind;
      });
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'restore idle mode=%{public}s account=%{public}d',
        mode, a.id);
    }
  }

  private async loadAccounts(): Promise<void> {
    const rawAccounts = await JmailRepository.listAccounts();
    // 账号拖拽排序持久化：已保存顺序优先、新账号追加末尾、已删除账号 id 剔除并写回清理结果
    const actualIds: number[] = [];
    for (let i = 0; i < rawAccounts.length; i++) {
      actualIds.push(rawAccounts[i].id);
    }
    let accountOrder: number[] = actualIds;
    const orderCtx = this.getUIContext().getHostContext();
    if (orderCtx !== undefined) {
      accountOrder = await AccountOrderPrefs.resolveOrder(orderCtx, actualIds);
    }
    this.accounts = orderAccounts(rawAccounts, accountOrder);
    // 当前账户已失效（删除/恢复换库）：回聚合态并作废在途/旧文件夹，避免把旧账户 folders 混入新上下文
    if (this.currentAccountId >= 0 &&
      !this.accounts.some((a: AccountDto): boolean => a.id === this.currentAccountId)) {
      this.currentAccountId = -1;
      this.currentFolderId = -1;
      this.folderLoadSeq = this.folderLoadSeq + 1;
      this.folders = [];
      this.foldersOwnerId = -1;
      this.foldersError = '';
      // 当前账户已删：路由/高亮回聚合态（聚合禁用时下方分支会再路由到首账户）
      this.activeDest = 'aggregate';
      this.listTitle = $r('app.string.top_bar_title_inbox');
    }
    // 账户列表变化（删除/恢复换库）：移除已删账户的 folders 分组；新增账户稍后由按账户加载补齐
    this.pruneFoldersByAccount();
    // 相关改进：聚合显示开关回读；独立模式下不在聚合态常驻——路由到第一账户。
    const ctx = this.getUIContext().getHostContext();
    if (ctx !== undefined) {
      this.aggregateEnabled = await MailDisplayPrefs.getAggregate(ctx);
      this.threadGroupOn = await MailDisplayPrefs.getThreadGroup(ctx);
      if (!this.aggregateEnabled && this.activeDest === 'aggregate' && this.accounts.length > 0) {
        await this.selectAccount(this.accounts[0].id);
        this.activeDest = `account:${this.accounts[0].id}`;
        this.listTitle = this.accountLabel(this.accounts[0].id);
        // selectAccount 已加载首账户；补齐其余账户的 folders 分组（抽屉多账户展开）
        await this.loadAllAccountFolders(this.accounts[0].id);
        return;
      }
    }
    if (this.accounts.length > 0) {
      // 聚合态（-1）预取首账户文件夹供抽屉树显示；单账户态刷新当前账户文件夹
      const folderOwner = this.currentAccountId >= 0 ? this.currentAccountId : this.accounts[0].id;
      // 首账户/当前账户发生变化：先清掉旧 owner 的 folders，避免异步加载期间混入其他账户
      if (this.foldersOwnerId !== -1 && this.foldersOwnerId !== folderOwner) {
        this.folders = [];
        this.foldersOwnerId = -1;
        this.foldersError = '';
      }
      await this.loadFoldersOf(folderOwner);
      // 抽屉按账户展示：加载其余每个账户的 folders（串行，避开与 owner 加载重复）
      await this.loadAllAccountFolders(folderOwner);
      await this.loadThreads(true);
    } else {
      this.folderLoadSeq = this.folderLoadSeq + 1;
      this.clearReading();
      this.rawThreads = [];
      this.ds.setAll([]);
      this.rowCount = 0;
      this.folders = [];
      this.foldersByAccount = [];
      this.foldersOwnerId = -1;
      this.foldersError = '';
      this.emptyKind = 'noAccount';
    }
  }

  /**
   * 账户上限 + VIP 三态（方案 §9.4 鸿蒙 P4③/T5）。
   *
   * `effectiveAccountLimit` 语义：**-1 = 不限**（VIP 已激活），`>= 0` = 免费档上限。
   * 两个调用点：① bootstrap 启动一次 ② VipPane 激活/解除成功回调（onVipChanged）一次。
   * 读失败不阻断启动：repository 内部回退免费档上限（再失败 -1），本条不抛。
   */
  private async loadVipAndLimit(): Promise<void> {
    this.accountLimit = await JmailRepository.effectiveAccountLimit();
    const st: LicenseVerifyDto = await JmailRepository.proStatus();
    this.vipState = vipStateOf(st);
    this.vipEmail = st.email !== null ? st.email : '';
  }

  /**
   * 添加账户门禁（T5）：已达上限 → 说明原因并停；`-1`（不限）→ 直接进向导。
   *
   * 三个入口（抽屉 /作业列表 FAB 与空态 / 账户管理页按钮）全部走这里，
   * 保证判据只有一处（避免"某个入口没接"的半吊子状态）。
   */
  private openWizard(): void {
    if (atAccountLimit(this.accountLimit, this.accounts.length)) {
      // accounts_limit_reached_fmt 已含「激活 VIP 可解除」，不再另编文案
      toast(this.resStr($r('app.string.accounts_limit_reached_fmt'), `${this.accountLimit}`));
      return;
    }
    this.navStack.pushPathByName('wizard', '');
  }

  /** 设置页 VIP 行摘要（成品文案：已激活（邮箱）/ 已过期 / 未激活）。 */
  private vipSummaryText(): string {
    if (this.vipState === VIP_STATE_ACTIVE) {
      return this.vipEmail !== ''
        ? this.resStr($r('app.string.vip_summary_active_fmt'), this.vipEmail)
        : this.resStr($r('app.string.vip_state_active'));
    }
    if (this.vipState === VIP_STATE_EXPIRED) {
      return this.resStr($r('app.string.vip_state_expired'));
    }
    if (this.vipState === VIP_STATE_REVOKED) {
      return this.resStr($r('app.string.vip_state_revoked'));
    }
    return this.resStr($r('app.string.vip_state_none'));
  }

  private async selectAccount(accountId: number): Promise<void> {
    this.clearReading();
    this.currentAccountId = accountId;
    this.currentFolderId = -1;
    await this.loadFoldersOf(accountId);
    await this.loadThreads(true);
  }

  /**
   * 抽屉账户行点击：选中该账户并加载其 folders/会话，但保持抽屉打开（便于连续切换/展开多账户）。
   * 不调用 navigateDrawer，避免触发其末尾的 drawerOpen=false；activeDest/listTitle 与 selectAccount 同步。
   */
  private selectAccountKeepDrawerOpen(accountId: number): void {
    if (!this.hasAccount(accountId)) {
      return;
    }
    this.activeDest = `account:${accountId}`;
    this.listTitle = this.accountLabel(accountId);
    this.selectAccount(accountId);
  }

  /**
   * 抽屉账号拖拽排序提交：只重排 accounts（不重载 folders、不动 currentAccountId/currentFolderId，
   * 抽屉展开态按 accountId 存于组件内因而随账号保留），并把新顺序写入本地偏好。
   */
  private onAccountsReordered(orderedIds: number[], movedAccountId: number): void {
    if (this.accounts.length <= 1) {
      return;
    }
    const currentIds: number[] = [];
    for (let i = 0; i < this.accounts.length; i++) {
      currentIds.push(this.accounts[i].id);
    }
    const merged = mergeAccountOrder(orderedIds, currentIds);
    if (sameAccountOrder(currentIds, merged)) {
      return;
    }
    this.accounts = orderAccounts(this.accounts, merged);
    this.persistAccountOrder(merged);
    const pos = merged.indexOf(movedAccountId);
    if (pos >= 0) {
      toast(this.resStr($r('app.string.drawer_account_moved_fmt'), `${pos + 1}`));
    }
  }

  /** 保存 accountId 顺序（Preferences fail-silent，写失败不阻断 UI）。 */
  private persistAccountOrder(order: number[]): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    AccountOrderPrefs.saveOrder(ctx, order);
  }

  /**
   * 向导新增账户完成：刷新账户列表 → 用向导返回的 accountId 选中新账户并加载其 folders/会话。
   * 旧流程只 loadAccounts()：聚合态/原账户下仍显示首账户/原账户，新账户文件夹不会立即出现。
   */
  private async onAccountAdded(accountId: number): Promise<void> {
    if (accountId >= 0) {
      invalidateFolders(accountId); // 新增账户：清除可能残留的旧 folder 缓存
    }
    await this.loadAccounts();
    if (accountId < 0 || !this.accounts.some((a: AccountDto): boolean => a.id === accountId)) {
      return;
    }
    this.activeDest = `account:${accountId}`;
    this.listTitle = this.accountLabel(accountId);
    await this.selectAccount(accountId);
  }

  private async loadFoldersOf(accountId: number): Promise<void> {
    const seq = this.folderLoadSeq + 1;
    this.folderLoadSeq = seq;
    const accountSeq = this.nextFolderAccountSeq(accountId);
    // 目标账户变化：先清旧 owner 列表，避免异步返回前把上一账户 folders 当成本账户
    if (this.foldersOwnerId !== accountId) {
      this.folders = [];
      this.foldersOwnerId = -1;
    }
    this.foldersError = '';
    try {
      const rows = await JmailRepository.listFolders(accountId);
      if (!this.folderRequestCurrent(seq, accountId)) {
        // 当前/首账户上下文已切换：不覆盖兼容 folders；本账户仍有效且无更新请求时更新其抽屉分组
        if (this.folderAccountRequestCurrent(accountSeq, accountId)) {
          this.setFoldersOfAccount(accountId, rows, '');
        }
        return; // 过期返回：账户已切换/有新请求 → 丢弃
      }
      if (!this.folderAccountRequestCurrent(accountSeq, accountId)) {
        return; // 同账户已有更新请求 → 不覆盖 compat folders（分组由更新请求写入）
      }
      this.folders = rows;
      this.foldersOwnerId = accountId;
      this.foldersError = '';
      this.setFoldersOfAccount(accountId, rows, '');
    } catch (e) {
      const msg = this.folderErrorMessage(e as Error);
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'loadFoldersOf failed account=%{public}d: %{public}s',
        accountId, msg);
      if (!this.folderRequestCurrent(seq, accountId)) {
        // 过期请求的失败不污染当前账户；仅本账户分组仍为最新时保留该账户错误
        if (this.folderAccountRequestCurrent(accountSeq, accountId)) {
          this.setFoldersOfAccount(accountId, [], msg);
        }
        return;
      }
      if (!this.folderAccountRequestCurrent(accountSeq, accountId)) {
        return;
      }
      // 文件夹错误与线程状态分离：失败清空列表但错误保存在 foldersError（loadThreads 成功不清除）
      this.folders = [];
      this.foldersOwnerId = accountId;
      this.foldersError = msg;
      this.syncState = 'failed';
      this.syncText = msg;
      this.setFoldersOfAccount(accountId, [], msg);
    }
  }

  /** 当前请求是否仍最新且目标账户仍有效（聚合态只接受首账户预取）。 */
  private folderRequestCurrent(seq: number, accountId: number): boolean {
    const firstId = this.accounts.length > 0 ? this.accounts[0].id : -1;
    return isFolderLoadCurrent(seq, this.folderLoadSeq, accountId, this.currentAccountId, firstId);
  }

  /** 文件夹错误摘要（只取单行截断文本；hilog 仅记 accountId + 摘要）。 */
  private folderErrorMessage(e: Error): string {
    const raw = e !== null && e !== undefined && typeof e.message === 'string'
      ? e.message : 'listFolders failed';
    return folderErrorSummary(raw);
  }

  /** 按账户 folder 请求序号递增并返回新值。 */
  private nextFolderAccountSeq(accountId: number): number {
    const next = (this.folderAccountSeq.get(accountId) ?? 0) + 1;
    this.folderAccountSeq.set(accountId, next);
    return next;
  }

  /** 按账户请求是否仍最新且账户仍存在（抽屉 foldersByAccount 分组的过期丢弃判据）。 */
  private folderAccountRequestCurrent(seq: number, accountId: number): boolean {
    if (!this.hasAccount(accountId)) {
      return false;
    }
    return (this.folderAccountSeq.get(accountId) ?? 0) === seq;
  }

  private hasAccount(accountId: number): boolean {
    return this.accounts.some((a: AccountDto): boolean => a.id === accountId);
  }

  /** 兼容 folders 列表归属账户（单账户 = 当前账户；聚合态 = 首账户预取）。 */
  private isFolderOwnerAccount(accountId: number): boolean {
    if (this.currentAccountId >= 0) {
      return this.currentAccountId === accountId;
    }
    return this.accounts.length > 0 && this.accounts[0].id === accountId;
  }

  /** 写入/替换某账户的 folders 分组（新数组触发 UI 刷新；不影响其他账户分组）。 */
  private setFoldersOfAccount(accountId: number, folders: FolderDto[], error: string): void {
    const next: AccountFolders[] = [];
    let replaced = false;
    for (let i = 0; i < this.foldersByAccount.length; i++) {
      const section = this.foldersByAccount[i];
      if (section.accountId === accountId) {
        next.push({ accountId: accountId, folders: folders, error: error });
        replaced = true;
      } else {
        next.push(section);
      }
    }
    if (!replaced) {
      next.push({ accountId: accountId, folders: folders, error: error });
    }
    this.foldersByAccount = next;
  }

  /** 移除已不在账户列表中的 folders 分组（账户删除/恢复换库后不残留）。 */
  private pruneFoldersByAccount(): void {
    const kept: AccountFolders[] = [];
    for (let i = 0; i < this.foldersByAccount.length; i++) {
      const section = this.foldersByAccount[i];
      if (this.hasAccount(section.accountId)) {
        kept.push(section);
      }
    }
    if (kept.length !== this.foldersByAccount.length) {
      this.foldersByAccount = kept;
    }
  }

  /**
   * 加载单个非 owner 账户的 folders 分组（抽屉多账户展示用）。
   * 与 loadFoldersOf 共用 folderAccountSeq：同账户后发请求胜出；
   * 失败只写该账户 error（不清空其他账户，也不动当前 compat 状态）。
   */
  private async loadFoldersOfAccount(accountId: number): Promise<void> {
    const accountSeq = this.nextFolderAccountSeq(accountId);
    try {
      const rows = await JmailRepository.listFolders(accountId);
      if (!this.folderAccountRequestCurrent(accountSeq, accountId)) {
        return; // 过期返回：同账户有更新请求或账户已删除 → 丢弃
      }
      this.setFoldersOfAccount(accountId, rows, '');
    } catch (e) {
      const msg = this.folderErrorMessage(e as Error);
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'loadFoldersOfAccount failed account=%{public}d: %{public}s',
        accountId, msg);
      if (!this.folderAccountRequestCurrent(accountSeq, accountId)) {
        return; // 过期请求的失败同样丢弃
      }
      // 错误按账户保存：Drawer 在该账户行下展示，不清空其他账户 folders
      this.setFoldersOfAccount(accountId, [], msg);
    }
  }

  /**
   * 为所有账户加载 folders（串行，最后再发下一个；N 个账户不会并发打 DB）。
   * skipAccountId：调用方已用 loadFoldersOf 加载过的 owner 账户，避免重复读取。
   */
  private async loadAllAccountFolders(skipAccountId: number = -1): Promise<void> {
    this.pruneFoldersByAccount();
    const ids: number[] = [];
    for (let i = 0; i < this.accounts.length; i++) {
      ids.push(this.accounts[i].id);
    }
    for (let i = 0; i < ids.length; i++) {
      const accountId = ids[i];
      if (accountId === skipAccountId) {
        continue;
      }
      if (!this.hasAccount(accountId)) {
        continue; // 加载期间账户被删除 → 跳过
      }
      if (this.isFolderOwnerAccount(accountId)) {
        await this.loadFoldersOf(accountId);
      } else {
        await this.loadFoldersOfAccount(accountId);
      }
    }
  }

  /** 抽屉打开时刷新按账户 folders（串行；错误写回对应账户分组）。 */
  private refreshDrawerFolders(): void {
    if (this.accounts.length === 0) {
      return;
    }
    this.loadAllAccountFolders();
  }

  // ─────────────────────────────────────────────────────────────
  // 列表（分页 / 聚合 / 刷新）
  // ─────────────────────────────────────────────────────────────

  private emptyKindOf(): string {
    if (this.accounts.length === 0) {
      return 'noAccount';
    }
    if (this.offline && this.rawThreads.length === 0) {
      return 'offline';
    }
    return 'folder';
  }

  /** 聚合态：合并所有账户（各账户全部文件夹）结果，按时序倒序归并后切片分页。
   *  相关改进：threadGroupOn=false 时走逐封平铺（listThreadsFlat）口径。 */
  private async loadAggregate(offset: number, limit: number): Promise<ThreadDto[]> {
    const need = offset + limit;
    const merged: ThreadDto[] = [];
    for (const a of this.accounts) {
      const rows = this.threadGroupOn
        ? await JmailRepository.listThreads(a.id, null, 0, need)
        : await JmailRepository.listThreadsFlat(a.id, null, 0, need);
      for (const t of rows) {
        merged.push(t);
      }
    }
    merged.sort((x: ThreadDto, y: ThreadDto): number => y.lastAt - x.lastAt);
    return merged.slice(offset, offset + limit);
  }

  /**
   * 加载会话列表。reset=true 重载首屏（setAll），false 追加下一页（appendAll 保留已渲染项）。
   * 离线 + 已有缓存：不打断阅读，刷新动作降级为提示（docs/10 §5.7）。
   */
  private async loadThreads(reset: boolean): Promise<void> {
    if (reset) {
      // 统一口径：文件夹/账户/刷新/同步/批量移动/删除/列表清空 → 先清阅读区（含递增 readSeq 作废在途请求）。
      this.clearReading();
    }
    if (this.bootError !== '') {
      return;
    }
    if (this.offline && reset && this.rawThreads.length > 0) {
      toast(this.resStr($r('app.string.offline_blocked')));
      return;
    }
    const offset = reset ? 0 : this.pageOffset;
    const isAggregate = this.currentAccountId < 0;
    if (!isAggregate && this.accounts.length === 0) {
      this.emptyKind = 'noAccount';
      return;
    }
    const seq = this.loadSeq + 1;
    this.loadSeq = seq;
    if (reset) {
      this.listLoading = true;
    }
    try {
      let rows: ThreadDto[] = [];
      if (isAggregate) {
        rows = await this.loadAggregate(offset, PAGE_SIZE);
      } else {
        // 相关改进：平铺口径（默认）= 每封邮件独立一行；聚合口径 = thread 归并（现行为）
        rows = this.threadGroupOn
          ? await JmailRepository.listThreads(this.currentAccountId,
            this.currentFolderId >= 0 ? this.currentFolderId : null, offset, PAGE_SIZE)
          : await JmailRepository.listThreadsFlat(this.currentAccountId,
            this.currentFolderId >= 0 ? this.currentFolderId : null, offset, PAGE_SIZE);
      }
      if (seq !== this.loadSeq) {
        return; // 期间已发起新的加载（切账户/文件夹/刷新）→ 丢弃过期结果
      }
      const noSubject = this.resStr($r('app.string.read_no_subject'));
      const mapped: ThreadItem[] = rows.map((t: ThreadDto, idx: number): ThreadItem =>
        toThreadItem(t, offset + idx, noSubject, this.accounts));
      if (reset) {
        this.rawThreads = rows;
        this.selectedIndex = -1;
        this.ds.setAll(mapped);
      } else {
        this.rawThreads = this.rawThreads.concat(rows);
        this.ds.appendAll(mapped);
      }
      this.pageOffset = this.rawThreads.length;
      this.rowCount = this.rawThreads.length;
      this.hasMore = rows.length >= PAGE_SIZE;
      if (this.foldersError !== '') {
        // 文件夹加载错误与线程列表状态分离：线程加载成功不得清掉文件夹错误
        this.syncState = 'failed';
        this.syncText = this.foldersError;
      } else {
        this.syncState = 'idle';
        this.syncText = '';
      }
      this.emptyKind = this.emptyKindOf();
      if (reset) {
        // 通知深链：列表刚就绪 → 打开挂起会话（无匹配则仅留痕，不打断主流程）
        this.consumePendingThread();
        // 同步冲突卡片数据（失败不阻断列表）
        this.loadConflicts();
      }
    } catch (e) {
      if (seq !== this.loadSeq) {
        return; // 过期请求的失败也丢弃
      }
      // 失败原文上浮（列表保留既有缓存，不清空）
      this.syncState = 'failed';
      this.syncText = (e as Error).message;
      if (reset && this.rawThreads.length === 0) {
        toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
      }
    } finally {
      if (reset) {
        this.listLoading = false;
      }
    }
  }

  /** 下拉刷新（Refresh 组件回调）。 */
  private async onRefreshList(): Promise<void> {
    this.clearReading();
    this.refreshing = true;
    try {
      // 下拉刷新：先刷新按账户 folders 分组（错误可被随后 loadThreads 上浮），再重载列表
      await this.loadAllAccountFolders();
      await this.loadThreads(true);
    } finally {
      this.refreshing = false;
    }
  }

  /** 触底分页。 */
  private async onReachEnd(): Promise<void> {
    if (this.loadingMore || !this.hasMore) {
      return;
    }
    this.loadingMore = true;
    try {
      await this.loadThreads(false);
    } finally {
      this.loadingMore = false;
    }
  }

  /** 顶栏刷新钮 / 同步：聚合态逐账户同步；单账户同步当前账户。 */
  private async runSync(): Promise<void> {
    if (this.accounts.length === 0) {
      toast(this.resStr($r('app.string.empty_no_account')));
      return;
    }
    if (this.offline) {
      toast(this.resStr($r('app.string.offline_blocked')));
      return;
    }
    if (this.syncState === 'syncing') {
      return;
    }
    this.clearReading();
    this.syncState = 'syncing';
    this.syncText = '';
    const targets: AccountDto[] = this.currentAccountId >= 0
      ? this.accounts.filter((a: AccountDto): boolean => a.id === this.currentAccountId)
      : this.accounts;
    // 长时任务（06 §5.2）：实时收信开启时挂 DATA_TRANSFER 连续任务，供 IDLE 实时通道保活。
    // 注意：不再在 finally 停掉它——realtime 开启时 restoreRealtime 同样常驻（保持现有 realtime 行为）。
    const realtimeOn = this.notifySettings.realtimeEnabled;
    const hostCtx = this.getUIContext().getHostContext();
    const abilityCtx: common.UIAbilityContext | null = hostCtx === undefined
      ? null : hostCtx as common.UIAbilityContext;
    if (realtimeOn && abilityCtx !== null) {
      await BackgroundSync.startLongTask(abilityCtx);
    }
    let pulled = 0;
    try {
      for (const a of targets) {
        // core 互斥：同账号不允许同时 full_sync + IDLE → 同步前先停该账号 IDLE（含降级轮询）
        await JmailRepository.stopIdle(a.id);
        const report = await JmailRepository.syncAccount(a.id, (ev: SyncEventDto): void => {
          this.syncText = `${ev.kind}${ev.folder !== null ? ' · ' + ev.folder : ''}`;
        });
        pulled += report.pulledNew;
        invalidateFolders(a.id); // 同步会写入/更新 folder 行 → 特殊文件夹缓存失效
      }
      this.syncText = `+${pulled}`;
      this.syncState = 'idle';
      // 同步写入/更新 folder 行：按账户重载全部 folders 分组（聚合态同步后抽屉也刷新）
      await this.loadAllAccountFolders();
      await this.loadThreads(true);
      // 新邮件通知（按账户聚合一条；pulledNew>0 才发）
      if (pulled > 0) {
        await this.notifyNewMail(pulled);
      }
    } catch (e) {
      this.syncState = 'failed';
      this.syncText = (e as Error).message;
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
      // LOW 级状态通知（同步失败；成功不发，避免打扰）
      await Notifier.publishSyncState(this.resStr($r('app.string.notify_sync_failed_title')),
        (e as Error).message);
    } finally {
      // 同步可能部分落库（失败路径也会）→ 目标账户文件夹缓存统一失效
      for (const a of targets) {
        invalidateFolders(a.id);
      }
      // 同步完成后按原偏好恢复 IDLE（startIdle 内部失败自动降级 60s 轮询，语义同 restoreRealtime）
      if (realtimeOn) {
        for (const a of targets) {
          const mode = await JmailRepository.startIdle(a.id, (ev: SyncEventDto): void => {
            this.syncText = ev.kind;
          });
          hilog.info(HILOG_DOMAIN, HILOG_TAG, 'idle restore mode=%{public}s account=%{public}d', mode, a.id);
        }
      }
    }
  }

  // ─────────────────────────────────────────────────────────────
  // 阅读
  // ─────────────────────────────────────────────────────────────

  private currentThread(): ThreadDto | null {
    if (this.selectedIndex < 0 || this.selectedIndex >= this.rawThreads.length) {
      return null;
    }
    return this.rawThreads[this.selectedIndex];
  }

  private clearSeenTimer(): void {
    if (this.seenTimer >= 0) {
      clearTimeout(this.seenTimer);
      this.seenTimer = -1;
    }
  }

  /**
   * 统一清空阅读区状态（切文件夹/账户、刷新、同步、批量移动/删除、列表清空共用）。
   * readSeq 递增使在途 openThreadDto / ensureBodies 的晚到结果作废；不触碰多选（selecting/checkedIdx）。
   */
  private clearReading(): void {
    this.readSeq = this.readSeq + 1;
    this.readThreadId = -1;
    this.readAccountId = -1;
    this.selectedIndex = -1;
    this.readMessages = [];
    this.readSubject = '';
    this.readCount = 0;
    this.readLoading = false;
    this.readBodyError = '';
    this.extraSheetVisible = false;
    this.imagesAllowed = false;
    this.threadLabelIds = [];
    this.clearSeenTimer();
  }

  private clearUndoTimer(): void {
    if (this.undoTimer >= 0) {
      clearTimeout(this.undoTimer);
      this.undoTimer = -1;
    }
  }

  /** 打开会话：真数据 + 按需补正文 + 延迟 1s 置已读（期间快速返回不置位）。 */
  private async openThread(idx: number): Promise<void> {
    if (idx < 0 || idx >= this.rawThreads.length) {
      return;
    }
    await this.openThreadDto(this.rawThreads[idx], idx);
  }

  /** 相关改进：按行打开（搜索结果行可能不在当前 rawThreads——平铺行按 mid 命中；
   *  命中即原位打开，未命中临时追加一行后打开（下次列表重载自然收敛）。 */
  private async openThreadDto(t: ThreadDto, knownIdx: number = -1): Promise<void> {
    let idx = knownIdx;
    if (idx < 0 || idx >= this.rawThreads.length || this.rawThreads[idx].threadId !== t.threadId) {
      idx = this.rawThreads.findIndex((x: ThreadDto): boolean => x.threadId === t.threadId);
    }
    if (idx < 0 || idx >= this.rawThreads.length) {
      this.rawThreads = this.rawThreads.concat([t]);
      idx = this.rawThreads.length - 1;
    }
    const row = this.rawThreads[idx];
    // 新选择：先作废旧阅读请求并清旧正文，避免异步加载期间/晚到结果把旧会话显示在新选中行下。
    this.clearReading();
    const seq = this.readSeq;
    this.readThreadId = row.threadId;
    this.readAccountId = row.accountId;
    this.selectedIndex = idx;
    this.readSubject = row.subject ?? this.resStr($r('app.string.read_no_subject'));
    this.readCount = row.messageCount;
    this.readBodyError = '';
    // H5：打开会话即撤掉该会话的新邮件通知（id 按 threadId，与 publishNewMail 同源）
    Notifier.cancelNewMail(row.threadId).catch((err: Error) => {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'cancelNewMail failed: %{public}s', err.message);
    });
    // 会话级「显示图片」记忆：同一会话再次打开沿用上次选择，换会话回到默认全拦
    this.imagesAllowed = this.allowedImageThreads.has(row.threadId);
    this.clearSeenTimer();
    this.readLoading = true;
    try {
      let loaded: MessageDto[];
      if (this.threadGroupOn) {
        loaded = await JmailRepository.listThreadMessages(row.threadId, 0, 20);
      } else {
        // 相关改进 平铺口径：行身份 = message.id（threadId 槽位）→ 单封阅读
        const single = await JmailRepository.getMessage(row.threadId);
        loaded = [single];
      }
      if (seq !== this.readSeq || this.readThreadId !== row.threadId ||
        this.readAccountId !== row.accountId) {
        return; // 晚到结果：期间已切换文件夹/账户/选择或清空阅读区 → 丢弃
      }
      this.readMessages = loaded;
      if (this.readMessages.length > 0) {
        this.readCount = this.readMessages.length;
      }
    } catch (e) {
      if (seq !== this.readSeq || this.readThreadId !== row.threadId ||
        this.readAccountId !== row.accountId) {
        return; // 过期请求的失败也丢弃
      }
      this.readMessages = [];
      this.syncState = 'failed';
      this.syncText = (e as Error).message;
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
    if (seq !== this.readSeq || this.readThreadId !== row.threadId ||
      this.readAccountId !== row.accountId) {
      return;
    }
    await this.ensureBodies();
    if (seq !== this.readSeq || this.readThreadId !== row.threadId ||
      this.readAccountId !== row.accountId) {
      return; // 补正文期间已切换/清空：不写 loading/已读定时器/推栈
    }
    this.readLoading = false;
    const threadId = row.threadId;
    this.seenTimer = setTimeout(() => {
      this.seenTimer = -1;
      const cur = this.currentThread();
      if (cur === null || cur.threadId !== threadId) {
        return; // 期间已切换/返回：不置位
      }
      this.markThreadSeen(threadId);
    }, SEEN_DELAY_MS);
    if (this.bp === 'sm') {
      this.navStack.pushPathByName('read', '');
    }
  }

  /**
   * 按需补正文（开发阶段 项 3）：fetchState=header_only 的邮件逐封 getMessageBody 补拉并落库，
   * 原地替换列表项（不再显示空白正文）。失败记原文，阅读页给「重试」。
   */
  private async ensureBodies(): Promise<void> {
    if (this.readMessages.length === 0) {
      return;
    }
    // 发起时快照：补正文可能跨多次 await，期间切换会话/文件夹/账户或清空 → 整批丢弃。
    const seq = this.readSeq;
    const threadId = this.readThreadId;
    const accountId = this.readAccountId;
    const source: MessageDto[] = this.readMessages.slice();
    const fixed: MessageDto[] = [];
    let failed = 0;
    let lastErr = '';
    for (const m of source) {
      if (m.fetchState !== 'header_only') {
        fixed.push(m);
        continue;
      }
      try {
        const full = await JmailRepository.getMessageBody(m.id);
        fixed.push(full !== null ? full : m);
      } catch (e) {
        failed++;
        lastErr = (e as Error).message;
        fixed.push(m);
      }
      if (seq !== this.readSeq || this.readThreadId !== threadId ||
        this.readAccountId !== accountId) {
        return; // 晚到补正文：当前阅读已变化 → 丢弃
      }
    }
    if (seq !== this.readSeq || this.readThreadId !== threadId ||
      this.readAccountId !== accountId) {
      return;
    }
    this.readMessages = fixed;
    if (failed > 0) {
      this.readBodyError = lastErr;
    } else {
      this.readBodyError = '';
    }
  }

  /** 正文补拉失败重试。 */
  private async retryBodies(): Promise<void> {
    const seq = this.readSeq;
    this.readLoading = true;
    this.readBodyError = '';
    await this.ensureBodies();
    if (seq === this.readSeq) {
      this.readLoading = false;
    }
  }

  /**
   * 附件点按 → 真下载（开发阶段）：core getAttachment 取 base64 → 系统保存器选位置 → 落盘，
   * 完成后给出路径与大小；失败原文上浮。与撰写页附件共用 FilePickers（同 10MB 上限口径）。
   * H3 / 相关改进：落盘成功后交系统「打开方式」打开（用户取消保存则跳过）。
   */
  private async onAttachmentTap(m: MessageDto, a: AttachmentDto): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    try {
      const payload = await JmailRepository.getAttachment(m.id, a.id);
      const name = payload.name !== '' ? payload.name : a.filename;
      const path = await saveBytesAs(ctx as common.UIAbilityContext, name, payload.base64);
      if (path === '') {
        return; // 用户取消保存：不打扰
      }
      toast(this.resStr($r('app.string.attachment_saved_fmt'), path, formatBytes(payload.size)));
      // 系统打开（ACTION_VIEW 语义）：能力缺失/无匹配应用 → 原文 toast 上浮
      try {
        await openSavedFile(ctx as common.UIAbilityContext, path);
      } catch (e) {
        toast(this.resStr($r('app.string.attachment_open_failed_fmt'), (e as Error).message));
      }
    } catch (e) {
      toast(this.resStr($r('app.string.attachment_save_failed_fmt'), (e as Error).message));
    }
  }

  /** 「显示图片」开关（会话内记忆）。 */
  private toggleImages(): void {
    const t = this.currentThread();
    if (t === null) {
      return;
    }
    this.imagesAllowed = !this.imagesAllowed;
    if (this.imagesAllowed) {
      this.allowedImageThreads.add(t.threadId);
    } else {
      this.allowedImageThreads.delete(t.threadId);
    }
  }

  // ─────────────────────────────────────────────────────────────
  // 标签 / 稍后处理（阅读页「更多」半模态）
  // ─────────────────────────────────────────────────────────────

  private async openExtras(): Promise<void> {
    const t = this.currentThread();
    if (t === null) {
      toast(this.resStr($r('app.string.read_pane_empty')));
      return;
    }
    this.extraSheetVisible = true;
    this.labelsBusy = true;
    try {
      this.labelList = await JmailRepository.listLabels(t.accountId);
      const last = this.readMessages.length > 0 ? this.readMessages[this.readMessages.length - 1] : null;
      this.threadLabelIds = last !== null ? await JmailRepository.messageLabels(last.id) : [];
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
    this.labelsBusy = false;
  }

  /** 标签勾选：整会话（所有消息）覆写同一套标签集。 */
  private async toggleLabel(label: LabelDto): Promise<void> {
    const pos = this.threadLabelIds.indexOf(label.id);
    const next: number[] = this.threadLabelIds.slice(0);
    if (pos >= 0) {
      next.splice(pos, 1);
    } else {
      next.push(label.id);
    }
    this.labelsBusy = true;
    try {
      for (const m of this.readMessages) {
        await JmailRepository.setMessageLabels(m.id, next);
      }
      this.threadLabelIds = next;
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
    this.labelsBusy = false;
  }

  /** 稍后处理（1 小时 / 明天 09:00 / 下周）。 */
  private async snooze(option: string): Promise<void> {
    const t = this.currentThread();
    if (t === null) {
      return;
    }
    const now = new Date();
    let until = now.getTime() + 60 * 60 * 1000;
    if (option === 'tomorrow') {
      const tm = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 9, 0, 0, 0);
      until = tm.getTime();
    } else if (option === 'week') {
      until = now.getTime() + 7 * 24 * 60 * 60 * 1000;
    }
    this.extraSheetVisible = false;
    try {
      await JmailRepository.snoozeThread(t.threadId, until);
      toast(this.resStr($r('app.string.snooze_done_fmt'), formatMailTime(until)));
      await this.afterMove();
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  // ─────────────────────────────────────────────────────────────
  // 同步冲突（列表顶部卡片）
  // ─────────────────────────────────────────────────────────────

  private async loadConflicts(): Promise<void> {
    try {
      this.conflicts = await JmailRepository.listConflicts(0, 20);
    } catch (e) {
      // 冲突查询失败不阻断列表（留痕即可）
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'listConflicts failed: %{public}s', (e as Error).message);
    }
  }

  /** 冲突裁决：keepLocal 决定保留本地还是采用远端。 */
  private async resolveFirstConflict(keepLocal: boolean): Promise<void> {
    if (this.conflicts.length === 0) {
      return;
    }
    const opId = this.conflicts[0].opId;
    try {
      await JmailRepository.resolveConflict(opId, keepLocal);
      toast(this.resStr($r('app.string.conflict_resolved')));
      await this.loadConflicts();
      await this.loadThreads(true);
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  /** 置已读（核心真值）+ 本地行即时反映（避免为一行标志整表重载丢滚动位置）。
   *  相关改进：平铺口径下 threadId 槽位 = message.id，仅置该封已读。 */
  private async markThreadSeen(threadId: number): Promise<void> {
    try {
      await setThreadSeen(threadId, true, this.threadGroupOn ? undefined : threadId);
      const idx = this.rawThreads.findIndex((x: ThreadDto): boolean => x.threadId === threadId);
      if (idx >= 0) {
        const item = this.ds.getData(idx);
        this.ds.updateAt(idx, item.withFlags(false, 0, item.starred));
        this.rawThreads[idx].unreadCount = 0;
      }
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  /** 参与者首字母堆叠（线程条，docs/10 §5.3）。 */
  private participantInitials(): string[] {
    const out: string[] = [];
    for (const m of this.readMessages) {
      const s = m.fromText.trim().charAt(0).toUpperCase();
      if (s !== '' && out.indexOf(s) < 0) {
        out.push(s);
      }
      if (out.length >= PARTICIPANT_MAX) {
        break;
      }
    }
    return out;
  }

  // ─────────────────────────────────────────────────────────────
  // 动作：菜单 / 归档 / 删除 / 移动 / 批量 / 撤销
  // ─────────────────────────────────────────────────────────────

  /** 列表 ⋯ 菜单动作分发（6 项全部真实调用；无选中时明确提示而非静默）。 */
  private async onMenuAction(action: string): Promise<void> {
    const t = this.currentThread();
    if (t === null) {
      toast(this.resStr($r('app.string.read_pane_empty')));
      return;
    }
    try {
      // 相关改进：平铺口径（默认）下 threadId 槽位 = message.id → 动作只作用该封
      const onlyMid = this.threadGroupOn ? undefined : t.threadId;
      if (action === 'markRead') {
        await setThreadSeen(t.threadId, true, onlyMid);
        this.markThreadReadLocal(t.threadId, true);
      } else if (action === 'markUnread') {
        await setThreadSeen(t.threadId, false, onlyMid);
        this.markThreadReadLocal(t.threadId, false);
      } else if (action === 'star') {
        const item = this.ds.getData(this.selectedIndex);
        const next = !item.starred;
        await setThreadStarred(t.threadId, next, onlyMid);
        this.ds.updateAt(this.selectedIndex, item.withFlags(item.unread, item.unreadCount, next));
        toast(this.resStr(next ? $r('app.string.menu_star') : $r('app.string.menu_unstar')));
      } else if (action === 'archive') {
        await this.moveThreadToUse(t, SpecialUse.ARCHIVE);
      } else if (action === 'delete') {
        await this.moveThreadToUse(t, SpecialUse.TRASH);
      } else if (action === 'move') {
        await this.openMoveSheet();
      }
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  private markThreadReadLocal(threadId: number, seen: boolean): void {
    const idx = this.rawThreads.findIndex((x: ThreadDto): boolean => x.threadId === threadId);
    if (idx < 0) {
      return;
    }
    const item = this.ds.getData(idx);
    this.ds.updateAt(idx, item.withFlags(!seen, seen ? 0 : item.unreadCount, item.starred));
  }

  /** 把会话搬到特殊用途文件夹（archive/trash）；成功后给 5s 撤销条并重载列表。 */
  private async moveThreadToUse(t: ThreadDto, use: string): Promise<void> {
    const folder = await resolveSpecialFolder(t.accountId, use);
    if (folder === null) {
      toast(this.resStr(use === SpecialUse.ARCHIVE
        ? $r('app.string.error_no_archive') : $r('app.string.error_no_trash')));
      return;
    }
    const refs = await moveThreadTo(t.threadId, folder.id, this.threadGroupOn ? undefined : t.threadId);
    this.showUndo(use === SpecialUse.ARCHIVE
      ? $r('app.string.read_action_done_archive') : $r('app.string.read_action_done_delete'), refs);
    await this.afterMove();
  }

  /** 移动后的收尾：清阅读态 + 重载首屏（compact 且栈顶是阅读页时回列表）。 */
  private async afterMove(): Promise<void> {
    this.clearReading();
    if (this.bp === 'sm') {
      const names = this.navStack.getAllPathName();
      if (names.length > 0 && names[names.length - 1] === 'read') {
        this.navStack.pop();
      }
    }
    await this.loadThreads(true);
  }

  private showUndo(label: Resource, refs: MovedRef[]): void {
    if (refs.length === 0) {
      return;
    }
    this.pendingUndo = refs;
    this.undoText = this.resStr($r('app.string.undo_hint_fmt'), this.resStr(label));
    this.undoVisible = true;
    this.clearUndoTimer();
    this.undoTimer = setTimeout(() => {
      this.undoVisible = false;
      this.pendingUndo = [];
      this.undoTimer = -1;
    }, UNDO_WINDOW_MS);
  }

  /** 撤销 = 反向 move（ADR v0.2b 本地先行语义；非视觉回滚）。 */
  private async runUndo(): Promise<void> {
    this.clearUndoTimer();
    this.undoVisible = false;
    const refs = this.pendingUndo;
    this.pendingUndo = [];
    if (refs.length === 0) {
      return;
    }
    try {
      await undoMove(refs);
      await this.loadThreads(true);
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  /** 打开移动半模态（L2：目标文件夹列表）。 */
  private async openMoveSheet(): Promise<void> {
    const t = this.currentThread();
    if (t === null) {
      toast(this.resStr($r('app.string.read_pane_empty')));
      return;
    }
    try {
      this.moveTargets = await foldersOf(t.accountId, true);
      this.moveSheetVisible = true;
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  private async applyMove(target: FolderDto): Promise<void> {
    this.moveSheetVisible = false;
    const t = this.currentThread();
    if (t === null) {
      this.exitSelect();
      return;
    }
    try {
      const refs = await moveThreadTo(t.threadId, target.id);
      this.exitSelect();
      this.showUndo($r('app.string.common_move'), refs);
      await this.afterMove();
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  // ── 多选 ──

  private enterSelect(idx: number): void {
    if (!this.selecting) {
      this.selecting = true;
      this.checkedIdx = [idx];
      return;
    }
    this.toggleCheck(idx);
  }

  private toggleCheck(idx: number): void {
    const pos = this.checkedIdx.indexOf(idx);
    if (pos >= 0) {
      this.checkedIdx.splice(pos, 1);
    } else {
      this.checkedIdx.push(idx);
    }
    this.checkedIdx = this.checkedIdx.slice(0); // 新数组触发 V2 刷新
    if (this.checkedIdx.length === 0) {
      this.selecting = false;
    }
  }

  private exitSelect(): void {
    this.selecting = false;
    this.checkedIdx = [];
  }

  /** 批量动作（全选本页 / 已读 / 未读 / 星标 / 归档 / 删除 / 移动）。 */
  private async onBatchAction(action: string): Promise<void> {
    if (action === 'selectPage') {
      const all: number[] = [];
      for (let i = 0; i < this.rowCount; i++) {
        all.push(i);
      }
      this.checkedIdx = all;
      return;
    }
    if (this.checkedIdx.length === 0) {
      toast(this.resStr($r('app.string.read_pane_empty')));
      return;
    }
    if (action === 'move') {
      // 批量移动：以首个选中会话的账户文件夹为准（跨账户批量移动不支持，逐一提示）
      this.clearReading();
      this.selectedIndex = this.checkedIdx[0];
      await this.openMoveSheet();
      return;
    }
    let ok = 0;
    let failed = '';
    for (const idx of this.checkedIdx) {
      if (idx < 0 || idx >= this.rawThreads.length) {
        continue;
      }
      const t = this.rawThreads[idx];
      // 相关改进：平铺口径（默认）下批量动作只作用该封
      const onlyMid = this.threadGroupOn ? undefined : t.threadId;
      try {
        if (action === 'read') {
          await setThreadSeen(t.threadId, true, onlyMid);
        } else if (action === 'unread') {
          await setThreadSeen(t.threadId, false, onlyMid);
        } else if (action === 'star') {
          await setThreadStarred(t.threadId, true, onlyMid);
        } else if (action === 'archive') {
          const f = await resolveSpecialFolder(t.accountId, SpecialUse.ARCHIVE);
          if (f === null) {
            failed = this.resStr($r('app.string.error_no_archive'));
            continue;
          }
          await moveThreadTo(t.threadId, f.id, onlyMid);
        } else if (action === 'delete') {
          const f = await resolveSpecialFolder(t.accountId, SpecialUse.TRASH);
          if (f === null) {
            failed = this.resStr($r('app.string.error_no_trash'));
            continue;
          }
          await moveThreadTo(t.threadId, f.id, onlyMid);
        }
        ok++;
      } catch (e) {
        failed = (e as Error).message;
      }
    }
    this.exitSelect();
    if (failed !== '') {
      toast(this.resStr($r('app.string.action_failed_fmt'), failed));
    } else {
      toast(this.resStr($r('app.string.batch_selected_fmt'), `${ok}`));
    }
    await this.loadThreads(true);
  }

  // ─────────────────────────────────────────────────────────────
  // 阅读页五动作（回复/全部回复/转发/归档/删除）
  // ─────────────────────────────────────────────────────────────

  private async onReadAction(action: number): Promise<void> {
    if (action === 0) {
      this.startCompose('reply');
    } else if (action === 1) {
      this.startCompose('replyAll');
    } else if (action === 2) {
      this.startCompose('forward');
    } else if (action === 5) {
      await this.openExtras();
    } else if (action === 3 || action === 4) {
      const t = this.currentThread();
      if (t === null) {
        toast(this.resStr($r('app.string.read_pane_empty')));
        return;
      }
      try {
        await this.moveThreadToUse(t, action === 3 ? SpecialUse.ARCHIVE : SpecialUse.TRASH);
      } catch (e) {
        toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
      }
    }
  }

  /** 撰写预填（收件人/主题/正文引用前 200 字）+ 推栈。 */
  private startCompose(mode: string): void {
    const t = this.currentThread();
    if (t === null) {
      toast(this.resStr($r('app.string.read_pane_empty')));
      return;
    }
    const last: MessageDto | null = this.readMessages.length > 0
      ? this.readMessages[this.readMessages.length - 1] : null;
    const fromAddr = last !== null ? addrOf(last.fromText) : addrOf(t.fromText);
    let to = '';
    if (mode === 'reply') {
      to = fromAddr;
    } else if (mode === 'replyAll') {
      const all: string[] = [fromAddr];
      if (last !== null) {
        for (const a of splitAddrs(last.recipients)) {
          if (all.indexOf(a) < 0) {
            all.push(a);
          }
        }
      }
      to = all.join(', ');
    }
    this.composeTo = to;
    const rawSubject = t.subject ?? '';
    // 主题按语义补前缀：回复/全部回复 → Re:，转发 → Fwd:（已有同前缀不重复叠加）
    const prefix = mode === 'forward'
      ? this.resStr($r('app.string.compose_forward_prefix'))
      : this.resStr($r('app.string.compose_reply_prefix'));
    this.composeSubject = rawSubject.indexOf(prefix) === 0 ? rawSubject : `${prefix}${rawSubject}`;
    this.composeBody = this.quoteOf(last, t.fromText);
    this.composeAccountId = t.accountId;
    this.composeTip = '';
    this.navStack.pushPathByName('compose', '');
  }

  /** 引用正文（原文前 200 字 + 来源行；前缀 Re:/Fwd: 由撰写页顶栏标题区分）。 */
  private quoteOf(last: MessageDto | null, fromText: string): string {
    if (last === null) {
      return '';
    }
    const src = last.pgpBodyText !== null ? last.pgpBodyText : last.bodyText;
    const head = this.resStr($r('app.string.compose_quote_header_fmt'), fromText);
    const body = src.substring(0, QUOTE_PREVIEW_CHARS);
    const lines = body.split('\n');
    const quoted: string[] = [];
    for (const l of lines) {
      quoted.push(`> ${l}`);
    }
    return `${head}\n${quoted.join('\n')}`;
  }

  /** 草稿续写（发件箱页 → 撰写预填；记下草稿消息 id 以便保存时替换 / 删除草稿）。 */
  private openDraftCompose(m: MessageDto): void {
    this.composeTo = m.recipients;
    this.composeSubject = m.subject ?? '';
    this.composeBody = m.bodyText;
    this.composeAccountId = m.accountId;
    this.composeDraftId = m.id;
    this.composeAttachments = [];
    this.composeAttachNames = [];
    this.composeAttachSizes = [];
    this.composeAttachError = '';
    this.composeTip = '';
    this.loadIdentities(m.accountId);
    this.navStack.pushPathByName('compose', '');
  }

  private pushCompose(): void {
    if (this.accounts.length === 0) {
      toast(this.resStr($r('app.string.empty_no_account')));
      return;
    }
    this.composeTo = '';
    this.composeSubject = '';
    this.composeBody = '';
    this.composeTip = '';
    this.composeDraftId = -1;
    this.composeAttachments = [];
    this.composeAttachNames = [];
    this.composeAttachSizes = [];
    this.composeAttachError = '';
    this.composeAccountId = this.currentAccountId >= 0 ? this.currentAccountId : this.accounts[0].id;
    this.loadIdentities(this.composeAccountId);
    this.navStack.pushPathByName('compose', '');
  }

  /** 身份清单（撰写页身份选择器；默认选 isDefault 那条）。 */
  private async loadIdentities(accountId: number): Promise<void> {
    this.composeIdentities = [];
    this.composeIdentityId = -1;
    if (accountId < 0) {
      return;
    }
    try {
      const list = await JmailRepository.listIdentities(accountId);
      this.composeIdentities = list;
      for (const it of list) {
        if (it.isDefault) {
          this.composeIdentityId = it.id;
          break;
        }
      }
      if (this.composeIdentityId < 0 && list.length > 0) {
        this.composeIdentityId = list[0].id;
      }
    } catch (e) {
      // 身份缺失不阻断发送（核心按账户主身份兜底）；留痕即可
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'listIdentities failed: %{public}s', (e as Error).message);
    }
  }

  /** 撰写账户的发件地址（配额归因用；账户尚未加载/聚合态回空串 → 走默认 25MB 口径）。 */
  private composeFromEmail(): string {
    const id = this.composeAccountId >= 0 ? this.composeAccountId : this.currentAccountId;
    for (const a of this.accounts) {
      if (a.id === id) {
        return a.email;
      }
    }
    return '';
  }

  /** 单封生效上限 = min(客户端 10MB, 服务商配额)。 */
  private perFileLimit(): EffectiveLimit {
    return resolveSendLimit(MAX_ATTACH_BYTES, this.composeFromEmail());
  }

  /** 合计生效上限 = min(客户端 20MB, 服务商配额)。 */
  private totalLimit(): EffectiveLimit {
    return resolveSendLimit(MAX_ATTACH_TOTAL_BYTES, this.composeFromEmail());
  }

  /** 上限说明（撰写页常显：服务商配额 vs 应用上限，差异可见而非只能发送失败才知道）。 */
  private attachQuotaNote(): string {
    const per = this.perFileLimit();
    const total = this.totalLimit();
    return this.resStr($r('app.string.compose_quota_note_fmt'), per.providerLabel,
      formatQuota(per.providerBytes), formatQuota(per.bytes), formatQuota(total.bytes));
  }

  /** 单封超限文案：服务商配额与应用上限分别措辞（指明被突破的是哪一条）。 */
  private attachTooLargeText(name: string, lim: EffectiveLimit): string {
    if (isProviderBound(lim)) {
      return this.resStr($r('app.string.compose_attach_provider_fmt'), name, lim.providerLabel,
        formatQuota(lim.bytes));
    }
    return this.resStr($r('app.string.compose_attach_too_large_fmt'), name, formatQuota(lim.bytes));
  }

  /** 合计超限文案（同上，两分支）。 */
  private attachTotalTooLargeText(lim: EffectiveLimit): string {
    if (isProviderBound(lim)) {
      return this.resStr($r('app.string.compose_attach_total_provider_fmt'), lim.providerLabel,
        formatQuota(lim.bytes));
    }
    return this.resStr($r('app.string.compose_attach_total_fmt'), formatQuota(lim.bytes));
  }

  /** 发送前置校验：附件合计 vs min(客户端合计上限, 服务商配额)。
   *  回空串表示通过；超限回可直接展示的文案（不投递，避免 SMTP 阶段才失败）。 */
  private sendQuotaError(): string {
    if (this.composeAttachSizes.length === 0) {
      return '';
    }
    const lim = this.totalLimit();
    if (this.totalAttachBytes() > lim.bytes) {
      return this.attachTotalTooLargeText(lim);
    }
    return '';
  }

  /** 添加附件：picker 选文件 → 读字节 → base64。上限取 min(客户端上限, 服务商配额)，
   *  超限可见报错并指明被突破的那一条（改动见 docs/audit-harmony-m3.md 附件 P0 项）。 */
  private async addAttachments(): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.composeAttachError = '';
    const paths = await pickFiles(ctx as common.UIAbilityContext, [], MAX_ATTACH_COUNT);
    if (paths.length === 0) {
      return;
    }
    const perLimit = this.perFileLimit();
    const totalLimit = this.totalLimit();
    let total = this.totalAttachBytes();
    for (const path of paths) {
      const name = baseName(path);
      try {
        const size = fileSize(path);
        if (size > perLimit.bytes) {
          this.composeAttachError = this.attachTooLargeText(name, perLimit);
          continue;
        }
        if (total + size > totalLimit.bytes) {
          this.composeAttachError = this.attachTotalTooLargeText(totalLimit);
          continue;
        }
        const b64 = readBase64(path, MAX_ATTACH_BYTES);
        this.composeAttachments.push({ filename: name, mimeType: mimeOf(name), dataB64: b64 });
        this.composeAttachNames.push(`${name} · ${formatBytes(size)}`);
        total += size;
      } catch (e) {
        this.composeAttachError = this.resStr($r('app.string.compose_attach_read_fmt'), name,
          (e as Error).message);
      }
    }
    // 触发刷新（数组引用整体替换）
    this.composeAttachments = this.composeAttachments.slice(0);
    this.composeAttachNames = this.composeAttachNames.slice(0);
    this.composeAttachSizes = this.composeAttachSizes.slice(0);
  }

  private totalAttachBytes(): number {
    let total = 0;
    for (const s of this.composeAttachSizes) {
      total += s;
    }
    return total;
  }

  private removeAttachment(index: number): void {
    if (index < 0 || index >= this.composeAttachments.length) {
      return;
    }
    this.composeAttachments.splice(index, 1);
    this.composeAttachNames.splice(index, 1);
    this.composeAttachSizes.splice(index, 1);
    this.composeAttachments = this.composeAttachments.slice(0);
    this.composeAttachNames = this.composeAttachNames.slice(0);
    this.composeAttachSizes = this.composeAttachSizes.slice(0);
  }

  /** 组装撰写入参（发送 / 定时 / 存草稿共用同一份）。 */
  private buildComposeInput(accountId: number): ComposeInput {
    const input: ComposeInput = {
      accountId: accountId,
      to: splitAddrs(this.composeTo),
      cc: [],
      bcc: [],
      subject: this.composeSubject,
      bodyText: this.composeBody
    } as ComposeInput;
    if (this.composeIdentityId >= 0) {
      input.identityId = this.composeIdentityId;
    }
    return input;
  }

  /** 发送（outbox 状态机：send 入队 → processOutbox 投递 → 回执提示）。 */
  private async sendCompose(): Promise<void> {
    const accountId = this.composeAccountId >= 0 ? this.composeAccountId : this.currentAccountId;
    if (accountId < 0 || this.composeBusy) {
      return;
    }
    // 发送前置校验：合计超 min(客户端上限, 服务商配额) 时不入队（否则只能等 SMTP 阶段失败）
    const quotaErr = this.sendQuotaError();
    if (quotaErr !== '') {
      this.composeTip = quotaErr;
      toast(quotaErr);
      return;
    }
    this.composeBusy = true;
    this.composeTip = '';
    try {
      await JmailRepository.sendMail(this.buildComposeInput(accountId), this.composeAttachments);
      const processed = await JmailRepository.processOutbox(accountId, 5);
      this.composeTip = `${this.resStr($r('app.string.compose_sent_ok'))}（processed=${processed}）`;
      // 续写场景：旧草稿已发送 → 移到废件箱（不留重复稿）
      if (this.composeDraftId >= 0) {
        await this.discardDraftRow(this.composeDraftId, accountId);
      }
      this.composeTo = '';
      this.composeSubject = '';
      this.composeBody = '';
      setTimeout(() => {
        this.navStack.pop();
      }, 600);
    } catch (e) {
      // 发送失败原文上浮（不吞异常）+ DEFAULT 级通知（用户切走也能看到失败）
      this.composeTip = (e as Error).message;
      toast((e as Error).message);
      await Notifier.publishSendFailed(this.resStr($r('app.string.notify_send_failed_title')),
        this.composeTip);
    }
    this.composeBusy = false;
  }

  /** 定时发送（1 小时后 / 明天 09:00 / 下周此时）。 */
  private async scheduleCompose(option: string): Promise<void> {
    const accountId = this.composeAccountId >= 0 ? this.composeAccountId : this.currentAccountId;
    if (accountId < 0 || this.composeBusy) {
      return;
    }
    // 定时同样过配额闸：入队的是超限邮件，到点投递也只会失败
    const quotaErr = this.sendQuotaError();
    if (quotaErr !== '') {
      this.composeTip = quotaErr;
      toast(quotaErr);
      return;
    }
    const now = new Date();
    let at = now.getTime() + 60 * 60 * 1000;
    if (option === 'tomorrow') {
      at = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 9, 0, 0, 0).getTime();
    } else if (option === 'week') {
      at = now.getTime() + 7 * 24 * 60 * 60 * 1000;
    }
    this.composeBusy = true;
    this.composeTip = '';
    try {
      await JmailRepository.scheduleSend(this.buildComposeInput(accountId), at);
      this.composeTip = this.resStr($r('app.string.compose_scheduled_fmt'), formatMailTime(at));
      setTimeout(() => {
        this.navStack.pop();
      }, 600);
    } catch (e) {
      this.composeTip = (e as Error).message;
      toast((e as Error).message);
    }
    this.composeBusy = false;
  }

  /** 存草稿（续写场景先清掉旧稿，保证同一草稿不重复）。 */
  private async saveDraftCompose(): Promise<void> {
    const accountId = this.composeAccountId >= 0 ? this.composeAccountId : this.currentAccountId;
    if (accountId < 0 || this.composeBusy) {
      return;
    }
    this.composeBusy = true;
    this.composeTip = '';
    try {
      await JmailRepository.saveDraft(this.buildComposeInput(accountId));
      await this.discardDraftRow(this.composeDraftId, accountId);
      this.composeDraftId = -1;
      this.composeTip = this.resStr($r('app.string.compose_draft_saved'));
    } catch (e) {
      this.composeTip = (e as Error).message;
      toast((e as Error).message);
    }
    this.composeBusy = false;
  }

  /** 删除草稿（续写中的旧稿 → 废件箱；无草稿时按钮不出现）。 */
  private async deleteDraftCompose(): Promise<void> {
    const accountId = this.composeAccountId >= 0 ? this.composeAccountId : this.currentAccountId;
    if (this.composeDraftId < 0 || accountId < 0) {
      return;
    }
    this.composeBusy = true;
    try {
      await this.discardDraftRow(this.composeDraftId, accountId);
      this.composeDraftId = -1;
      this.composeTip = this.resStr($r('app.string.compose_draft_deleted'));
      setTimeout(() => {
        this.navStack.pop();
      }, 500);
    } catch (e) {
      this.composeTip = (e as Error).message;
      toast((e as Error).message);
    }
    this.composeBusy = false;
  }

  /** 把草稿行移到废件箱（真删除路径；核心无 deleteMessage，move 到 Trash 即语义删除）。 */
  private async discardDraftRow(draftId: number, accountId: number): Promise<void> {
    if (draftId < 0) {
      return;
    }
    try {
      const trash = await resolveSpecialFolder(accountId, SpecialUse.TRASH);
      if (trash !== null) {
        await JmailRepository.moveMessage(draftId, trash.id);
      }
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'discardDraftRow failed: %{public}s', (e as Error).message);
    }
  }

  // ─────────────────────────────────────────────────────────────
  // 抽屉导航
  // ─────────────────────────────────────────────────────────────

  private navigateDrawer(dest: string): void {
    if (dest === 'settings') {
      if (this.bp !== 'lg') {
        this.selectedTab = 2; // sm/md：设置是底部第三 Tab
      } else {
        this.navStack.pushPathByName('settings', ''); // lg：底部导航退役，设置以推栈页出现
      }
    } else if (dest === 'wizard') {
      // T5：抽屉「添加账户」也过同一道门禁（-1 不限 → 直接进）
      this.openWizard();
    } else if (dest === 'aggregate') {
      // 相关改进：独立模式下聚合入口隐藏，误触发回退第一账户
      if (!this.aggregateEnabled) {
        if (this.accounts.length > 0) {
          this.navigateDrawer(`account:${this.accounts[0].id}`);
        }
        return;
      }
      this.currentAccountId = -1;
      this.currentFolderId = -1;
      this.foldersError = ''; // 切聚合：旧账户文件夹错误不再上浮，高亮/路由一致
      this.activeDest = dest;
      this.listTitle = $r('app.string.top_bar_title_inbox');
      this.loadThreads(true);
    } else if (dest.startsWith('account:')) {
      const id = Number(dest.substring('account:'.length));
      this.activeDest = dest;
      this.listTitle = this.accountLabel(id);
      this.selectAccount(id);
    } else if (dest.startsWith('folder:')) {
      // 文件夹行属于某个账户行：dest 携带 accountId + folderId，按对应账户分组解析
      const parsed = parseFolderDest(dest);
      if (parsed.length === 2) {
        const accountId = parsed[0];
        const folderId = parsed[1];
        const f = this.findFolderByAccount(accountId, folderId);
        if (f !== null) {
          this.openFolder(accountId, folderId, f.displayName);
        }
      }
    }
    if (this.bp !== 'lg') {
      this.drawerOpen = false;
    }
  }

  /**
   * 按账户分组查找文件夹（抽屉 dest 携带账户，避免不同账户同 id/当前单数组找不到非当前账户文件夹）。
   * 兜底：当前账户 folders 兼容列表（分组尚未写入时）。
   */
  private findFolderByAccount(accountId: number, folderId: number): FolderDto | null {
    for (let i = 0; i < this.foldersByAccount.length; i++) {
      const section = this.foldersByAccount[i];
      if (section.accountId !== accountId) {
        continue;
      }
      for (let j = 0; j < section.folders.length; j++) {
        if (section.folders[j].id === folderId) {
          return section.folders[j];
        }
      }
    }
    if (this.currentAccountId === accountId) {
      for (let k = 0; k < this.folders.length; k++) {
        if (this.folders[k].id === folderId) {
          return this.folders[k];
        }
      }
    }
    return null;
  }

  /**
   * 点击某账户下的文件夹：同时选中对应账户 + 文件夹，再加载会话列表。
   * 跨账户时先加载目标账户 folders（同步当前 compat 列表），随后只调用一次 loadThreads(true)。
   */
  private async openFolder(accountId: number, folderId: number, folderName: string): Promise<void> {
    this.clearReading();
    const accountChanged = this.currentAccountId !== accountId;
    this.currentAccountId = accountId;
    this.currentFolderId = folderId;
    this.activeDest = `folder:${accountId}:${folderId}`;
    this.listTitle = folderName;
    if (accountChanged) {
      await this.loadFoldersOf(accountId);
    }
    await this.loadThreads(true);
  }

  private accountLabel(accountId: number): string {
    const a = this.accounts.find((x: AccountDto): boolean => x.id === accountId);
    if (a === undefined) {
      return '';
    }
    return a.displayName !== null && a.displayName !== '' ? a.displayName : a.email;
  }

  // ─────────────────────────────────────────────────────────────
  // Builders
  // ─────────────────────────────────────────────────────────────

  @Builder
  tabItem(idx: number, icon: string, label: ResourceStr) {
    Column({ space: 2 }) {
      Text(icon)
        .fontSize(20)
        .fontColor(this.selectedTab === idx ? $r('app.color.c_primary') : $r('app.color.c_text_secondary'))
      Text(label)
        .fontSize(12)
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .fontColor(this.selectedTab === idx ? $r('app.color.c_primary') : $r('app.color.c_text_secondary'))
    }
    .justifyContent(FlexAlign.Center)
    .width('100%')
    .height('100%')
  }

  /** 阅读页线程条 56vp（返回 + 参与者头像堆叠 + 「N 封」+ 主题，docs/10 §5.3）。 */
  @Builder
  readThreadBar(showBack: boolean) {
    Column() {
    Row({ space: 6 }) {
      if (showBack) {
        Text('←')
          .fontSize(READ_BAR_ICON)
          .width($r('app.float.mobile_touch_target_min'))
          .height($r('app.float.mobile_touch_target_min'))
          .textAlign(TextAlign.Center)
          .fontColor($r('app.color.c_text'))
          .accessibilityText(this.resStr($r('app.string.common_close')))
          .onClick(() => {
            this.clearSeenTimer();
            this.navStack.pop();
          })
      }
      // 参与者头像堆叠（首字母色块，最多 3 个，重叠 8vp）
      Row() {
        ForEach(this.participantInitials(), (s: string, i: number) => {
          Text(s)
            .width(24)
            .height(24)
            .borderRadius('50%')
            .backgroundColor(AVATAR_COLORS[i % AVATAR_COLORS.length])
            .fontColor($r('app.color.c_on_brand'))
            .fontSize(12)
            .textAlign(TextAlign.Center)
            .margin({ left: i === 0 ? 0 : -8 })
            .border({ width: 1, color: $r('app.color.c_surface') })
        }, (s: string, i: number) => `pt-${i}-${s}`)
      }
      Text(this.resStr($r('app.string.read_thread_count_fmt'), `${this.readCount}`))
        .fontSize(12)
        .fontColor($r('app.color.c_text_secondary'))
        .maxLines(1)
      Text(this.readSubject)
        .fontSize(16)
        .fontWeight(600)
        .fontColor($r('app.color.c_text'))
        .layoutWeight(1)
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
    }
    .width('100%')
    .height($r('app.float.mobile_top_bar_height'))
    .padding({ left: showBack ? 4 : 16, right: 8 })
    .backgroundColor($r('app.color.c_surface'))

    // 按需补正文的状态条（loading / 失败重试）；两种状态都不遮挡正文
    if (this.readLoading) {
      Row({ space: 6 }) {
        LoadingProgress()
          .width(14)
          .height(14)
          .color($r('app.color.c_primary'))
        Text($r('app.string.read_body_loading'))
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
      }
      .width('100%')
      .height($r('app.float.mobile_sync_chip_height'))
      .padding({ left: 16 })
      .backgroundColor($r('app.color.c_surface'))
    } else if (this.readBodyError !== '') {
      Row({ space: 6 }) {
        Text($r('app.string.read_body_failed'))
          .fontSize(12)
          .fontColor($r('app.color.c_danger'))
          .layoutWeight(1)
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text($r('app.string.common_retry'))
          .fontSize(12)
          .fontColor($r('app.color.c_primary'))
          .height($r('app.float.mobile_touch_target_min'))
          .padding({ left: 8, right: 8 })
          .textAlign(TextAlign.Center)
          .onClick(() => {
            this.retryBodies();
          })
      }
      .width('100%')
      .height($r('app.float.mobile_sync_chip_height'))
      .padding({ left: 16, right: 8 })
      .backgroundColor($r('app.color.c_surface'))
      .onClick(() => {
        toast(this.readBodyError);
      })
    }
    }
    .width('100%')
  }

  /** 阅读动作栏 56vp：回复/全部回复/转发/归档/删除（纯图标 + accessibilityText，docs/10 §5.3 B5）。 */
  @Builder
  readActionBar() {
    Row() {
      this.readActionBtn(0, '↩', $r('app.string.read_action_reply'))
      this.readActionBtn(1, '⇄', $r('app.string.read_action_reply_all'))
      this.readActionBtn(2, '➤', $r('app.string.read_action_forward'))
      this.readActionBtn(3, '📥', $r('app.string.read_action_archive'))
      this.readActionBtn(4, '🗑', $r('app.string.read_action_delete'))
      this.readActionBtn(5, '⋯', $r('app.string.read_more'))
    }
    .width('100%')
    .height($r('app.float.mobile_action_bar_height'))
    .backgroundColor($r('app.color.c_surface'))
    .border({ width: { top: 1 }, color: { top: $r('app.color.c_border') } })
  }

  @Builder
  readActionBtn(action: number, icon: string, label: Resource) {
    Column({ space: 2 }) {
      Text(icon)
        .fontSize(20)
        .fontColor(action === 4 ? $r('app.color.c_danger') : $r('app.color.c_text'))
      Text(label)
        .fontSize(12)
        .fontColor($r('app.color.c_text_secondary'))
        .maxLines(1)
    }
    .justifyContent(FlexAlign.Center)
    .layoutWeight(1)
    .height($r('app.float.mobile_action_bar_height'))
    .constraintSize({ minHeight: $r('app.float.mobile_touch_target_min') })
    .accessibilityText(this.resStr(label))
    .onClick(() => {
      this.onReadAction(action);
    })
  }

  /**
   * 底部撤销条（§5.6：surfaceAlt 底 + primary「撤销」按钮，5s 自动消失）。
   * 位置：贴底但**上移一个底部导航高度**（sm/md 有 Tabs 80vp；lg 无导航不避让），
   * 保证撤销条可见时三个 Tab 仍可点（复审 P1-3）。
   */
  @Builder
  undoBar() {
    Row({ space: 8 }) {
      Text(this.undoText)
        .fontSize(13)
        .fontColor($r('app.color.c_text'))
        .layoutWeight(1)
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
      Text($r('app.string.undo_action'))
        .fontSize(13)
        .fontColor($r('app.color.c_primary'))
        .fontWeight(600)
        .height($r('app.float.mobile_touch_target_min'))
        .padding({ left: 8, right: 8 })
        .textAlign(TextAlign.Center)
        .onClick(() => {
          this.runUndo();
        })
    }
    .width('100%')
    .height($r('app.float.mobile_undo_bar_height'))
    .padding({ left: $r('app.float.mobile_gutter_edge'), right: 8 })
    .margin({ bottom: this.bp === 'lg' ? 0 : $r('app.float.mobile_bottom_nav_height') })
    .backgroundColor($r('app.color.c_surface_alt'))
    .border({ width: { top: 1 }, color: { top: $r('app.color.c_border') } })
  }

  /** 阅读页「更多」半模态：显示图片 / 标签 / 稍后处理（开发阶段）。 */
  @Builder
  extraSheet() {
    Column({ space: 2 }) {
      Text($r('app.string.read_more'))
        .fontSize(16)
        .fontWeight(600)
        .fontColor($r('app.color.c_text'))
        .width('100%')
        .padding({ left: 16, right: 16, top: 16, bottom: 8 })

      // 显示图片（会话内记忆；关闭即恢复全拦）
      Row({ space: 8 }) {
        Text(this.imagesAllowed ? $r('app.string.read_hide_images') : $r('app.string.read_show_images'))
          .fontSize(14)
          .fontColor($r('app.color.c_text'))
          .layoutWeight(1)
        Text(this.imagesAllowed ? '✓' : '')
          .fontSize(14)
          .fontColor($r('app.color.c_primary'))
      }
      .width('100%')
      .height($r('app.float.mobile_setting_row_height'))
      .padding({ left: 16, right: 16 })
      .backgroundColor($r('app.color.c_surface'))
      .onClick(() => {
        this.toggleImages();
      })

      // 标签（整会话覆写标签集）
      Text($r('app.string.read_label'))
        .fontSize(13)
        .fontWeight(600)
        .fontColor($r('app.color.c_text_secondary'))
        .width('100%')
        .padding({ left: 16, top: 10, bottom: 4 })
      if (this.labelsBusy) {
        LoadingProgress()
          .width(18)
          .height(18)
          .color($r('app.color.c_primary'))
          .margin({ left: 16, top: 4 })
      } else if (this.labelList.length === 0) {
        Text($r('app.string.labels_empty'))
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
          .padding({ left: 16, bottom: 6 })
      } else {
        Scroll() {
          Row({ space: 6 }) {
            ForEach(this.labelList, (l: LabelDto) => {
              Text(l.name)
                .fontSize(12)
                .fontColor(this.threadLabelIds.indexOf(l.id) >= 0
                  ? $r('app.color.c_on_brand') : $r('app.color.c_text'))
                .backgroundColor(this.threadLabelIds.indexOf(l.id) >= 0
                  ? $r('app.color.c_primary') : $r('app.color.c_surface_alt'))
                .borderRadius($r('app.float.r_pill'))
                .height(28)
.constraintSize({ minHeight: $r('app.float.mobile_touch_target_min') })
                .padding({ left: 12, right: 12 })
                .textAlign(TextAlign.Center)
                .onClick(() => {
                  this.toggleLabel(l);
                })
            }, (l: LabelDto) => `sheet-label-${l.id}`)
          }
          .padding({ left: 16, right: 16 })
        }
        .scrollable(ScrollDirection.Horizontal)
        .scrollBar(BarState.Off)
        .width('100%')
      }

      // 稍后处理
      Text($r('app.string.read_snooze'))
        .fontSize(13)
        .fontWeight(600)
        .fontColor($r('app.color.c_text_secondary'))
        .width('100%')
        .padding({ left: 16, top: 10, bottom: 4 })
      Row({ space: 8 }) {
        Text($r('app.string.snooze_1h'))
          .fontSize(13)
          .fontColor($r('app.color.c_text'))
          .backgroundColor($r('app.color.c_surface_alt'))
          .borderRadius($r('app.float.r_pill'))
          .height($r('app.float.mobile_touch_target_min'))
          .padding({ left: 14, right: 14 })
          .textAlign(TextAlign.Center)
          .onClick(() => {
            this.snooze('1h');
          })
        Text($r('app.string.snooze_tomorrow'))
          .fontSize(13)
          .fontColor($r('app.color.c_text'))
          .backgroundColor($r('app.color.c_surface_alt'))
          .borderRadius($r('app.float.r_pill'))
          .height($r('app.float.mobile_touch_target_min'))
          .padding({ left: 14, right: 14 })
          .textAlign(TextAlign.Center)
          .onClick(() => {
            this.snooze('tomorrow');
          })
        Text($r('app.string.snooze_week'))
          .fontSize(13)
          .fontColor($r('app.color.c_text'))
          .backgroundColor($r('app.color.c_surface_alt'))
          .borderRadius($r('app.float.r_pill'))
          .height($r('app.float.mobile_touch_target_min'))
          .padding({ left: 14, right: 14 })
          .textAlign(TextAlign.Center)
          .onClick(() => {
            this.snooze('week');
          })
      }
      .width('100%')
      .padding({ left: 16, right: 16, bottom: 16 })
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_surface'))
    .alignItems(HorizontalAlign.Start)
  }

  /** 同步冲突卡片（列表顶部；可展开一条并二选一裁决）。 */
  @Builder
  conflictCard() {
    Column({ space: 6 }) {
      Row({ space: 8 }) {
        Text(this.resStr($r('app.string.conflict_card_title_fmt'), `${this.conflicts.length}`))
          .fontSize(13)
          .fontWeight(600)
          .fontColor($r('app.color.c_text'))
          .layoutWeight(1)
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text(this.conflictExpanded ? $r('app.string.conflict_collapse') : $r('app.string.conflict_expand'))
          .fontSize(12)
          .fontColor($r('app.color.c_primary'))
          .height($r('app.float.mobile_touch_target_min'))
          .padding({ left: 8, right: 8 })
          .textAlign(TextAlign.Center)
          .onClick(() => {
            this.conflictExpanded = !this.conflictExpanded;
          })
      }
      .width('100%')

      if (this.conflictExpanded && this.conflicts.length > 0) {
        Text(`${this.conflicts[0].opType} · ${this.resStr($r('app.string.conflict_attempts_fmt'), `${this.conflicts[0].attempts}`)}`)
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
          .maxLines(2)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Row({ space: 8 }) {
          Button($r('app.string.conflict_keep_local'))
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_primary'))
            .fontColor($r('app.color.c_on_brand'))
            .fontSize(13)
            .layoutWeight(1)
            .onClick(() => {
              this.resolveFirstConflict(true);
            })
          Button($r('app.string.conflict_keep_remote'))
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_surface_alt'))
            .fontColor($r('app.color.c_text'))
            .fontSize(13)
            .layoutWeight(1)
            .onClick(() => {
              this.resolveFirstConflict(false);
            })
        }
        .width('100%')
      }
    }
    .width('100%')
    .padding({
      left: $r('app.float.mobile_gutter_edge'),
      right: $r('app.float.mobile_gutter_edge'),
      top: 6,
      bottom: 6
    })
    .backgroundColor($r('app.color.c_surface_alt'))
    .border({ width: { bottom: 1 }, color: { bottom: $r('app.color.c_border') } })
  }

  /** 移动目标文件夹半模态（L2）。 */
  @Builder
  moveSheet() {
    Column({ space: 2 }) {
      Text($r('app.string.move_to_title'))
        .fontSize(16)
        .fontWeight(600)
        .fontColor($r('app.color.c_text'))
        .width('100%')
        .padding({ left: 16, right: 16, top: 16, bottom: 8 })
      List({ space: 0 }) {
        ForEach(this.moveTargets, (f: FolderDto) => {
          ListItem() {
            Row({ space: 8 }) {
              Text(f.displayName)
                .fontSize(14)
                .fontColor($r('app.color.c_text'))
                .layoutWeight(1)
                .maxLines(1)
                .textOverflow({ overflow: TextOverflow.Ellipsis })
              if (f.specialUse !== null) {
                Text(f.specialUse)
                  .fontSize(12)
                  .fontColor($r('app.color.c_text_secondary'))
              }
            }
            .width('100%')
            .height($r('app.float.mobile_setting_row_height'))
            .padding({ left: 16, right: 16 })
            .backgroundColor($r('app.color.c_surface'))
            .onClick(() => {
              this.applyMove(f);
            })
          }
        }, (f: FolderDto) => `mv-${f.id}`)
      }
      .width('100%')
      .layoutWeight(1)
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_surface'))
  }

  /** 启动失败卡（bootError 原文 + 重试；开发阶段 前该状态只赋值不渲染）。 */
  @Builder
  bootErrorCard() {
    Column({ space: 12 }) {
      Image($r('app.media.icon'))
        .width(64)
        .height(64)
        .opacity(0.35)
      Text($r('app.string.boot_error_title'))
        .fontSize(16)
        .fontWeight(600)
        .fontColor($r('app.color.c_text'))
      Text(this.bootError)
        .fontSize(12)
        .fontColor($r('app.color.c_danger'))
        .width('100%')
        .textAlign(TextAlign.Center)
        .maxLines(6)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
      Button($r('app.string.boot_error_retry'))
        .height($r('app.float.mobile_touch_target_min'))
        .backgroundColor($r('app.color.c_primary'))
        .fontColor($r('app.color.c_on_brand'))
        .fontSize(14)
        .enabled(!this.bootBusy)
        .onClick(() => {
          this.bootstrap();
        })
    }
    .width('100%')
    .height('100%')
    .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })
    .justifyContent(FlexAlign.Center)
    .backgroundColor($r('app.color.c_bg'))
  }

  /** 推栈目的地注册（NavDestination builder；main_pages.json 零改动）。 */
  @Builder
  PageMap(name: string, param: object) {
    if (name === 'read') {
      NavDestination() {
        Column() {
          this.readThreadBar(true)
          Divider()
            .color($r('app.color.c_border'))
            .strokeWidth(1)
          MailThreadView({
            messages: this.readMessages,
            subject: '',
            allowImages: this.imagesAllowed,
            onAttachmentTap: (m: MessageDto, a: AttachmentDto): void => {
      this.onAttachmentTap(m, a);
    }
          })
            .layoutWeight(1)
          this.readActionBar()
        }
        .width('100%')
        .height('100%')
      }
        .hideTitleBar(true)
    } else if (name === 'compose') {
      NavDestination() {
        Column() {
          Row({ space: 4 }) {
            Text('←')
              .fontSize(READ_BAR_ICON)
              .width($r('app.float.mobile_touch_target_min'))
              .height($r('app.float.mobile_touch_target_min'))
              .textAlign(TextAlign.Center)
              .fontColor($r('app.color.c_text'))
              .accessibilityText(this.resStr($r('app.string.common_close')))
              .onClick(() => {
                this.navStack.pop();
              })
            Text($r('app.string.fab_compose'))
              .fontSize(16)
              .fontWeight(600)
              .fontColor($r('app.color.c_text'))
              .layoutWeight(1)
          }
          .width('100%')
          .height($r('app.float.mobile_top_bar_height'))
          .padding({ left: 4, right: 16 })
          .backgroundColor($r('app.color.c_surface'))

          Divider()
            .color($r('app.color.c_border'))
            .strokeWidth(1)

          Column({ space: 10 }) {
            TextInput({ text: this.composeTo, placeholder: $r('app.string.compose_to') })
              .fontSize(14)
              .height($r('app.float.mobile_touch_target_min'))
              .width('100%')
              .backgroundColor($r('app.color.c_surface_alt'))
              .borderRadius($r('app.float.r_lg'))
              .onChange((v: string) => {
                this.composeTo = v;
              })
            TextInput({ text: this.composeSubject, placeholder: $r('app.string.compose_subject') })
              .fontSize(14)
              .height($r('app.float.mobile_touch_target_min'))
              .width('100%')
              .backgroundColor($r('app.color.c_surface_alt'))
              .borderRadius($r('app.float.r_lg'))
              .onChange((v: string) => {
                this.composeSubject = v;
              })
            if (this.composeIdentities.length > 0) {
              // 发件身份选择器（listIdentities；默认选 isDefault）
              Scroll() {
                Row({ space: 6 }) {
                  ForEach(this.composeIdentities, (it: IdentityDto) => {
                    Text(it.displayName !== null && it.displayName !== '' ? it.displayName : it.email)
                      .fontSize(12)
                      .maxLines(1)
                      .fontColor(this.composeIdentityId === it.id
                        ? $r('app.color.c_on_brand') : $r('app.color.c_text'))
                      .backgroundColor(this.composeIdentityId === it.id
                        ? $r('app.color.c_primary') : $r('app.color.c_surface_alt'))
                      .borderRadius($r('app.float.r_pill'))
                      .height(28)
.constraintSize({ minHeight: $r('app.float.mobile_touch_target_min') })
                      .padding({ left: 12, right: 12 })
                      .textAlign(TextAlign.Center)
                      .onClick(() => {
                        this.composeIdentityId = it.id;
                      })
                  }, (it: IdentityDto) => `id-${it.id}`)
                }
              }
              .scrollable(ScrollDirection.Horizontal)
              .scrollBar(BarState.Off)
              .width('100%')
            }
            TextArea({ text: this.composeBody, placeholder: $r('app.string.compose_body') })
              .fontSize(14)
              .height(220)
              .width('100%')
              .backgroundColor($r('app.color.c_surface_alt'))
              .borderRadius($r('app.float.r_lg'))
              .onChange((v: string) => {
                this.composeBody = v;
              })

            // 附件（上限取 min(客户端 10MB/20MB, 服务商配额)；超限可见报错并指明是哪一条）
            Row({ space: 8 }) {
              Text($r('app.string.compose_attach'))
                .fontSize(13)
                .fontColor($r('app.color.c_text'))
                .layoutWeight(1)
              Text(`+ ${this.resStr($r('app.string.common_add'))}`)
                .fontSize(13)
                .fontColor($r('app.color.c_primary'))
                .height($r('app.float.mobile_touch_target_min'))
                .padding({ left: 8, right: 8 })
                .textAlign(TextAlign.Center)
                .onClick(() => {
                  this.addAttachments();
                })
            }
            .width('100%')
            // 配额说明（服务商 vs 应用上限；两者取较小值，差异在选附件前就可见）
            Text(this.attachQuotaNote())
              .fontSize(11)
              .fontColor($r('app.color.c_text_secondary'))
              .width('100%')
            if (this.composeAttachNames.length > 0) {
              ForEach(this.composeAttachNames, (n: string, i: number) => {
                Row({ space: 8 }) {
                  Text(n)
                    .fontSize(12)
                    .fontColor($r('app.color.c_text_secondary'))
                    .layoutWeight(1)
                    .maxLines(1)
                    .textOverflow({ overflow: TextOverflow.Ellipsis })
                  Text($r('app.string.common_delete'))
                    .fontSize(12)
                    .fontColor($r('app.color.c_danger'))
                    .height($r('app.float.mobile_touch_target_min'))
                    .padding({ left: 8, right: 8 })
                    .textAlign(TextAlign.Center)
                    .onClick(() => {
                      this.removeAttachment(i);
                    })
                }
                .width('100%')
              }, (n: string, i: number) => `att-row-${i}-${n}`)
            }
            if (this.composeAttachError !== '') {
              Text(this.composeAttachError)
                .fontSize(12)
                .fontColor($r('app.color.c_danger'))
                .width('100%')
            }

            if (this.composeTip !== '') {
              Text(this.composeTip)
                .fontSize(12)
                .fontColor($r('app.color.c_text_secondary'))
                .width('100%')
            }
            Button($r('app.string.compose_send'))
              .width('100%')
              .height($r('app.float.mobile_touch_target_min'))
              .backgroundColor($r('app.color.c_primary'))
              .fontColor($r('app.color.c_on_brand'))
              .enabled(!this.composeBusy && this.composeTo.trim().length > 0)
              .onClick(() => {
                this.sendCompose();
              })

            // 定时发送（1 小时后 / 明天 09:00）
            Row({ space: 8 }) {
              Text($r('app.string.compose_schedule_1h'))
                .fontSize(12)
                .fontColor($r('app.color.c_text'))
                .backgroundColor($r('app.color.c_surface_alt'))
                .borderRadius($r('app.float.r_pill'))
                .height($r('app.float.mobile_touch_target_min'))
                .padding({ left: 14, right: 14 })
                .textAlign(TextAlign.Center)
                .onClick(() => {
                  this.scheduleCompose('1h');
                })
              Text($r('app.string.compose_schedule_tomorrow'))
                .fontSize(12)
                .fontColor($r('app.color.c_text'))
                .backgroundColor($r('app.color.c_surface_alt'))
                .borderRadius($r('app.float.r_pill'))
                .height($r('app.float.mobile_touch_target_min'))
                .padding({ left: 14, right: 14 })
                .textAlign(TextAlign.Center)
                .onClick(() => {
                  this.scheduleCompose('tomorrow');
                })
            }
            .width('100%')

            Row({ space: 8 }) {
              Button($r('app.string.compose_save_draft'))
                .height($r('app.float.mobile_touch_target_min'))
                .backgroundColor($r('app.color.c_surface_alt'))
                .fontColor($r('app.color.c_text'))
                .fontSize(13)
                .layoutWeight(1)
                .enabled(!this.composeBusy)
                .onClick(() => {
                  this.saveDraftCompose();
                })
              if (this.composeDraftId >= 0) {
                Button($r('app.string.compose_draft_delete'))
                  .height($r('app.float.mobile_touch_target_min'))
                  .backgroundColor($r('app.color.c_danger'))
                  .fontColor($r('app.color.c_on_brand'))
                  .fontSize(13)
                  .layoutWeight(1)
                  .enabled(!this.composeBusy)
                  .onClick(() => {
                    this.deleteDraftCompose();
                  })
              }
            }
            .width('100%')
          }
          .width('100%')
          .layoutWeight(1)
          .alignItems(HorizontalAlign.Start)
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 12
          })
          .backgroundColor($r('app.color.c_bg'))
        }
        .width('100%')
        .height('100%')
      }
        .hideTitleBar(true)
    } else if (name === 'wizard') {
      NavDestination() {
        AccountWizardPane({
          // 开发阶段 补：全屏推栈页无返回入口 → 左上 ← 返回（有输入时二次确认）
          onBack: (): void => {
            this.navStack.pop();
          },
          onFinished: (accountId: number): void => {
            this.navStack.pop();
            this.accountsTick = this.accountsTick + 1;
            this.onAccountAdded(accountId);
          }
        })
      }
        .hideTitleBar(true)
    } else if (name === 'accounts') {
      NavDestination() {
        AccountsPane({
          onBack: (): void => {
            this.navStack.pop();
          },
          onAddAccount: (): void => {
            // T5：账户管理页的「添加账户」同样过门禁（上限提示 + 停用态由 accountLimit 驱动）
            this.openWizard();
          },
          refreshTick: this.accountsTick,
          accountLimit: this.accountLimit,
          onAccountsChanged: (): void => {
            // 账户删除后重载账户列表 + 按账户 folders（同时清理已删账户分组）
            this.loadAccounts();
          }
        })
      }
        .hideTitleBar(true)
    } else if (name === 'vip') {
      // VIP 会员（方案 §9.4 鸿蒙 P4②）：三态 + 激活 + 解除 + 到期续费。
      // 激活/解除成功后 onVipChanged → 重读 effectiveAccountLimit（T5：激活/解除各刷新一次）。
      NavDestination() {
        VipPane({
          onBack: (): void => {
            this.navStack.pop();
          },
          onVipChanged: (): void => {
            this.loadVipAndLimit();
          },
          // 常驻上限读数：由宿主统一持有（启动取一次 + 激活/解除后各刷新一次）
          accountLimit: this.accountLimit
        })
      }
        .hideTitleBar(true)
    } else if (name === 'appearance') {
      NavDestination() {
        AppearancePane({
          onBack: (): void => {
            this.navStack.pop();
          },
          onChanged: (s: ThemeSettings): void => {
            this.applyAppearance(s);
          }
        })
      }
        .hideTitleBar(true)
    } else if (name === 'outbox') {
      NavDestination() {
        OutboxPane({
          onBack: (): void => {
            this.navStack.pop();
          },
          onOpenDraft: (m: MessageDto): void => {
            this.openDraftCompose(m);
          }
        })
      }
        .hideTitleBar(true)
    } else if (name === 'update') {
      // 0.8.20 OTA 开发阶段 阶段 A：检查更新子页（检查→提示→官网下载；不做应用内 HAP 下载/安装）
      NavDestination() {
        OtaUpdatePane({
          onBack: (): void => {
            this.navStack.pop();
          }
        })
      }
        .hideTitleBar(true)
    } else if (name === 'about') {
      NavDestination() {
        AboutPane({
          onBack: (): void => {
            this.navStack.pop();
          },
          onOpenUpdate: (): void => {
            this.navStack.pushPathByName('update', '');
          }
        })
      }
        .hideTitleBar(true)
    } else if (name === 'diag') {
      // 诊断包（H6 / 相关改进）：bundle/版本/凭据形态/设备/计数/最近错误 + 打码导出
      NavDestination() {
        DiagnosticsPane({
          onBack: (): void => {
            this.navStack.pop();
          },
          bootError: this.bootError,
          syncText: this.syncText
        })
      }
        .hideTitleBar(true)
    } else if (name === 'notify') {
      // 通知设置页（开发阶段）：改动即时落 Preferences；实时收信/周期开关由本页直接启停后台能力
      NavDestination() {
        NotifyPane({
          onBack: (): void => {
            this.navStack.pop();
          },
          onSettingsChanged: (s: NotifySettings): void => {
            this.notifySettings = s;
          }
        })
      }
        .hideTitleBar(true)
    } else if (name === 'labels') {
      // 标签管理（开发阶段 项 7）
      NavDestination() {
        LabelsPane({
          onBack: (): void => {
            this.navStack.pop();
          }
        })
      }
        .hideTitleBar(true)
    } else if (name === 'rules') {
      // 过滤规则（开发阶段）：列表 + 启停态 + 编辑 + 删除 + 内联表单
      NavDestination() {
        RulesPane({
          onBack: (): void => {
            this.navStack.pop();
          }
        })
      }
        .hideTitleBar(true)
    } else if (name === 'backup') {
      // 数据与备份（开发阶段 项 8）：备份/恢复/导出 MBOX/导出 EML
      NavDestination() {
        BackupPane({
          onBack: (): void => {
            this.navStack.pop();
          },
          folderId: this.currentFolderId,
          folderName: this.currentFolderName(),
          messageIds: this.currentMessageIds(),
          onRestored: (): void => {
            // 恢复=整库换血：账户/文件夹/列表全部重载（否则界面仍是旧库投影）
            this.loadAccounts();
            this.loadThreads(true);
          }
        })
      }
        .hideTitleBar(true)
    } else if (name === 'settings') {
      // lg 形态设置入口（底部导航退役后由抽屉进入；返回条由 SubPageHeader 提供）
      NavDestination() {
        Column() {
          SubPageHeader({
            title: $r('app.string.settings_title'),
            onBack: (): void => {
              this.navStack.pop();
            }
          })
          SettingsPane({
            accountCount: this.accounts.length,
            vipSummary: this.vipSummaryText(),
            showHeader: false,
            onOpenPage: (page: string): void => {
              this.navStack.pushPathByName(page, '');
            }
          })
            .layoutWeight(1)
        }
        .width('100%')
        .height('100%')
        .backgroundColor($r('app.color.c_bg'))
      }
        .hideTitleBar(true)
    }
  }

  /** 主列表窗格（sm/md 共用；md 由外层 Row 加阅读列）。 */
  @Builder
  mailListPane(compactMode: boolean) {
    Column() {
      if (this.conflicts.length > 0) {
        this.conflictCard()
      }
      ThreadListPane({
      title: this.listTitle,
      ds: this.ds,
      rowCount: this.rowCount,
      selectedIndex: this.selectedIndex,
      compact: compactMode,
      syncState: this.syncState,
      syncText: this.syncText,
      offline: this.offline,
      emptyKind: this.emptyKind,
      refreshing: this.refreshing,
      loadingMore: this.loadingMore,
      hasMore: this.hasMore,
      listLoading: this.listLoading,
      gesturesEnabled: this.gesturesEnabled,
      selecting: this.selecting,
      checkedIds: this.checkedIdx,
      fontLarge: this.fontLarge,
      densityCompact: this.densityCompact,
      showAccountDot: this.currentAccountId < 0,
      onSelect: (idx: number): void => {
        this.openThread(idx);
      },
      onCompose: (): void => {
        this.pushCompose();
      },
      onAddAccount: (): void => {
        // T5：列表页「添加账户」入口过门禁（已达上限时给说明而非静默无反应）
        this.openWizard();
      },
      onToggleDrawer: (): void => {
        this.toggleDrawer();
      },
      onOpenSearch: (): void => {
        this.selectedTab = 1;
      },
      onSync: (): void => {
        this.runSync();
      },
      onRefresh: (): void => {
        this.onRefreshList();
      },
      onReachEnd: (): void => {
        this.onReachEnd();
      },
      onArchive: (idx: number): void => {
        this.onArchiveAt(idx);
      },
      onDelete: (idx: number): void => {
        this.onDeleteAt(idx);
      },
      onLongPress: (idx: number): void => {
        this.enterSelect(idx);
      },
      onToggleCheck: (idx: number): void => {
        this.toggleCheck(idx);
      },
      onMenuAction: (action: string): void => {
        this.onMenuAction(action);
      },
      onBatchAction: (action: string): void => {
        this.onBatchAction(action);
      },
      onExitSelect: (): void => {
        this.exitSelect();
      }
    })
      .layoutWeight(1)
    }
    .width('100%')
    .height('100%')
  }

  private async onArchiveAt(idx: number): Promise<void> {
    if (idx < 0 || idx >= this.rawThreads.length) {
      return;
    }
    this.clearReading();
    this.selectedIndex = idx;
    try {
      await this.moveThreadToUse(this.rawThreads[idx], SpecialUse.ARCHIVE);
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  private async onDeleteAt(idx: number): Promise<void> {
    if (idx < 0 || idx >= this.rawThreads.length) {
      return;
    }
    this.clearReading();
    this.selectedIndex = idx;
    try {
      await this.moveThreadToUse(this.rawThreads[idx], SpecialUse.TRASH);
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  /** 当前文件夹显示名（备份页展示用；聚合态为空）。 */
  private currentFolderName(): string {
    if (this.currentFolderId < 0) {
      return '';
    }
    const f = this.folders.find((x: FolderDto): boolean => x.id === this.currentFolderId);
    return f !== undefined ? f.displayName : '';
  }

  /** 当前会话的消息 id（导出 EML 用；未选中会话为空）。 */
  private currentMessageIds(): number[] {
    const out: number[] = [];
    for (const m of this.readMessages) {
      out.push(m.id);
    }
    return out;
  }

  private toggleDrawer(): void {
    this.drawerOpen = !this.drawerOpen;
    if (this.drawerOpen) {
      // 仅抽屉打开时刷新按账户 folders（不在 build/每轮渲染里发请求）
      this.refreshDrawerFolders();
    }
  }

  build() {
    Stack({ alignContent: Alignment.Bottom }) {
      SideBarContainer(SideBarContainerType.Embed) {
        // 侧栏：抽屉内容（sm/md overlay；lg 形态抽屉退役，本组件作为常驻左树内联复用）
        DrawerContent({
          activeDest: this.activeDest,
          accounts: this.accounts,
          foldersByAccount: this.foldersByAccount,
          showAggregate: this.aggregateEnabled,
          onNavigate: (dest: string): void => {
            this.navigateDrawer(dest);
          },
          onSelectAccountKeepOpen: (accountId: number): void => {
            this.selectAccountKeepDrawerOpen(accountId);
          },
          onReorderAccounts: (orderedIds: number[], movedAccountId: number): void => {
            this.onAccountsReordered(orderedIds, movedAccountId);
          }
        })

        // 主区
        Navigation(this.navStack) {
          if (this.bp === 'lg') {
            // expanded ≥840：三栏（左树/列表/阅读），底部导航退役（docs/10 §1.1 A2 / §11）
            GridRow({
              columns: { sm: 4, md: 8, lg: 12 },
              gutter: 12,
              breakpoints: { value: ['600vp', '840vp'], reference: BreakpointsReference.WindowSize }
            }) {
              GridCol({ span: { sm: 4, md: 0, lg: 3 } }) {
                DrawerContent({
                  activeDest: this.activeDest,
                  accounts: this.accounts,
                  foldersByAccount: this.foldersByAccount,
                  showAggregate: this.aggregateEnabled,
                  onNavigate: (dest: string): void => {
                    this.navigateDrawer(dest);
                  },
                  onSelectAccountKeepOpen: (accountId: number): void => {
                    this.selectAccountKeepDrawerOpen(accountId);
                  },
                  onReorderAccounts: (orderedIds: number[], movedAccountId: number): void => {
                    this.onAccountsReordered(orderedIds, movedAccountId);
                  }
                })
              }
              GridCol({ span: { sm: 4, md: 8, lg: 5 } }) {
                Column() {
                  if (this.conflicts.length > 0) {
                    this.conflictCard()
                  }
                ThreadListView({
                  ds: this.ds,
                  rowCount: this.rowCount,
                  selectedIndex: this.selectedIndex,
                  selecting: this.selecting,
                  checkedIds: this.checkedIdx,
                  fontLarge: this.fontLarge,
                  densityCompact: this.densityCompact,
                  showAccountDot: this.currentAccountId < 0,
                  emptyKind: this.emptyKind,
                  gesturesEnabled: this.gesturesEnabled,
                  onSelect: (idx: number): void => {
                    this.openThread(idx);
                  },
                  onArchive: (idx: number): void => {
                    this.onArchiveAt(idx);
                  },
                  onDelete: (idx: number): void => {
                    this.onDeleteAt(idx);
                  },
                  onLongPress: (idx: number): void => {
                    this.enterSelect(idx);
                  },
                  onToggleCheck: (idx: number): void => {
                    this.toggleCheck(idx);
                  },
                  onMenuAction: (action: string): void => {
                    this.onMenuAction(action);
                  }
                })
                  .layoutWeight(1)
                }
                .width('100%')
                .height('100%')
              }
              GridCol({ span: { sm: 0, md: 0, lg: 4 } }) {
                Column() {
                  if (this.selectedIndex >= 0) {
                    this.readThreadBar(false)
                    Divider()
                      .color($r('app.color.c_border'))
                      .strokeWidth(1)
                  }
                  MailThreadView({
                    // 渲染兜底：仅当列表有选中行时才显示正文/主题，空列表/未选中不显示旧详情。
                    messages: this.selectedIndex >= 0 ? this.readMessages : [],
                    subject: this.selectedIndex >= 0 ? this.readSubject : '',
                    allowImages: this.imagesAllowed,
                    onAttachmentTap: (m: MessageDto, a: AttachmentDto): void => {
      this.onAttachmentTap(m, a);
    }
                  })
                    .layoutWeight(1)
                  if (this.selectedIndex >= 0) {
                    this.readActionBar()
                  }
                }
                .width('100%')
                .height('100%')
              }
            }
          } else {
            // compact/medium：底部三 Tab（barPosition=End；选中态 primary）
            Tabs({ barPosition: BarPosition.End, index: this.selectedTab }) {
              TabContent() {
                if (this.bp === 'md') {
                  // medium 600–840：双栏 = 列表 320vp + 右阅读窗格（树仍在抽屉）
                  Row() {
                    Column() {
                      this.mailListPane(false)
                    }
                    .width($r('app.float.thread_list_width'))
                    .height('100%')

                    Column() {
                      if (this.selectedIndex >= 0) {
                        this.readThreadBar(false)
                        Divider()
                          .color($r('app.color.c_border'))
                          .strokeWidth(1)
                      }
                      MailThreadView({
                        // 渲染兜底：仅当列表有选中行时才显示正文/主题，空列表/未选中不显示旧详情。
                        messages: this.selectedIndex >= 0 ? this.readMessages : [],
                        subject: this.selectedIndex >= 0 ? this.readSubject : '',
                        allowImages: this.imagesAllowed,
                        onAttachmentTap: (m: MessageDto, a: AttachmentDto): void => {
      this.onAttachmentTap(m, a);
    }
                      })
                        .layoutWeight(1)
                      if (this.selectedIndex >= 0) {
                        this.readActionBar()
                      }
                    }
                    .layoutWeight(1)
                    .height('100%')
                  }
                  .width('100%')
                  .height('100%')
                } else {
                  // compact <600：单栏列表（阅读页推栈）
                  this.mailListPane(true)
                }
              }
                .tabBar(this.tabItem(0, '✉', $r('app.string.tab_mail')))

              TabContent() {
                SearchPane({
                  onCompose: (): void => {
                    this.pushCompose();
                  },
                  onOpenThreadDto: (t: ThreadDto): void => {
                    this.selectedTab = 0;
                    this.openThreadDto(t);
                  }
                })
              }
                .tabBar(this.tabItem(1, '🔍', $r('app.string.tab_search')))

              TabContent() {
                SettingsPane({
                  accountCount: this.accounts.length,
                  vipSummary: this.vipSummaryText(),
                  otaSummary: this.otaSummaryText(),
                  onOpenPage: (name: string): void => {
                    this.navStack.pushPathByName(name, '');
                  }
                })
              }
                .tabBar(this.tabItem(2, '⚙', $r('app.string.tab_settings')))
            }
              .barHeight($r('app.float.mobile_bottom_nav_height'))
              .onChange((idx: number) => {
                this.selectedTab = idx;
              })
              .width('100%')
              .height('100%')
          }
        }
          .mode(NavigationMode.Auto) // sm 推栈语义（06 §3.2）；md/lg 内联渲染不受影响
          .navDestination(this.PageMap)
          .width('100%')
          .height('100%')
          .hideTitleBar(true)
      }
        .width('100%')
        .height('100%')
        .showSideBar(this.bp === 'lg' ? false : this.drawerOpen) // lg：抽屉退役（树常驻）
        .showControlButton(false) // 关闭默认手柄（鸿蒙 7 上遮挡同步芯片）
        .autoHide(true)
        .sideBarPosition(SideBarPosition.Start)
        .minContentWidth(SIDEBAR_MIN_WIDTH)
        .onChange((visible: boolean) => {
          if (this.bp !== 'lg') {
            const wasOpen = this.drawerOpen;
            this.drawerOpen = visible;
            // 手势/外部打开（false→true）时刷新；toggleDrawer 主动打开已刷新则跳过，避免重复请求
            if (visible && !wasOpen) {
              this.refreshDrawerFolders();
            }
          }
        })

      // 撤销条（底部，导航条上方）
      if (this.undoVisible) {
        this.undoBar()
      }

      // 启动失败卡（覆盖全屏；重试重新 bootstrap）
      if (this.bootError !== '') {
        this.bootErrorCard()
      }

      // 首启隐私同意层（H7 / 相关改进）：未同意时全屏不透明覆盖，
      // 且 aboutToAppear 未触发 bootstrap()/init/联网（见 startAfterConsent 拆分）。
      if (!this.privacyAccepted) {
        PrivacyGate({
          onAgree: (): void => {
            this.acceptPrivacy();
          }
        })
      }

      // 0.8.20 OTA 开发阶段 阶段 A：新版提示（可稍后/忽略/官网下载）或强制提示（minVersion 不满足，
      // 不可关闭，仅官网下载）。放在隐私门之后、应用锁之前（锁屏态不露出更新提示）。
      if (this.otaPromptVisible()) {
        OtaUpdatePrompt({
          phase: this.otaPhase,
          currentVersion: this.otaCurrentVersion,
          version: this.otaNewVersion,
          minVersion: this.otaMinVersion,
          notes: this.otaNotes,
          canIgnore: !this.otaForcedFlag,
          onOpenOfficial: (): void => {
            this.openOtaOfficial();
          },
          onIgnore: (): void => {
            this.ignoreOtaCurrent();
          },
          onLater: (): void => {
            this.otaDismissedCode = this.otaNewVersionCode;
          }
        })
      }

      // 相关改进：应用锁屏 gate（@StorageLink 订阅原始 boolean STATE_KEY，锁定态全屏拦截）。
      // 放在隐私门之后 → 未同意隐私前不会被锁屏遮挡（lockIfEnabled 由 EntryAbility 驱动）。
      AppLockGate()
    }
    .width('100%')
    .height('100%')
    .onAreaChange((oldValue: Area, newValue: Area) => {
      // 兜底断点源（窗口 API 不可用/首次布局时）：实际内容区宽度（vp）直接驱动三态
      const w = newValue.width;
      if (typeof w === 'number') {
        this.applyWidth(w);
      }
    })
    .bindSheet($$this.moveSheetVisible, this.moveSheet(), {
      height: $r('app.float.mobile_lang_sheet_height'),
      dragBar: true,
      showClose: true,
      backgroundColor: $r('app.color.c_surface')
    })
    .bindSheet($$this.extraSheetVisible, this.extraSheet(), {
      height: $r('app.float.mobile_lang_sheet_height'),
      dragBar: true,
      showClose: true,
      backgroundColor: $r('app.color.c_surface')
    })
  }
}
