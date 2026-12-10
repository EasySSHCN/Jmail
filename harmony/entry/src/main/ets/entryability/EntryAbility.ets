import { AbilityConstant, UIAbility, Want } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { window } from '@kit.ArkUI';
import { JmailRepository } from '../commons/core/JmailRepository';
import { LocalePrefs } from '../commons/LocalePrefs';

const DOMAIN: number = 0x0000;
const TAG: string = 'EntryAbility';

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
    // 核心初始化（M3 W1~W2）：libjmail_core_ohos.so 加载 + JmailCore::new（06 §4.3/§4.4）。
    // dataDir = filesDir/jmail；masterPassword 不传 → 门面内存档口径（v0.1 开发降级，
    // 便携主密码 UI 通道随 W3+ 波次）。init 异步自愈：失败时 Index 侧可重试并展示错误。
    const dataDir = this.context.filesDir + '/jmail';
    AppStorage.setOrCreate('jmailDataDir', dataDir);
    JmailRepository.init(dataDir).then(() => {
      hilog.info(DOMAIN, TAG, 'JmailRepository init ok');
    }).catch((e: Error) => {
      hilog.error(DOMAIN, TAG, 'JmailRepository init failed: %{public}s', e.message);
    });
  }

  onDestroy(): void {
    hilog.info(DOMAIN, TAG, 'onDestroy');
  }

  onWindowStageCreate(windowStage: window.WindowStage): void {
    hilog.info(DOMAIN, TAG, 'onWindowStageCreate');
    // LB 探针线 ROUND2：引擎完全初始化后显式触发 NAPI 符号作用域取证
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
    // LB 最小纯 C NAPI 复现（libmini_napi.so：硬 UND napi_create_promise + NEEDED 仅 libc.so，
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
    });
  }

  onWindowStageDestroy(): void {
    hilog.info(DOMAIN, TAG, 'onWindowStageDestroy');
  }

  onForeground(): void {
    hilog.info(DOMAIN, TAG, 'onForeground');
  }

  onBackground(): void {
    hilog.info(DOMAIN, TAG, 'onBackground');
  }
}
