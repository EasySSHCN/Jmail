import { AbilityConstant, UIAbility, Want } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { window } from '@kit.ArkUI';
import { JmailRepository } from '../commons/core/JmailRepository';

const DOMAIN: number = 0x0000;
const TAG: string = 'EntryAbility';

/**
 * Jmail（捷妹儿）HAP 入口 Ability（Stage 模型，D-11）。
 * 架构红线 2（AGENTS.md）：一切数据经 commons/core（NAPI 封装）访问 Rust 核心；UI 层零协议零 SQL。
 */
export default class EntryAbility extends UIAbility {
  onCreate(want: Want, launchParam: AbilityConstant.LaunchParam): void {
    hilog.info(DOMAIN, TAG, 'onCreate');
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
