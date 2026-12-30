/**
 * 账号拖拽排序偏好持久化（Harmony Preferences，参考 MailDisplayPrefs / LocalePrefs 写法）。
 *
 * 存储：@kit.ArkData preferences，库名 jmail_account_order，键 accountOrderV1，
 * 值为 accountId 顺序的 JSON 数组（如 "[3,1,2]"）。
 * fail-silent：读失败回空顺序（等价于按核心返回顺序），写失败只留痕、不阻断 UI；
 * 每次保存前经 mergeAccountOrder 过滤已删除/重复 id，避免脏 id 长期残留。
 */
import { common } from '@kit.AbilityKit';
import { preferences } from '@kit.ArkData';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { mergeAccountOrder, parseAccountOrder, sameAccountOrder, serializeAccountOrder } from './AccountOrder';

const DOMAIN: number = 0x0000;
const TAG: string = 'AccountOrderPrefs';
const STORE: string = 'jmail_account_order';
const KEY_ORDER: string = 'accountOrderV1';

export class AccountOrderPrefs {
  /** 读取已保存的 accountId 顺序（无记录/损坏 → []）。 */
  static async getOrder(context: common.Context): Promise<number[]> {
    try {
      const store = await preferences.getPreferences(context, STORE);
      const raw = await store.get(KEY_ORDER, '') as string;
      return parseAccountOrder(typeof raw === 'string' ? raw : '');
    } catch (e) {
      hilog.debug(DOMAIN, TAG, 'getOrder fail-silent: %{public}s', (e as Error).message);
      return [];
    }
  }

  /** 保存 accountId 顺序（先过滤非法/重复 id；fail-silent）。 */
  static async saveOrder(context: common.Context, order: number[]): Promise<void> {
    try {
      const store = await preferences.getPreferences(context, STORE);
      await store.put(KEY_ORDER, serializeAccountOrder(order));
      await store.flush();
    } catch (e) {
      hilog.debug(DOMAIN, TAG, 'saveOrder fail-silent: %{public}s', (e as Error).message);
    }
  }

  /**
   * 按实际账号列表解析生效顺序：读取保存顺序 → 合并（保存顺序优先、新账号追加末尾、删除 id 剔除）。
   * 合并结果与保存顺序不同（含删除账号的 id 被清理、新账号追加）时写回清理后的顺序。
   */
  static async resolveOrder(context: common.Context, actualIds: number[]): Promise<number[]> {
    const saved = await AccountOrderPrefs.getOrder(context);
    const merged = mergeAccountOrder(saved, actualIds);
    if (!sameAccountOrder(saved, merged)) {
      await AccountOrderPrefs.saveOrder(context, merged);
    }
    return merged;
  }
}
