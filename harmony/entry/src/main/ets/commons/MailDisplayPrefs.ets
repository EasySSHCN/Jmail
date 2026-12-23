/**
 * 邮件聚合显示开关（R-20261221-003 · 0.8.22 批次）——鸿蒙侧。
 *
 * 纯本地偏好（preferences `mail_aggregate_enabled`，默认 true = 聚合口径现行为）：
 *   - 聚合（true）：抽屉显示「聚合收件箱」跨账户合并视图，默认进入聚合态（现行为）；
 *   - 独立（false）：抽屉隐藏聚合收件箱入口，启动/默认路由进入第一个账户（各账户独立视图）。
 * 默认值沿用现行为，待 项目负责人 终裁后仅改 DEFAULT 常量。
 * fail-silent：读失败回默认 true，不阻断启动。
 */
import { common } from '@kit.AbilityKit';
import { preferences } from '@kit.ArkData';
import { hilog } from '@kit.PerformanceAnalysisKit';

const DOMAIN: number = 0x0000;
const TAG: string = 'MailDisplayPrefs';
const STORE: string = 'jmail_display';
const KEY_AGGREGATE: string = 'mail_aggregate_enabled';
/** 默认值：true = 聚合（现行为）；项目负责人 终裁后在此单点改。 */
const DEFAULT_AGGREGATE: boolean = true;
/** R-20261221-003「会话聚合开关」：preferences `mail_thread_group_enabled`，
 *  默认 false = 逐封平铺（项目负责人 终裁口径）。区别于 KEY_AGGREGATE（账户层开关）。 */
const KEY_THREAD_GROUP: string = 'mail_thread_group_enabled';
const DEFAULT_THREAD_GROUP: boolean = false;

export class MailDisplayPrefs {
  /** 读聚合开关（fail-silent 回默认）。 */
  static async getAggregate(context: common.Context): Promise<boolean> {
    try {
      const store = await preferences.getPreferences(context, STORE);
      return await store.get(KEY_AGGREGATE, DEFAULT_AGGREGATE) as boolean;
    } catch (e) {
      hilog.debug(DOMAIN, TAG, 'getAggregate fail-silent: %{public}s', (e as Error).message);
      return DEFAULT_AGGREGATE;
    }
  }

  /** 写聚合开关（设置页接线用；fail-silent）。 */
  static async setAggregate(context: common.Context, enabled: boolean): Promise<void> {
    try {
      const store = await preferences.getPreferences(context, STORE);
      await store.put(KEY_AGGREGATE, enabled);
      await store.flush();
    } catch (e) {
      hilog.debug(DOMAIN, TAG, 'setAggregate fail-silent: %{public}s', (e as Error).message);
    }
  }

  /** 读会话聚合开关（R-20261221-003；fail-silent 回默认 false=平铺）。 */
  static async getThreadGroup(context: common.Context): Promise<boolean> {
    try {
      const store = await preferences.getPreferences(context, STORE);
      return await store.get(KEY_THREAD_GROUP, DEFAULT_THREAD_GROUP) as boolean;
    } catch (e) {
      hilog.debug(DOMAIN, TAG, 'getThreadGroup fail-silent: %{public}s', (e as Error).message);
      return DEFAULT_THREAD_GROUP;
    }
  }

  /** 写会话聚合开关（设置页接线用；fail-silent）。 */
  static async setThreadGroup(context: common.Context, enabled: boolean): Promise<void> {
    try {
      const store = await preferences.getPreferences(context, STORE);
      await store.put(KEY_THREAD_GROUP, enabled);
      await store.flush();
    } catch (e) {
      hilog.debug(DOMAIN, TAG, 'setThreadGroup fail-silent: %{public}s', (e as Error).message);
    }
  }
}
