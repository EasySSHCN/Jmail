/**
 * 匿名设备统计上报接线（R-20261214-004 · 0.8.22 批次）——鸿蒙侧。
 *
 * 红线（Jmail/AGENTS.md §3.2）：UI/壳层零协议——本对象只调 NAPI 封装的
 * statsReportEvent / statsFlush / statsSetEnabled（core stats.rs 原语），网络、加密、
 * 退避、离线排队全部在 core 实现；fail-silent：任何异常吞掉只留 hilog。
 *
 * 采集白名单（与 core stats.rs / website api/stats 三侧一致）：
 * 仅 客户端类型 / 软件版本 / 系统架构 / 系统语言代码 / 启动次数 / 首次上报。
 * **禁采集**：任何个人数据、邮件内容、账户地址、服务器配置。匿名 ID 由 core 本地随机生成。
 *
 * 开关：preferences `stats_enabled`（默认 true = 匿名聚合口径，待隐私政策终裁）。
 *
 * 注：直连 `libjmail_core_ohos.so` 而非经 JmailRepository——后者由并行线在改（禁冲突）；
 * 这里只新增 stats 导出面的本地镜像类型（形状与 libjmail_core_ohos.d.ts 一致）。
 */
import { common, bundleManager } from '@kit.AbilityKit';
import { preferences } from '@kit.ArkData';
import { i18n } from '@kit.LocalizationKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import jmailNative from 'libjmail_core_ohos.so';

const DOMAIN: number = 0x0000;
const TAG: string = 'JmailStats';
const STORE: string = 'jmail_stats';
const KEY_ENABLED: string = 'stats_enabled';
const KEY_LAUNCHES: string = 'launch_count';
const KEY_FIRST_SEEN: string = 'first_seen';

/** stats 导出面本地镜像（与 libjmail_core_ohos.d.ts 一字不差；缺符号时调用 reject 被 catch）。 */
interface StatsNativeApi {
  statsSetEnabled(enabled: boolean): Promise<string>;
  statsReportEvent(fieldPairs: string[]): Promise<boolean>;
  statsFlush(): Promise<number>;
}

const statsNative = jmailNative as Object as StatsNativeApi;

export class StatsReport {
  /** core 就绪后调用（EntryAbility onCreate 成功路径）；幂等、fail-silent。 */
  static async onCoreReady(context: common.Context): Promise<void> {
    try {
      const store = await preferences.getPreferences(context, STORE);
      const enabled = await store.get(KEY_ENABLED, true) as boolean;
      await statsNative.statsSetEnabled(enabled);
      if (!enabled) {
        return; // 关闭态：不记事件、不外发
      }
      const launches = (await store.get(KEY_LAUNCHES, 0) as number) + 1;
      let firstSeen = await store.get(KEY_FIRST_SEEN, '') as string;
      if (firstSeen === '') {
        const d = new Date();
        firstSeen = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
      }
      await store.put(KEY_LAUNCHES, launches);
      await store.put(KEY_FIRST_SEEN, firstSeen);
      await store.flush();
      let version = '';
      try {
        const info = await bundleManager.getBundleInfoForSelf(bundleManager.BundleFlag.GET_BUNDLE_INFO_DEFAULT);
        version = info.versionName;
      } catch (e) {
        hilog.debug(DOMAIN, TAG, 'versionName read fail: %{public}s', (e as Error).message);
      }
      let lang = '';
      try {
        lang = i18n.System.getAppPreferredLanguage();
      } catch (e) {
        hilog.debug(DOMAIN, TAG, 'lang read fail: %{public}s', (e as Error).message);
      }
      await statsNative.statsReportEvent([
        '客户端类型', 'harmony',
        '软件版本', version,
        '系统语言代码', lang,
        '启动次数', String(launches),
        '首次上报', firstSeen,
      ]);
      await statsNative.statsFlush(); // 12h 去抖 + 退避在 core 内；失败静默
    } catch (e) {
      hilog.debug(DOMAIN, TAG, 'stats fail-silent: %{public}s', (e as Error).message);
    }
  }

  /** 开关读写（设置页接线用；关闭立即清空队列零外发）。 */
  static async setEnabled(context: common.Context, enabled: boolean): Promise<void> {
    try {
      const store = await preferences.getPreferences(context, STORE);
      await store.put(KEY_ENABLED, enabled);
      await store.flush();
      await statsNative.statsSetEnabled(enabled);
    } catch (e) {
      hilog.debug(DOMAIN, TAG, 'setEnabled fail-silent: %{public}s', (e as Error).message);
    }
  }

  static async isEnabled(context: common.Context): Promise<boolean> {
    try {
      const store = await preferences.getPreferences(context, STORE);
      return await store.get(KEY_ENABLED, true) as boolean;
    } catch (e) {
      return true;
    }
  }
}
