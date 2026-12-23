import { AbilityConstant, UIAbility, Want } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { window } from '@kit.ArkUI';
import { emitter } from '@kit.BasicServicesKit';
import { JmailRepository } from '../commons/core/JmailRepository';
import { CredentialVault } from '../commons/CredentialVault';
import { PrivacyPrefs } from '../components/PrivacyGate';
import { LocalePrefs } from '../commons/LocalePrefs';
import { ThemePrefs } from '../commons/ThemePrefs';
import { AppLock } from '../security/AppLock';
import { StatsReport } from '../commons/StatsReport';

const DOMAIN: number = 0x0000;
const TAG: string = 'EntryAbility';
/** 与 pages/Index 的 DEEP_LINK_EVENT 保持一致（应用存活时的通知深链）。 */
const DEEP_LINK_EVENT: string = 'jmail.deepLink.thread';

/**
 * Jmail（捷妹儿）HAP 入口 Ability（Stage 模型，D-11）。
 * 架构红线 2（AGENTS.md）：一切数据经 commons/core（NAPI 封装）访问 Rust 核心；UI 层零协议零 SQL。
 */
export default class EntryAbility extends UIAbility {
  onCreate(want: Want, launchParam: AbilityConstant.LaunchParam): void {
    hilog.info(DOMAIN, TAG, 'onCreate');
    // 应用语言（M3 W2+ 四语言）：loadContent 之前按偏好应用，保证首帧即目标语言。
    // 'system' 档 → setAppPreferredLanguage('default') 恢复跟随系统；失败降级为系统默认语言，
    // 偏好仍保留（设置页与冷启均可重放）。
    const lang = LocalePrefs.getSync(this.context);
    LocalePrefs.applyToSystem(lang);
    hilog.info(DOMAIN, TAG, 'app preferred language = %{public}s', lang);
    // 外观偏好（M3-W3 设置-外观子页）：loadContent 之前应用应用级 ColorMode，
    // 保证首帧即目标主题（resources/dark 限定符整体切换，品牌区四色随之切换）。
    const theme = ThemePrefs.publishSync(this.context);
    ThemePrefs.applyTheme(this.context, theme.themeMode);
    hilog.info(DOMAIN, TAG, 'theme = %{public}s, font = %{public}s, density = %{public}s',
      theme.themeMode, theme.fontScale, theme.density);
    // 通知深链（M3-W4）：通知点击带入 jmailThreadId → 写 AppStorage，Index 列表就绪后消费打开
    this.captureDeepLink(want);
    // 核心初始化（M3 W1~W2）：libjmail_core_ohos.so 加载 + JmailCore::new（06 §4.3/§4.4）。
    // dataDir = filesDir/jmail；masterPassword 由 CredentialVault 持久化提供（H1 /
    // R-20261211-004）——传主密码后 core 走 PortableStore + secrets.enc + 持久 SQLCipher 库
    // （keystoreKind="portable-master-password"），冷启不再丢数据。
    // init 异步自愈：失败时 Index 侧可重试并展示错误。
    const dataDir = this.context.filesDir + '/jmail';
    AppStorage.setOrCreate('jmailDataDir', dataDir);
    // H7 / R-20261211-022：首启未同意隐私说明前**不初始化核心**（Index 会先渲染全屏同意层，
    // 同意后由 Index.bootstrap 完成 init）。这里必须同步判一次，否则能力先于同意就开了库。
    if (!PrivacyPrefs.isAccepted(this.context)) {
      hilog.info(DOMAIN, TAG, 'privacy not accepted yet: defer core init to Index.bootstrap');
      return;
    }
    CredentialVault.ensure(this.context).then((pw: string) => {
      hilog.info(DOMAIN, TAG, 'master password ready kind=%{public}s', CredentialVault.kindLabel());
      return JmailRepository.init(dataDir, pw);
    }).then(() => {
      hilog.info(DOMAIN, TAG, 'JmailRepository init ok');
      // 匿名统计上报接线（R-20261214-004）：core 就绪即记录启动事件并尝试刷新队列（fail-silent）
      return StatsReport.onCoreReady(this.context);
    }).catch((e: Error) => {
      hilog.error(DOMAIN, TAG, 'JmailRepository init failed: %{public}s', e.message);
    });
  }

  onDestroy(): void {
    hilog.info(DOMAIN, TAG, 'onDestroy');
  }

  /** 应用已在运行时点通知：系统走 onNewWant（不重建 Ability），这里同样接深链参数。 */
  onNewWant(want: Want, launchParam: AbilityConstant.LaunchParam): void {
    hilog.info(DOMAIN, TAG, 'onNewWant');
    this.captureDeepLink(want);
  }

  /**
   * 通知深链解析：notification 的 wantAgent 带 parameters.jmailThreadId →
   * 写入 AppStorage['jmailOpenThreadId']，由 Index.pickPendingThread 消费并复位。
   * 非法/缺失参数不抛错（普通启动路径同样走本方法）。
   */
  private captureDeepLink(want: Want): void {
    try {
      const params = want.parameters;
      if (params === undefined || params === null) {
        return;
      }
      const raw: Object = params['jmailThreadId'];
      if (typeof raw === 'number' && raw >= 0) {
        // 冷启动：写 AppStorage（Index.aboutToAppear 的 pickPendingThread 消费）；
        // 应用已存活：emitter 立刻推给 UI（Index 订阅后直接跳会话，复审 P1-4）
        AppStorage.setOrCreate('jmailOpenThreadId', raw);
        this.emitDeepLink(raw);
        hilog.info(DOMAIN, TAG, 'notification deep link threadId=%{public}d', raw);
      }
    } catch (e) {
      // 参数形状异常不影响启动（深链只是可选增强）
      hilog.warn(DOMAIN, TAG, 'captureDeepLink failed: %{public}s', JSON.stringify(e));
    }
  }

  /** 应用存活时把 threadId 推给页面（Index 订阅 DEEP_LINK_EVENT 后立即打开会话）。 */
  private emitDeepLink(threadId: number): void {
    try {
      const payload: Record<string, Object> = { 'threadId': threadId };
      emitter.emit(DEEP_LINK_EVENT, { data: payload });
    } catch (e) {
      hilog.warn(DOMAIN, TAG, 'emitDeepLink failed: %{public}s', JSON.stringify(e));
    }
  }

  onWindowStageCreate(windowStage: window.WindowStage): void {
    hilog.info(DOMAIN, TAG, 'onWindowStageCreate');
    // 项目负责人 探针线 ROUND2：引擎完全初始化后显式触发 NAPI 符号作用域取证
    // （probe.c T0~T4，hilog 域 0xC0DE 标签 JPROBE；ROUND1 为 so 加载 constructor）。
    const probeVerdict = JmailRepository.jprobeRun();
    hilog.info(DOMAIN, TAG, 'napi probe ROUND2 verdict=%{public}d', probeVerdict);
    // 独立探针 so（libjmail_probe.so，纯 C 零 NAPI 硬引用，模拟器可独立加载）：
    // 动态 import 触发加载 → constructor 即 T0~T4 ROUND1；so 内部 3s 延迟线程
    // ROUND2D 兜底引擎完全初始化后取证；失败可捕获（缺 so 不阻塞业务）。
    import('libjmail_probe.so').then((m: ESObject) => {
      hilog.info(DOMAIN, TAG, 'probe so dynamic import ok');
    }).catch((e: ESObject) => {
      hilog.error(DOMAIN, TAG, 'probe so dynamic import failed: %{public}s', JSON.stringify(e));
    });
    // 项目负责人 最小纯 C NAPI 复现（libmini_napi.so：硬 UND napi_create_promise + NEEDED 仅 libc.so，
    // NDK clang 直编未链接 NAPI 库——预期模拟器重定位失败、真机 API26 通过，排除 Rust 工具链变量）：
    import('libmini_napi.so').then((m: ESObject) => {
      hilog.info(DOMAIN, TAG, 'mini so dynamic import ok（若出现则纯 C 形态反而通过，工单方向需改写）');
    }).catch((e: ESObject) => {
      hilog.error(DOMAIN, TAG, 'mini so dynamic import failed: %{public}s', JSON.stringify(e));
    });
    windowStage.loadContent('pages/Index', (err) => {
      if (err.code) {
        hilog.error(DOMAIN, TAG, 'loadContent failed: %{public}s', JSON.stringify(err));
        return;
      }
      hilog.info(DOMAIN, TAG, 'loadContent succeeded');
      // R-20261216-002：冷启锁闸（开关打开即上锁；Index 渲染 LockGate 全屏覆盖层拦截）。
      AppLock.lockIfEnabled(this.context);
    });
  }

  onWindowStageDestroy(): void {
    hilog.info(DOMAIN, TAG, 'onWindowStageDestroy');
  }

  onForeground(): void {
    hilog.info(DOMAIN, TAG, 'onForeground');
    // R-20261216-002：回前台重锁（后台停留超 GRACE_MS=30s 才拦，内部自判）。
    AppLock.onForeground(this.context);
  }

  onBackground(): void {
    hilog.info(DOMAIN, TAG, 'onBackground');
    // R-20261216-002：记录后台时刻（配合 onForeground 宽限判定）。
    AppLock.onBackground();
  }
}
