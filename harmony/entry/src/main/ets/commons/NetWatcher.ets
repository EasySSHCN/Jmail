/**
 * 网络状态订阅（docs/10 §5.7 离线与弱网态 用例2）。
 *
 * 职责：@kit.NetworkKit connection 订阅默认网络变化 → 回调离线布尔给 UI 壳。
 *   - 首帧：先同步探测一次（getDefaultNetSync，netId 0 = 无默认网络）；
 *   - 之后：'netAvailable' / 'netLost' 事件驱动（注册/去注册在 start/stop，避免泄漏）。
 * 失败语义：API 不可用/注册失败时不阻断 UI（保持"在线"假设，warn 留痕），
 * 只是离线芯片不出现——绝不伪造"离线"把用户挡在缓存邮件外。
 */

import { connection } from '@kit.NetworkKit';
import { BusinessError } from '@kit.BasicServicesKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'NetWatcher';

export class NetWatcher {
  private conn: connection.NetConnection | null = null;
  private onChange: (offline: boolean) => void = (offline: boolean) => {
  };

  constructor(onChange: (offline: boolean) => void) {
    this.onChange = onChange;
  }

  /** 同步探测当前是否有默认网络（netId 0 = 无）。异常按"在线"处理。 */
  static isOfflineSync(): boolean {
    try {
      const handle = connection.getDefaultNetSync();
      return handle === undefined || handle === null || handle.netId === 0;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'getDefaultNetSync failed: %{public}s', JSON.stringify(e));
      return false;
    }
  }

  start(): void {
    try {
      this.conn = connection.createNetConnection();
      this.conn.on('netAvailable', (data: connection.NetHandle) => {
        hilog.info(HILOG_DOMAIN, HILOG_TAG, 'netAvailable netId=%{public}d', data.netId);
        this.onChange(false);
      });
      this.conn.on('netLost', (data: connection.NetHandle) => {
        hilog.info(HILOG_DOMAIN, HILOG_TAG, 'netLost netId=%{public}d', data.netId);
        this.onChange(NetWatcher.isOfflineSync());
      });
      this.conn.on('netUnavailable', () => {
        hilog.info(HILOG_DOMAIN, HILOG_TAG, 'netUnavailable');
        this.onChange(true);
      });
      this.conn.register((err: BusinessError) => {
        if (err !== undefined && err !== null) {
          hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'register failed: %{public}s', JSON.stringify(err));
          return;
        }
        this.onChange(NetWatcher.isOfflineSync());
      });
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'start failed: %{public}s', JSON.stringify(e));
    }
  }

  stop(): void {
    if (this.conn === null) {
      return;
    }
    try {
      this.conn.unregister((err: BusinessError) => {
        if (err !== undefined && err !== null) {
          hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'unregister failed: %{public}s', JSON.stringify(err));
        }
      });
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'stop failed: %{public}s', JSON.stringify(e));
    }
    this.conn = null;
  }
}
