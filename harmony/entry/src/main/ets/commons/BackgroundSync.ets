/**
 * 后台收信（M3-W4：docs/06 §5 三层调度落地）。
 *
 * 三层：
 *   ① 前台长时任务：同步期间 backgroundTaskManager.startBackgroundRunning(DATA_TRANSFER)
 *      —— 系统常驻通知「正在收取邮件」，同步结束 stopBackgroundRunning（06 §5.2）。
 *   ② 周期兜底：workScheduler 重复任务（isRepeat/isPersisted/ANY 网络）→
 *      SyncWorkAbility（WorkSchedulerExtensionAbility）拉起并跑一次 syncAccount。
 *   ③ IDLE 实时（core startIdle 一旦导出即用；未导出时由 JmailRepository 降级 60s 轮询）。
 *
 * 权限：KEEP_BACKGROUND_RUNNING（module.json5 已声明）+ ability backgroundModes=["dataTransfer"]。
 * 纪律：全部系统调用 try/catch + hilog，失败只降级不抛给 UI。
 */

import { backgroundTaskManager, workScheduler } from '@kit.BackgroundTasksKit';
import { common, wantAgent, Want, WantAgent } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'BackgroundSync';
/** 与 AppScope/app.json5 一致（H7 / R-20261211-022：曾改 cn.jmail.app（docs/06 §272 权威），因本机调试 profile 未重签致 SignHap 阻断 → v0.7.1 回退 com.jmail.app，待 AGC 重签一并切换）。 */
const BUNDLE_NAME: string = 'com.jmail.app';
/** module.json5 extensionAbilities 里声明的 WorkSchedulerExtensionAbility 名称。 */
const WORK_ABILITY: string = 'SyncWorkAbility';
const WORK_ID: number = 4201;
/** 系统 repeatCycleTime 下限 20 分钟（15 分钟档按此归一，见 syncIntervalNote）。 */
const MIN_CYCLE_MIN: number = 20;

export class BackgroundSync {
  private static longTaskRunning: boolean = false;

  /** 前台长时任务是否在跑（UI 可据此显示状态）。 */
  static isRunning(): boolean {
    return BackgroundSync.longTaskRunning;
  }

  /** 周期兜底实际生效间隔（分钟）：低于系统下限按 20 归一。 */
  static effectiveInterval(minutes: number): number {
    return minutes < MIN_CYCLE_MIN ? MIN_CYCLE_MIN : minutes;
  }

  /**
   * 启动前台长时任务（DATA_TRANSFER）。已启动则幂等返回 true。
   * 失败（权限/系统限制）如实返回 false，调用方只提示不阻断同步。
   */
  static async startLongTask(context: common.UIAbilityContext): Promise<boolean> {
    if (BackgroundSync.longTaskRunning) {
      return true;
    }
    try {
      const agent: WantAgent | undefined = await BackgroundSync.buildTaskAgent();
      if (agent === undefined) {
        return false;
      }
      await backgroundTaskManager.startBackgroundRunning(context,
        backgroundTaskManager.BackgroundMode.DATA_TRANSFER, agent);
      BackgroundSync.longTaskRunning = true;
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'continuous task started (DATA_TRANSFER)');
      return true;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'startBackgroundRunning failed: %{public}s', JSON.stringify(e));
      return false;
    }
  }

  /** 停止长时任务（同步结束 / 页面销毁 / 设置关闭实时收信）。 */
  static async stopLongTask(context: common.UIAbilityContext): Promise<void> {
    if (!BackgroundSync.longTaskRunning) {
      return;
    }
    try {
      await backgroundTaskManager.stopBackgroundRunning(context);
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'continuous task stopped');
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'stopBackgroundRunning failed: %{public}s', JSON.stringify(e));
    }
    BackgroundSync.longTaskRunning = false;
  }

  /** 注册/更新周期兜底任务（重复 + 持久化 + 任意网络）。 */
  static async schedulePeriodic(minutes: number): Promise<boolean> {
    const cycle = BackgroundSync.effectiveInterval(minutes) * 60 * 1000;
    const work: workScheduler.WorkInfo = {
      workId: WORK_ID,
      bundleName: BUNDLE_NAME,
      abilityName: WORK_ABILITY,
      isRepeat: true,
      repeatCycleTime: cycle,
      isPersisted: true,
      networkType: workScheduler.NetworkType.NETWORK_TYPE_ANY
    };
    try {
      await workScheduler.startWork(work);
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'workScheduler started: cycle=%{public}d ms', cycle);
      return true;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'workScheduler.startWork failed: %{public}s', JSON.stringify(e));
      return false;
    }
  }

  /** 取消周期兜底任务（关闭实时收信/周期同步时）。 */
  static async cancelPeriodic(): Promise<boolean> {
    const work: workScheduler.WorkInfo = {
      workId: WORK_ID,
      bundleName: BUNDLE_NAME,
      abilityName: WORK_ABILITY
    };
    try {
      await workScheduler.stopWork(work, true);
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'workScheduler stopped');
      return true;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'workScheduler.stopWork failed: %{public}s', JSON.stringify(e));
      return false;
    }
  }

  /** 长时任务需要的 WantAgent（点击常驻通知回到本应用主界面；无会话深链）。 */
  private static async buildTaskAgent(): Promise<WantAgent | undefined> {
    try {
      const params: Record<string, Object> = { 'jmailFromTask': true };
      const want: Want = {
        bundleName: BUNDLE_NAME,
        abilityName: 'EntryAbility',
        parameters: params
      };
      const info: wantAgent.WantAgentInfo = {
        wants: [want],
        actionType: wantAgent.OperationType.START_ABILITY,
        requestCode: 0,
        actionFlags: [wantAgent.WantAgentFlags.UPDATE_PRESENT_FLAG]
      };
      return await wantAgent.getWantAgent(info);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'task getWantAgent failed: %{public}s', JSON.stringify(e));
      return undefined;
    }
  }
}
