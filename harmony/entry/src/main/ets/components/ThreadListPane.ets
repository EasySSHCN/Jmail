/**
 * 会话列表窗格（docs/10 §2.1 邮箱 Tab 主体 / §4 #4-#6/#12 组件映射 / §5.1 手势 / §5.2 批量）。
 *
 * 开发阶段 真实化范围：
 *   - 虚拟化：ForEach → LazyForEach + IDataSource（ThreadDataSource），触底分页（onReachEnd）
 *     与下拉刷新（Refresh）由宿主 Index 提供数据回调；
 *   - 手势：左滑归档（success 底）/ 右滑删除（danger 底）+ 长按 350ms 进入多选（§5.1）；
 *   - 批量条（§5.2）：全选本页 / 已读 / 未读 / 星标 / 归档 / 删除 / 移动 / 取消；
 *   - 顶栏 ⋯ 菜单：标记已读/未读、归档、删除、移动、星标（全部真实调用，无空回调）；
 *   - 离线态（§5.7）：离线常驻 warning 芯片；
 *   - 空态四类（§4 #21）：无账户 / 无网络 / 空文件夹 / 搜索无结果；
 *   - 聚合收件箱行内账户色标（AccountDto.color）。
 *
 * ThreadListView：lg 三栏形态的纯列表列复用（无 ☰/FAB；expanded 无 Tab 语义 docs/10 §11）。
 * 数据一律经 commons/core（NAPI）真数据注入；本组件零协议零 SQL（项目工程规范 架构规范 2）。
 */

import { hilog } from '@kit.PerformanceAnalysisKit';
import { ThreadItem } from '../model/MailModels';

const LIST_HEADER_H: number = 44;
const SWIPE_ACTION_W: number = 88;
/** 列表密度「紧凑」档行高（72 − 8 = 一档），DESIGN.md 桌面行 64px 同口径；
 *  待 tokens 增补 mobile.threadRowHeightCompact 后替换（已报 lead）。 */
/** 紧凑档行高走 token（tokens v0.2.x mobile.threadRowHeightCompact = 64px）。 */
const COMPACT_ROW_H: Length = $r('app.float.mobile_thread_row_height_compact');
/** 字号「大」档缩放（docs/10 §7-3：1.15x 不破版）。 */
const FONT_SCALE_LARGE: number = 1.15;
/** 空态图标尺寸（品牌 logo 灰阶，§1.2-6 品牌区不得整串改写）。 */
const EMPTY_ICON: number = 64;

/**
 * LazyForEach 数据源（虚拟列表 + 分页追加）。
 * 宿主 Index 持有唯一实例：账户/文件夹切换时 setAll，触底分页时 appendAll，
 * 单行标志变化（星标/已读）时 updateAt —— 一条实例贯穿 sm/md/lg 三形态，切换不丢滚动状态。
 */
export class ThreadDataSource implements IDataSource {
  private items: ThreadItem[] = [];
  private listeners: DataChangeListener[] = [];

  totalCount(): number {
    return this.items.length;
  }

  getData(index: number): ThreadItem {
    return this.items[index];
  }

  registerDataChangeListener(listener: DataChangeListener): void {
    if (this.listeners.indexOf(listener) < 0) {
      this.listeners.push(listener);
    }
  }

  unregisterDataChangeListener(listener: DataChangeListener): void {
    const idx = this.listeners.indexOf(listener);
    if (idx >= 0) {
      this.listeners.splice(idx, 1);
    }
  }

  /** 全量替换（首屏/刷新/账户切换）。 */
  setAll(items: ThreadItem[]): void {
    this.items = items;
    for (const l of this.listeners) {
      l.onDataReloaded();
    }
  }

  /** 追加一页（触底分页）；逐条 onDataAdd 保留已渲染项。 */
  appendAll(items: ThreadItem[]): void {
    if (items.length === 0) {
      return;
    }
    const start = this.items.length;
    for (let i = 0; i < items.length; i++) {
      this.items.push(items[i]);
    }
    for (const l of this.listeners) {
      for (let i = 0; i < items.length; i++) {
        l.onDataAdd(start + i);
      }
    }
  }

  /** 单行刷新（星标/已读态变化，不做整表重载）。 */
  updateAt(index: number, item: ThreadItem): void {
    if (index < 0 || index >= this.items.length) {
      return;
    }
    this.items[index] = item;
    for (const l of this.listeners) {
      l.onDataChange(index);
    }
  }

  snapshot(): ThreadItem[] {
    return this.items;
  }
}

/** 会话列表窗格（compact 单栏 / medium 左栏）。 */
@ComponentV2
export struct ThreadListPane {
  @Param title: ResourceStr = $r('app.string.top_bar_title_inbox');
  @Param ds: ThreadDataSource = new ThreadDataSource();
  /** 行数镜像（@Param 变更驱动空态/刷新态重算；ds 内部变化只驱动 LazyForEach）。 */
  @Param rowCount: number = 0;
  @Param selectedIndex: number = -1;
  @Param compact: boolean = true;
  @Param syncState: string = 'idle';
  @Param syncText: string = '';
  /** 离线（§5.7：离线常驻 warning 芯片，点击开解释）。 */
  @Param offline: boolean = false;
  /** 空态类别：'' | 'noAccount' | 'offline' | 'folder'（搜索页自管）。 */
  @Param emptyKind: string = '';
  @Param refreshing: boolean = false;
  @Param loadingMore: boolean = false;
  @Param hasMore: boolean = false;
  /** 首屏加载中（与空态互斥；避免冷启时"暂无邮件"闪一下）。 */
  @Param listLoading: boolean = false;
  /** 列表手势开关（外观页 list_gestures_enabled；关掉后行不响应 swipe）。 */
  @Param gesturesEnabled: boolean = true;
  @Param selecting: boolean = false;
  @Param checkedIds: number[] = [];
  @Param fontLarge: boolean = false;
  @Param densityCompact: boolean = false;
  /** 聚合收件箱：行内显示账户色标（§4 #3 色标语义平移）。 */
  @Param showAccountDot: boolean = false;

  @Param onSelect: (idx: number) => void = (idx: number) => {
  };
  @Param onCompose: () => void = () => {
  };
  /** 无账户空态的引导动作（推账户向导；与 FAB 撰写语义区分，绝不复用成"撰写"）。 */
  @Param onAddAccount: () => void = () => {
  };
  @Param onToggleDrawer: () => void = () => {
  };
  @Param onOpenSearch: () => void = () => {
  };
  @Param onSync: () => void = () => {
  };
  @Param onRefresh: () => void = () => {
  };
  @Param onReachEnd: () => void = () => {
  };
  @Param onArchive: (idx: number) => void = (idx: number) => {
  };
  @Param onDelete: (idx: number) => void = (idx: number) => {
  };
  @Param onLongPress: (idx: number) => void = (idx: number) => {
  };
  @Param onToggleCheck: (idx: number) => void = (idx: number) => {
  };
  @Param onMenuAction: (action: string) => void = (action: string) => {
  };
  @Param onBatchAction: (action: string) => void = (action: string) => {
  };
  @Param onExitSelect: () => void = () => {
  };

  private isChecked(idx: number): boolean {
    return this.checkedIds.indexOf(idx) >= 0;
  }

  /** 资源字符串（含 %1$s 占位符）解析：模板串插值必须先转成实际文案。 */
  private resStr(res: Resource, ...args: string[]): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id, ...args);
    } catch (err) {
      // 资源读取失败（resId 非法等）：绝不抛给 UI，留痕后回空串
      hilog.warn(0x0000, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  /** 左滑归档动作区（success 底白图标，§5.1）。 */
  @Builder
  archiveArea(idx: number) {
    Column({ space: 2 }) {
      Text('📥')
        .fontSize(20)
        .fontColor($r('app.color.c_on_brand'))
      Text($r('app.string.read_action_archive'))
        .fontSize(12)
        .fontColor($r('app.color.c_on_brand'))
        .maxLines(1)
    }
    .width(SWIPE_ACTION_W)
    .height('100%')
    .justifyContent(FlexAlign.Center)
    .backgroundColor($r('app.color.c_success'))
    .accessibilityText(this.resStr($r('app.string.read_action_archive')))
    .onClick(() => this.onArchive(idx))
  }

  /** 右滑删除动作区（danger 底白图标；统一走撤销模式，§5.1/§5.6）。 */
  @Builder
  deleteArea(idx: number) {
    Column({ space: 2 }) {
      Text('🗑')
        .fontSize(20)
        .fontColor($r('app.color.c_on_brand'))
      Text($r('app.string.read_action_delete'))
        .fontSize(12)
        .fontColor($r('app.color.c_on_brand'))
        .maxLines(1)
    }
    .width(SWIPE_ACTION_W)
    .height('100%')
    .justifyContent(FlexAlign.Center)
    .backgroundColor($r('app.color.c_danger'))
    .accessibilityText(this.resStr($r('app.string.read_action_delete')))
    .onClick(() => this.onDelete(idx))
  }

  /** 顶栏 ⋯ 菜单（标记已读/未读、归档、删除、移动、星标——全部真实调用）。 */
  @Builder
  moreMenu() {
    Menu() {
      MenuItem({ content: $r('app.string.menu_mark_read') })
        .onClick(() => this.onMenuAction('markRead'))
      MenuItem({ content: $r('app.string.menu_mark_unread') })
        .onClick(() => this.onMenuAction('markUnread'))
      MenuItem({ content: $r('app.string.menu_star') })
        .onClick(() => this.onMenuAction('star'))
      MenuItem({ content: $r('app.string.read_action_archive') })
        .onClick(() => this.onMenuAction('archive'))
      MenuItem({ content: $r('app.string.menu_move') })
        .onClick(() => this.onMenuAction('move'))
      MenuItem({ content: $r('app.string.read_action_delete') })
        .onClick(() => this.onMenuAction('delete'))
    }
  }

  /** 批量操作条（§5.2：固定动作 + 计数左端；surface 底 + 顶部 1px border）。 */
  @Builder
  batchBar() {
    Column() {
      Divider()
        .color($r('app.color.c_border'))
        .strokeWidth(1)
      Row({ space: 4 }) {
        Text(this.resStr($r('app.string.batch_selected_fmt'), `${this.checkedIds.length}`))
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .maxLines(1)
        Blank()
        Text($r('app.string.common_close'))
          .fontSize(12)
          .fontColor($r('app.color.c_primary'))
          .height($r('app.float.mobile_touch_target_min'))
          .padding({ left: 8, right: 8 })
          .textAlign(TextAlign.Center)
          .onClick(() => this.onExitSelect())
      }
      .width('100%')
      .padding({ left: $r('app.float.mobile_gutter_edge'), right: 8 })

      Row() {
        this.batchBtn('selectPage', $r('app.string.batch_select_page'), '✓')
        this.batchBtn('read', $r('app.string.batch_read'), '✉')
        this.batchBtn('unread', $r('app.string.batch_unread'), '◌')
        this.batchBtn('star', $r('app.string.batch_star'), '★')
        this.batchBtn('archive', $r('app.string.read_action_archive'), '📥')
        this.batchBtn('delete', $r('app.string.read_action_delete'), '🗑')
        this.batchBtn('move', $r('app.string.common_move'), '➜')
      }
      .width('100%')
    }
    .width('100%')
    .backgroundColor($r('app.color.c_surface'))
  }

  @Builder
  batchBtn(action: string, label: ResourceStr, icon: string) {
    Column({ space: 2 }) {
      Text(icon)
        .fontSize(18)
        .fontColor($r('app.color.c_text'))
      Text(label)
        .fontSize(12)
        .fontColor($r('app.color.c_text_secondary'))
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
    }
    .justifyContent(FlexAlign.Center)
    .layoutWeight(1)
    .height($r('app.float.mobile_batch_bar_height'))
    .constraintSize({ minHeight: $r('app.float.mobile_touch_target_min') })
    .onClick(() => this.onBatchAction(action))
  }

  /** 单行内容（ListItem 内统一渲染入口；手势开/关两分支共用，避免重复一份行构建）。 */
  @Builder
  rowContent(item: ThreadItem, idx: number) {
    ThreadRow({
      item: item,
      idx: idx,
      selected: this.selectedIndex === idx,
      checked: this.isChecked(idx),
      selecting: this.selecting,
      compact: this.compact,
      fontLarge: this.fontLarge,
      densityCompact: this.densityCompact,
      showAccountDot: this.showAccountDot,
      onOpen: (threadId: number): void => this.handleOpenByThread(threadId),
      onLongPress: (i: number): void => this.onLongPress(i)
    })
  }

  build() {
    Stack({ alignContent: Alignment.BottomEnd }) {
      Column() {
        // 顶栏 56vp（mobile.top_bar_height）：☰ / 标题 / 搜索 / 同步 / ⋯
        Row({ space: 4 }) {
          Text('☰')
            .fontSize(22)
            .width($r('app.float.mobile_touch_target_min'))
            .height($r('app.float.mobile_touch_target_min'))
            .textAlign(TextAlign.Center)
            .fontColor($r('app.color.c_text'))
            .accessibilityText(this.resStr($r('app.string.drawer_accounts')))
            .onClick(() => this.onToggleDrawer())
          Text(this.title)
            .fontSize(16)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
            .layoutWeight(1)
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          Text('🔍')
            .fontSize(18)
            .width($r('app.float.mobile_touch_target_min'))
            .height($r('app.float.mobile_touch_target_min'))
            .textAlign(TextAlign.Center)
            .fontColor($r('app.color.c_text'))
            .accessibilityText(this.resStr($r('app.string.search_title')))
            .onClick(() => this.onOpenSearch())
          Text('⟳')
            .fontSize(18)
            .width($r('app.float.mobile_touch_target_min'))
            .height($r('app.float.mobile_touch_target_min'))
            .textAlign(TextAlign.Center)
            .fontColor($r('app.color.c_text'))
            .accessibilityText(this.resStr($r('app.string.sync_chip_syncing')))
            .onClick(() => this.onSync())
          Text('⋯')
            .fontSize(18)
            .width($r('app.float.mobile_touch_target_min'))
            .height($r('app.float.mobile_touch_target_min'))
            .textAlign(TextAlign.Center)
            .fontColor($r('app.color.c_text'))
            .accessibilityText(this.resStr($r('app.string.menu_more')))
            .bindMenu(this.moreMenu())
        }
        .width('100%')
        .height($r('app.float.mobile_top_bar_height'))
        .padding({ left: 4, right: 4 })
        .backgroundColor($r('app.color.c_surface'))

        // 状态芯片行（§4-12 / §5.7）：离线 > 同步失败 > 同步中，同一时刻只渲染一行，idle 不占位
        if (this.offline) {
          Row({ space: 6 }) {
            Text('!')
              .fontSize(12)
              .fontColor($r('app.color.c_on_brand'))
              .backgroundColor($r('app.color.c_warning'))
              .borderRadius($r('app.float.r_pill'))
              .width(14)
              .height(14)
              .textAlign(TextAlign.Center)
            Text($r('app.string.offline_chip'))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .maxLines(1)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
          }
          .width('100%')
          .height($r('app.float.mobile_sync_chip_height'))
          .constraintSize({ minHeight: $r('app.float.mobile_touch_target_min') })
          .padding({ left: 16 })
          .backgroundColor($r('app.color.c_surface'))
          .onClick(() => this.onSync())
        } else if (this.syncState === 'syncing') {
          Row({ space: 6 }) {
            Text('◌')
              .fontSize(12)
              .fontColor($r('app.color.c_primary'))
            Text(this.syncText !== '' ? this.syncText : $r('app.string.sync_chip_syncing'))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .maxLines(1)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
          }
          .width('100%')
          .height($r('app.float.mobile_sync_chip_height'))
          .padding({ left: 16 })
          .backgroundColor($r('app.color.c_surface'))
        } else if (this.syncState === 'failed') {
          Row({ space: 6 }) {
            Text('!')
              .fontSize(12)
              .fontColor($r('app.color.c_on_brand'))
              .backgroundColor($r('app.color.c_warning'))
              .borderRadius($r('app.float.r_pill'))
              .width(14)
              .height(14)
              .textAlign(TextAlign.Center)
            Text(this.syncText)
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .maxLines(1)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
          }
          .width('100%')
          .height($r('app.float.mobile_sync_chip_height'))
          .constraintSize({ minHeight: $r('app.float.mobile_touch_target_min') })
          .padding({ left: 16 })
          .backgroundColor($r('app.color.c_surface'))
          .onClick(() => this.onSync())
        }

        Divider()
          .color($r('app.color.c_border'))
          .strokeWidth(1)

        // 列表主体：加载态 / 空态四类 / 虚拟列表 + 下拉刷新 + 触底分页
        if (this.rowCount === 0 && this.listLoading) {
          Column({ space: 8 }) {
            LoadingProgress()
              .width(28)
              .height(28)
              .color($r('app.color.c_primary'))
            Text($r('app.string.common_loading'))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
          }
          .width('100%')
          .layoutWeight(1)
          .justifyContent(FlexAlign.Center)
          .backgroundColor($r('app.color.c_bg'))
        } else if (this.rowCount === 0) {
          EmptyStateColumn({
            title: this.emptyTitle(),
            note: this.emptyNote(),
            actionLabel: this.emptyActionLabel(),
            onAction: (): void => this.handleEmptyAction()
          })
        } else {
          Refresh({ refreshing: this.refreshing }) {
            List({ space: 0 }) {
              LazyForEach(this.ds, (item: ThreadItem, idx: number) => {
                // 列表手势开关（外观页「列表手势」；关掉后行不响应左右滑，
                // 归档/删除仍可从长按多选与 ⋯ 菜单完成 —— docs/10 §5.1 无障碍冗余）
                if (this.gesturesEnabled) {
                  ListItem() {
                    this.rowContent(item, idx)
                  }
                  .swipeAction({ end: this.archiveArea(idx), start: this.deleteArea(idx) })
                } else {
                  ListItem() {
                    this.rowContent(item, idx)
                  }
                }
              }, (item: ThreadItem, idx: number) => item.threadId >= 0 ? `th-${item.threadId}` : `th-demo-${idx}`)
            }
            .width('100%')
            .height('100%')
            .backgroundColor($r('app.color.c_surface'))
            .divider({
              strokeWidth: 1,
              color: $r('app.color.c_border'),
              startMargin: 64,
              endMargin: 24
            })
            .scrollBar(BarState.Auto)
            .onReachEnd(() => this.onReachEnd())
          }
          .width('100%')
          .layoutWeight(1)
          .onRefreshing(() => {
            this.onRefresh();
          })

          // 分页脚（列表外固定行：加载更多 / 已到末尾；避免 LazyForEach 与静态 ListItem 混用）
          if (this.loadingMore || !this.hasMore) {
            Row({ space: 6 }) {
              if (this.loadingMore) {
                LoadingProgress()
                  .width(18)
                  .height(18)
                  .color($r('app.color.c_primary'))
                Text($r('app.string.list_more_loading'))
                  .fontSize(12)
                  .fontColor($r('app.color.c_text_secondary'))
              } else {
                Text($r('app.string.list_end'))
                  .fontSize(12)
                  .fontColor($r('app.color.c_text_secondary'))
              }
            }
            .width('100%')
            .height(36)
            .justifyContent(FlexAlign.Center)
            .backgroundColor($r('app.color.c_surface'))
          }
        }

        // 批量操作条（长按进入多选后吸附底部）
        if (this.selecting) {
          this.batchBar()
        }
      }
      .width('100%')
      .height('100%')
      .alignItems(HorizontalAlign.Start)

      // 撰写 FAB 56vp（mobile.fab_size；多选态隐藏避免遮挡批量条）
      if (!this.selecting) {
        Button() {
          Text('✎')
            .fontSize(24)
            .fontColor($r('app.color.c_on_brand'))
        }
        .type(ButtonType.Circle)
        .width($r('app.float.mobile_fab_size'))
        .height($r('app.float.mobile_fab_size'))
        .backgroundColor($r('app.color.c_primary'))
        .accessibilityText(this.resStr($r('app.string.fab_compose')))
        .margin({
          right: $r('app.float.mobile_gutter_edge'),
          bottom: $r('app.float.mobile_gutter_edge')
        })
        .onClick(() => this.onCompose())
      }
    }
    .width('100%')
    .height('100%')
  }

  /** 行点击稳定身份入口：按 threadId 在当前数据源定位，避开 LazyForEach 复用行的旧 idx。 */
  private handleOpenByThread(threadId: number): void {
    const idx = this.ds.snapshot().findIndex((x: ThreadItem): boolean => x.threadId === threadId);
    if (idx < 0) {
      hilog.warn(0x0000, 'ThreadList', 'clicked thread %{public}d not in current data source', threadId);
      return;
    }
    this.handleTap(idx);
  }

  /** 点击：多选态 = 勾选；普通态 = 打开会话。 */
  private handleTap(idx: number): void {
    if (this.selecting) {
      this.onToggleCheck(idx);
      return;
    }
    this.onSelect(idx);
  }

  private emptyTitle(): ResourceStr {
    if (this.emptyKind === 'noAccount') {
      return $r('app.string.empty_no_account');
    }
    if (this.emptyKind === 'offline') {
      return $r('app.string.empty_offline');
    }
    return $r('app.string.empty_folder');
  }

  /** 空态动作：无账户 → 添加账户；离线 → 重试刷新；空文件夹 → 无动作（零死按钮）。 */
  private emptyActionLabel(): ResourceStr {
    if (this.emptyKind === 'noAccount') {
      return $r('app.string.drawer_add_account');
    }
    if (this.emptyKind === 'offline') {
      return $r('app.string.common_retry');
    }
    return '';
  }

  private handleEmptyAction(): void {
    if (this.emptyKind === 'noAccount') {
      this.onAddAccount();
      return;
    }
    if (this.emptyKind === 'offline') {
      this.onRefresh();
    }
  }

  private emptyNote(): ResourceStr {
    if (this.emptyKind === 'noAccount') {
      return $r('app.string.accounts_empty_note');
    }
    if (this.emptyKind === 'offline') {
      return $r('app.string.offline_chip');
    }
    return $r('app.string.empty_list_note');
  }
}

/** lg 三栏形态的纯列表列（expanded：无 Tab/无 FAB；toolbar 完整版随 开发阶段）。 */
@ComponentV2
export struct ThreadListView {
  @Param ds: ThreadDataSource = new ThreadDataSource();
  @Param rowCount: number = 0;
  @Param selectedIndex: number = -1;
  @Param selecting: boolean = false;
  @Param checkedIds: number[] = [];
  @Param fontLarge: boolean = false;
  @Param densityCompact: boolean = false;
  @Param showAccountDot: boolean = false;
  @Param emptyKind: string = '';
  /** 列表手势开关（外观页 list_gestures_enabled；关掉后行不响应 swipe）。 */
  @Param gesturesEnabled: boolean = true;
  @Param onSelect: (idx: number) => void = (idx: number) => {
  };
  @Param onArchive: (idx: number) => void = (idx: number) => {
  };
  @Param onDelete: (idx: number) => void = (idx: number) => {
  };
  @Param onLongPress: (idx: number) => void = (idx: number) => {
  };
  @Param onToggleCheck: (idx: number) => void = (idx: number) => {
  };
  @Param onMenuAction: (action: string) => void = (action: string) => {
  };

  private isChecked(idx: number): boolean {
    return this.checkedIds.indexOf(idx) >= 0;
  }

  /** 行点击稳定身份入口：按 threadId 在当前数据源定位，避开 LazyForEach 复用行的旧 idx。 */
  private handleOpenByThread(threadId: number): void {
    const idx = this.ds.snapshot().findIndex((x: ThreadItem): boolean => x.threadId === threadId);
    if (idx < 0) {
      hilog.warn(0x0000, 'ThreadList', 'clicked thread %{public}d not in current data source', threadId);
      return;
    }
    if (this.selecting) {
      this.onToggleCheck(idx);
    } else {
      this.onSelect(idx);
    }
  }

  private resStr(res: Resource): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id);
    } catch (err) {
      // 资源读取失败（resId 非法等）：绝不抛给 UI，留痕后回空串
      hilog.warn(0x0000, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  @Builder
  archiveArea(idx: number) {
    Column({ space: 2 }) {
      Text('📥')
        .fontSize(20)
        .fontColor($r('app.color.c_on_brand'))
      Text($r('app.string.read_action_archive'))
        .fontSize(12)
        .fontColor($r('app.color.c_on_brand'))
    }
    .width(SWIPE_ACTION_W)
    .height('100%')
    .justifyContent(FlexAlign.Center)
    .backgroundColor($r('app.color.c_success'))
    .onClick(() => this.onArchive(idx))
  }

  @Builder
  deleteArea(idx: number) {
    Column({ space: 2 }) {
      Text('🗑')
        .fontSize(20)
        .fontColor($r('app.color.c_on_brand'))
      Text($r('app.string.read_action_delete'))
        .fontSize(12)
        .fontColor($r('app.color.c_on_brand'))
    }
    .width(SWIPE_ACTION_W)
    .height('100%')
    .justifyContent(FlexAlign.Center)
    .backgroundColor($r('app.color.c_danger'))
    .onClick(() => this.onDelete(idx))
  }

  /** lg 列表栏 ⋯ 菜单（同 6 动作；此前为无回调死按钮，项目负责人 真机实测点不动）。 */
  @Builder
  moreMenu() {
    Menu() {
      MenuItem({ content: $r('app.string.menu_mark_read') })
        .onClick(() => this.onMenuAction('markRead'))
      MenuItem({ content: $r('app.string.menu_mark_unread') })
        .onClick(() => this.onMenuAction('markUnread'))
      MenuItem({ content: $r('app.string.menu_star') })
        .onClick(() => this.onMenuAction('star'))
      MenuItem({ content: $r('app.string.read_action_archive') })
        .onClick(() => this.onMenuAction('archive'))
      MenuItem({ content: $r('app.string.menu_move') })
        .onClick(() => this.onMenuAction('move'))
      MenuItem({ content: $r('app.string.read_action_delete') })
        .onClick(() => this.onMenuAction('delete'))
    }
  }

  /** 单行内容（lg 列表列统一渲染入口；手势开/关两分支共用）。 */
  @Builder
  rowContent(item: ThreadItem, idx: number) {
    ThreadRow({
      item: item,
      idx: idx,
      selected: this.selectedIndex === idx,
      checked: this.isChecked(idx),
      selecting: this.selecting,
      compact: false,
      fontLarge: this.fontLarge,
      densityCompact: this.densityCompact,
      showAccountDot: this.showAccountDot,
      onOpen: (threadId: number): void => this.handleOpenByThread(threadId),
      onLongPress: (i: number): void => this.onLongPress(i)
    })
  }

  build() {
    Column() {
      Row({ space: 8 }) {
        Text($r('app.string.top_bar_title_inbox'))
          .fontSize(16)
          .fontWeight(600)
          .fontColor($r('app.color.c_text'))
          .layoutWeight(1)
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text('⋯')
          .fontSize(18)
          .width($r('app.float.mobile_touch_target_min'))
          .height($r('app.float.mobile_touch_target_min'))
          .textAlign(TextAlign.Center)
          .fontColor($r('app.color.c_text'))
          .accessibilityText(this.resStr($r('app.string.menu_more')))
          .bindMenu(this.moreMenu())
      }
      .width('100%')
      .height(LIST_HEADER_H)
      .padding({ left: 16, right: 4 })
      .backgroundColor($r('app.color.c_surface'))

      Divider()
        .color($r('app.color.c_border'))
        .strokeWidth(1)

      if (this.rowCount === 0) {
        EmptyStateColumn({
          title: this.emptyKind === 'noAccount' ? $r('app.string.empty_no_account') : $r('app.string.empty_folder'),
          note: $r('app.string.empty_list_note'),
          actionLabel: '',
          onAction: (): void => {
          }
        })
      } else {
        List({ space: 0 }) {
          LazyForEach(this.ds, (item: ThreadItem, idx: number) => {
            // 同 ThreadListPane：手势开关关闭时不挂 swipeAction（长按多选与 ⋯ 菜单仍在）
            if (this.gesturesEnabled) {
              ListItem() {
                this.rowContent(item, idx)
              }
              .swipeAction({ end: this.archiveArea(idx), start: this.deleteArea(idx) })
            } else {
              ListItem() {
                this.rowContent(item, idx)
              }
            }
          }, (item: ThreadItem, idx: number) => item.threadId >= 0 ? `thv-${item.threadId}` : `thv-demo-${idx}`)
        }
        .width('100%')
        .layoutWeight(1)
        .backgroundColor($r('app.color.c_surface'))
        .divider({
          strokeWidth: 1,
          color: $r('app.color.c_border'),
          startMargin: 64,
          endMargin: 24
        })
        .scrollBar(BarState.Auto)
      }
    }
    .width('100%')
    .height('100%')
    .alignItems(HorizontalAlign.Start)
  }
}

/** 会话行（行高 72vp = mobile.thread_row_height / 紧凑档 64vp；头像 40vp = mobile.avatar_size）。 */
@ComponentV2
struct ThreadRow {
  @Param item: ThreadItem = new ThreadItem('', '', '', '', false, 0, '', Color.Transparent);
  @Param idx: number = 0;
  @Param selected: boolean = false;
  @Param checked: boolean = false;
  @Param selecting: boolean = false;
  @Param compact: boolean = true;
  @Param fontLarge: boolean = false;
  @Param densityCompact: boolean = false;
  @Param showAccountDot: boolean = false;
  /** 点击打开：传稳定 threadId（不用位置 idx，避免 LazyForEach 复用行旧下标越界/错位）。 */
  @Param onOpen: (threadId: number) => void = (threadId: number) => {
  };
  @Param onLongPress: (idx: number) => void = (idx: number) => {
  };

  private rowBg(): ResourceColor {
    if (this.checked) {
      return $r('app.color.c_surface_alt');
    }
    if (this.selected && this.compact) {
      return $r('app.color.c_surface_alt'); // compact 选中：整行 surfaceAlt
    }
    return $r('app.color.c_surface');
  }

  private mainColor(): ResourceColor {
    if (this.checked) {
      return $r('app.color.c_primary');
    }
    if (this.selected && this.compact) {
      return $r('app.color.c_primary'); // compact 选中：primary 文字
    }
    return $r('app.color.c_text');
  }

  private fs(base: number): number {
    return this.fontLarge ? Math.round(base * FONT_SCALE_LARGE) : base;
  }

  private rowHeight(): Length {
    return this.densityCompact ? COMPACT_ROW_H : $r('app.float.mobile_thread_row_height');
  }

  build() {
    Row({ space: 8 }) {
      // 多选勾选框（§5.2；进入多选后出现，命中区 44）
      if (this.selecting) {
        Text(this.checked ? '☑' : '☐')
          .fontSize(18)
          .width($r('app.float.mobile_touch_target_min'))
          .textAlign(TextAlign.Center)
          .fontColor(this.checked ? $r('app.color.c_primary') : $r('app.color.c_text_secondary'))
      }

      // 头像 40vp 圆形色块（聚合态叠账户色标）
      Stack({ alignContent: Alignment.BottomEnd }) {
        Text(this.item.avatarText)
          .width($r('app.float.mobile_avatar_size'))
          .height($r('app.float.mobile_avatar_size'))
          .borderRadius('50%')
          .backgroundColor(this.item.avatarColor)
          .fontColor($r('app.color.c_on_brand'))
          .fontSize(16)
          .fontWeight(600)
          .textAlign(TextAlign.Center)
        if (this.showAccountDot) {
          // 账户色标（8vp 圆点，docs/10 §2.2 账户色标语义在行内的投影；AccountDto.color 真值）
          Text('●')
            .fontSize(9)
            .fontColor(this.item.accountColor)
            .margin({ right: 1 })
        }
      }

      Column({ space: 2 }) {
        Row({ space: 8 }) {
          Text(this.item.from)
            .fontSize(this.fs(14))
            .fontWeight(this.item.unread ? 700 : 400) // 字重纪律：700 仅未读发件人
            .fontColor(this.mainColor())
            .layoutWeight(1)
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          if (this.item.starred) {
            Text('★')
              .fontSize(12)
              .fontColor($r('app.color.c_warning'))
          }
          Text(this.item.time)
            .fontSize(this.fs(12))
            .fontColor($r('app.color.c_text_secondary'))
        }
        .width('100%')

        Row({ space: 6 }) {
          Text(this.item.subject)
            .fontSize(this.fs(14))
            .fontWeight(this.item.unread ? 600 : 400) // 未读主题 600
            .fontColor(this.mainColor())
            .layoutWeight(1)
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          if (this.item.unread) {
            // 未读 badge：primary/unreadBadge 底白字 pill，min-width 18
            Text(this.item.unreadCount.toString())
              .fontSize(12)
              .fontColor($r('app.color.c_on_brand'))
              .backgroundColor($r('app.color.c_unread_badge'))
              .borderRadius($r('app.float.r_pill'))
              .height(18)
              .padding({ left: 5, right: 5 })
              .constraintSize({ minWidth: 18 })
              .textAlign(TextAlign.Center)
          }
        }
        .width('100%')

        if (!this.densityCompact) {
          Text(this.item.snippet)
            .fontSize(this.fs(12))
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
        }
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)
    }
    .width('100%')
    .height(this.rowHeight())
    .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })
    .alignItems(VerticalAlign.Center)
    .backgroundColor(this.rowBg())
    // medium/expanded 选中：左 3px primary 内嵌条（border 左边实现，非高亮块）
    .border({
      width: { left: this.selected && !this.compact ? 3 : 0 },
      color: { left: $r('app.color.c_primary') }
    })
    .onClick(() => this.onOpen(this.item.threadId))
    .gesture(LongPressGesture({ repeat: false, duration: 350 })
      .onAction(() => this.onLongPress(this.idx)))
  }
}

/** 空态组件（docs/10 §4 #21 四类空态共用外壳：品牌 logo 灰阶 + 标题 + 说明 + 可选 primary 按钮）。 */
@ComponentV2
export struct EmptyStateColumn {
  @Param title: ResourceStr = '';
  @Param note: ResourceStr = '';
  @Param actionLabel: ResourceStr = '';
  @Param onAction: () => void = () => {
  };

  build() {
    Column({ space: 10 }) {
      Image($r('app.media.icon'))
        .width(EMPTY_ICON)
        .height(EMPTY_ICON)
        .opacity(0.35)
      Text(this.title)
        .fontSize(16)
        .fontWeight(600)
        .fontColor($r('app.color.c_text_secondary'))
        .textAlign(TextAlign.Center)
      Text(this.note)
        .fontSize(12)
        .fontColor($r('app.color.c_text_secondary'))
        .textAlign(TextAlign.Center)
      if (this.actionLabel !== '') {
        Button(this.actionLabel)
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor($r('app.color.c_primary'))
          .fontColor($r('app.color.c_on_brand'))
          .fontSize(14)
          .padding({ left: 16, right: 16 })
          .onClick(() => this.onAction())
      }
    }
    .width('100%')
    .layoutWeight(1)
    .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })
    .justifyContent(FlexAlign.Center)
    .backgroundColor($r('app.color.c_bg'))
  }
}
