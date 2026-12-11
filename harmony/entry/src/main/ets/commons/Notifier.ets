/**
 * 系统通知出口（M3-W4 后台收信线：docs/06 §5 通知渠道 + docs/10 §5.9 通知深链）。
 *
 * 渠道语义（鸿蒙用 slotType 表达 importance，对应 Android 渠道三级）：
 *   - 新邮件 = notificationManager.SlotType.SOCIAL_COMMUNICATION（HIGH，可响铃/横幅）
 *   - 发送失败 = SlotType.SERVICE_INFORMATION（DEFAULT，仅提示）
 *   - 同步状态 = SlotType.CONTENT_INFORMATION + LEVEL_LOW（LOW，不打扰）
 *
 * 深链：通知点击 → wantAgent(START_ABILITY) 带 parameters.jmailThreadId →
 * EntryAbility.onCreate/onNewWant 写入 AppStorage['jmailOpenThreadId'] →
 * Index 加载完列表后定位并打开该会话（见 pages/Index.ets consumePendingThread）。
 *
 * 纪律：全部系统调用 try/catch 包裹并 hilog 留痕（通知失败绝不影响收发主流程）。
 */

import { notificationManager } from '@kit.NotificationKit';
import { common, wantAgent, Want, WantAgent } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'Notifier';
/** bundleName 与 AppScope/app.json5 保持一致（通知深链回到本应用；H7 曾改 cn.jmail.app，因本机调试 profile 仍绑 com.jmail.app 出包阻断 → v0.7.1 回退，待 AGC 重签时一并切换）。 */
const BUNDLE_NAME: string = 'com.jmail.app';
const ABILITY_NAME: string = 'EntryAbility';
/**
 * 通知 id 段位（H5 / R-20261111-011）：新邮件**按会话折叠**——
 * id = ID_NEW_MAIL_BASE + threadId % NEW_MAIL_ID_SLOTS，同会话新邮件复写同一条，
 * 跨会话并存（旧实现按账户 1000+accountIndex%100 → 同账户多会话互相覆盖丢通知）。
 * 段位取 500，与失败(9001)/状态(9002) 段互不重叠。
 */
const ID_NEW_MAIL_BASE: number = 1000;
const NEW_MAIL_ID_SLOTS: number = 500;
const ID_SEND_FAILED: number = 9001;
const ID_SYNC_STATE: number = 9002;

export class Notifier {
  /** 通知权限是否已开（异常按未开处理，调用方走"未开"分支提示用户）。 */
  static async isEnabled(): Promise<boolean> {
    try {
      return await notificationManager.isNotificationEnabled();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'isNotificationEnabled failed: %{public}s', JSON.stringify(e));
      return false;
    }
  }

  /**
   * 请求通知权限（系统弹窗）。返回空串 = 已开启；非空 = 用户拒绝/系统拒绝的**原文**
   * （调用方据此显示「通知权限未开启：<原文>」，不吞错误细节）。
   */
  static async requestEnable(context: common.UIAbilityContext): Promise<string> {
    try {
      await notificationManager.requestEnableNotification(context);
      return '';
    } catch (e) {
      const msg = (e as Error).message;
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'requestEnableNotification failed: %{public}s', msg);
      return msg !== undefined && msg !== '' ? msg : JSON.stringify(e);
    }
  }

  /**
   * 新邮件通知（**按会话折叠**：同 threadId 复写同一条 id，跨会话并存不互相覆盖）。
   * titleText 由调用方按封数格式化（四语 fmt）；lockHide=true 时锁屏/通知栏只显示
   * hiddenText（隐私开关：不带主题、不带账户名）。
   */
  static async publishNewMail(threadId: number, accountLabel: string, subject: string,
    lockHide: boolean, titleText: string, hiddenText: string): Promise<void> {
    if (!(await Notifier.isEnabled())) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'skip new-mail notify: permission disabled');
      return;
    }
    const title = lockHide ? hiddenText : titleText;
    const text = lockHide ? hiddenText : `${accountLabel} · ${subject}`;
    await Notifier.publish({
      id: Notifier.newMailId(threadId),
      slotType: notificationManager.SlotType.SOCIAL_COMMUNICATION,
      title: title,
      text: text,
      threadId: threadId
    });
  }

  /** 会话通知 id（threadId<0 = 无会话上下文 → 退回槽位 0，不抛错）。 */
  static newMailId(threadId: number): number {
    const slot = threadId >= 0 ? threadId % NEW_MAIL_ID_SLOTS : 0;
    return ID_NEW_MAIL_BASE + slot;
  }

  /** 发送失败通知（DEFAULT 级；文案=核心错误原文，不加工）。 */
  static async publishSendFailed(title: string, detail: string): Promise<void> {
    if (!(await Notifier.isEnabled())) {
      return;
    }
    await Notifier.publish({
      id: ID_SEND_FAILED,
      slotType: notificationManager.SlotType.SERVICE_INFORMATION,
      title: title,
      text: detail,
      threadId: -1
    });
  }

  /** 同步状态通知（LOW 级，失败时提示；成功不发，避免打扰）。 */
  static async publishSyncState(title: string, detail: string): Promise<void> {
    if (!(await Notifier.isEnabled())) {
      return;
    }
    await Notifier.publish({
      id: ID_SYNC_STATE,
      slotType: notificationManager.SlotType.CONTENT_INFORMATION,
      title: title,
      text: detail,
      threadId: -1
    });
  }

  /** 撤销某个会话的新邮件通知（打开会话后清掉；H5 起 id 按 threadId，与 publishNewMail 同源）。 */
  static async cancelNewMail(threadId: number): Promise<void> {
    try {
      await notificationManager.cancel(Notifier.newMailId(threadId));
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'cancelled id=%{public}d thread=%{public}d',
        Notifier.newMailId(threadId), threadId);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'cancel failed: %{public}s', JSON.stringify(e));
    }
  }

  /** 统一发布（内部：构造 wantAgent 深链 + NotificationRequest）。 */
  private static async publish(p: NotifyPayload): Promise<void> {
    try {
      // slotType 是 @ohos.notification 的旧字段（枚举来自另一份 d.ts，跨模块不可赋值）；
      // 新字段 notificationSlotType 才用 notificationManager.SlotType —— 统一走新字段。
      const request: notificationManager.NotificationRequest = {
        id: p.id,
        notificationSlotType: p.slotType,
        content: {
          notificationContentType: notificationManager.ContentType.NOTIFICATION_CONTENT_BASIC_TEXT,
          normal: {
            title: p.title,
            text: p.text
          }
        }
      };
      if (p.threadId >= 0) {
        const agent: WantAgent | undefined = await Notifier.buildAgent(p.threadId);
        if (agent !== undefined) {
          request.wantAgent = agent;
        }
      }
      await notificationManager.publish(request);
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'published id=%{public}d', p.id);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'publish failed: %{public}s', JSON.stringify(e));
    }
  }

  /** 深链 wantAgent：点击通知拉起 EntryAbility 并携带 jmailThreadId。 */
  static async buildAgent(threadId: number): Promise<WantAgent | undefined> {
    try {
      const params: Record<string, Object> = { 'jmailThreadId': threadId };
      const want: Want = {
        bundleName: BUNDLE_NAME,
        abilityName: ABILITY_NAME,
        parameters: params
      };
      const info: wantAgent.WantAgentInfo = {
        wants: [want],
        actionType: wantAgent.OperationType.START_ABILITY,
        requestCode: threadId,
        actionFlags: [wantAgent.WantAgentFlags.UPDATE_PRESENT_FLAG]
      };
      return await wantAgent.getWantAgent(info);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'getWantAgent failed: %{public}s', JSON.stringify(e));
      return undefined;
    }
  }
}

/** 发布载荷（内部结构体，避免多参传递散乱）。 */
class NotifyPayload {
  id: number = 0;
  slotType: notificationManager.SlotType = notificationManager.SlotType.SOCIAL_COMMUNICATION;
  title: string = '';
  text: string = '';
  threadId: number = -1;
}
