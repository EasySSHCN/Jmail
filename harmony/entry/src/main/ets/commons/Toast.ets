/**
 * 轻量 toast（§4 #16：底部居中 pill，导航条上方）。
 *
 * 统一出口的理由：M3-W3 之前多处 catch 里既无 toast 也无状态上报（空 catch 吞异常），
 * 现全部改为「错误原文上浮」——本文件是 UI 侧唯一 toast 调用点，便于后续换自定义提示条。
 *
 * 实现：走 UIContext.getPromptAction()（API 12+ 推荐路径；旧的模块级 promptAction.showToast
 * 已废弃，编译告警）。UIContext 由宿主页面在 aboutToAppear 调 bindToastContext 注入；
 * 未注入（如扩展进程）时只 hilog 留痕，不抛错、不打断业务。
 * 失败静默（提示失败不得再抛异常打断业务动线），仅 hilog 留痕。
 */

import { UIContext } from '@kit.ArkUI';
import { hilog } from '@kit.PerformanceAnalysisKit';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'Toast';
const TOAST_DURATION: number = 2600;

/** 宿主注入的 UIContext（页面 aboutToAppear 调用一次即可）。 */
let hostUiContext: UIContext | null = null;

/** 绑定 UIContext（幂等；页面重建时覆盖为最新实例）。 */
export function bindToastContext(ui: UIContext): void {
  hostUiContext = ui;
}

export function toast(message: string): void {
  if (message === '') {
    return;
  }
  if (hostUiContext === null) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'toast without UIContext: %{public}s', message);
    return;
  }
  try {
    hostUiContext.getPromptAction().showToast({ message: message, duration: TOAST_DURATION });
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'showToast failed: %{public}s', JSON.stringify(e));
  }
}
