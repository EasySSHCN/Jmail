/**
 * 抽屉内容（docs/10 §2.2：承接 Windows 左栏）。
 * 结构：品牌区（56，BrandHeader 复用）→ 聚合收件箱（默认选中）→ 账户分组头（600）→
 * 每个账户行下展开该账户的文件夹列表（每账户独立展开态，默认全部折叠；未选中账户首次点击先选中并展开，
 * 已选中账户再点切换折叠，可多账户同时展开）
 * → 底部固定设置入口 + 添加账户入口。
 * 开发阶段 开发阶段 接真数据：accounts 经 commons/core（listAccounts）注入；
 * 按账户的 foldersByAccount（accountId / folders / error）由 Index 按账户加载后注入。
 * dest 协议：'aggregate' | 'account:<id>' | 'folder:<accountId>:<folderId>' | 'wizard' | 'settings'。
 * 行高全部 44vp（mobile.drawer_row_height）；选中行 = surfaceAlt 底 + primary 文字 + 600（compact 选中态变体语义）。
 * lg（≥840）形态下本组件同时作为 GridRow 三栏的常驻左树复用（抽屉退役，树提升常驻）。
 */

import { BrandHeader } from './BrandHeader';
import { AccountDto, AccountFolders, FolderDto } from '../commons/core/JmailDtos';
import { moveAccountOrder } from '../commons/AccountOrder';

const DRAWER_ROW_H: Length = $r('app.float.mobile_drawer_row_height');
const INDENT_FOLDER: number = 32; // 文件夹行缩进（docs/10 §2.2 缩进 32vp = 2×lg）
// 账号拖拽排序：长按阈值 500ms；拖动位移按账号行高 44vp 折算目标位；起手滚动容差 8vp。
const ACCOUNT_LONG_PRESS_MS: number = 500;
const ACCOUNT_DRAG_STEP_VP: number = 44;
const ACCOUNT_DRAG_SLOP_VP: number = 8;
const ACCOUNT_CLICK_SUPPRESS_MS: number = 300;

/** 切换某账户的文件夹展开态（返回新数组；在列表中 = 展开）。纯函数便于 Node 行为测试。 */
function toggledExpandedAccounts(expanded: number[], accountId: number): number[] {
  const next: number[] = [];
  let found = false;
  for (let i = 0; i < expanded.length; i++) {
    if (expanded[i] === accountId) {
      found = true;
    } else {
      next.push(expanded[i]);
    }
  }
  if (!found) {
    next.push(accountId);
  }
  return next;
}

/** 从抽屉 dest 解析当前选中账户：account:<id> / folder:<accountId>:<folderId>；聚合或非法返回 -1。 */
function selectedAccountOfDest(dest: string): number {
  if (dest.startsWith('account:')) {
    const id = Number(dest.substring('account:'.length));
    return Number.isInteger(id) && id >= 0 ? id : -1;
  }
  if (dest.startsWith('folder:')) {
    const parts = dest.substring('folder:'.length).split(':');
    if (parts.length !== 2) {
      return -1;
    }
    const id = Number(parts[0]);
    return Number.isInteger(id) && id >= 0 ? id : -1;
  }
  return -1;
}

@ComponentV2
export struct DrawerContent {
  @Param activeDest: string = 'aggregate';
  @Param accounts: AccountDto[] = [];
  /** 按账户分组的文件夹（每账户 folders/error 分离；不混入"当前账户"单数组）。 */
  @Param foldersByAccount: AccountFolders[] = [];
  /** 邮件聚合显示开关（相关改进 · 0.8.22）：false = 隐藏「聚合收件箱」入口。 */
  @Param showAggregate: boolean = true;
  @Param onNavigate: (dest: string) => void = (dest: string) => {
  };
  /** 账户行点击：选中该账户并加载其文件夹/会话，但保持抽屉打开（便于连续切换/展开多账户）。 */
  @Param onSelectAccountKeepOpen: (accountId: number) => void = (accountId: number) => {
  };
  /** 账号拖拽排序提交：松手且位置变化时回传新的 accountId 顺序与本次被移动的账号 id。 */
  @Param onReorderAccounts: (orderedIds: number[], movedAccountId: number) => void =
    (orderedIds: number[], movedAccountId: number) => {
    };
  /** 分组折叠态（本地 UI 状态，不落盘；跨形态保活——sm/md 抽屉与 lg 常驻树共用本组件） */
  @Local accountsCollapsed: boolean = false;
  /** 每账户独立展开态：存 accountId；默认空（全部折叠，首次点击未选中账户先选中并展开）；
   *  仅同会话内存态（不落盘、跨重启不保留），可多账户同时展开。重排只改 accounts 顺序，本数组按 id 保留。 */
  @Local expandedFolderAccounts: number[] = [];
  // ── 账号拖拽排序本地态（仅账号行可发起；文件夹行不挂手势）──
  @Local dragAccountId: number = -1;
  @Local dragFromIndex: number = -1;
  @Local dragToIndex: number = -1;
  @Local dragOffsetY: number = 0;
  /** 长按触发后置 true：松手产生的 onClick 被吞掉一次，避免误切换展开/选账号。 */
  @Local suppressAccountClick: boolean = false;
  private accountDragTimer: number = -1;
  private accountClickTimer: number = -1;
  private accountTouchId: number = -1;
  private accountTouchY: number = 0;
  private dragStartY: number = 0;

  aboutToDisappear(): void {
    this.clearAccountDragTimer();
    this.clearAccountClickTimer();
  }

  /** 分组头行：可折叠（▾ 展开 / ▸ 收起）。参数只收值（group 字符串），
   *  折叠态回派到 toggleGroup —— @Builder 收函数参数会转译出非法语句（ArkTS 限制）。
   *  账户数量在 Builder 内直接读取 this.accounts.length：@Builder 值参不会随状态更新，
   *  若经 build() 传入会在 accounts 首次为空时固化 "0"（显示 0 与下方 ForEach 2 个账号不一致）。 */
  @Builder
  groupRow(icon: string, label: ResourceStr, collapsed: boolean, group: string) {
    Row({ space: 10 }) {
      Text(icon)
        .fontSize(16)
        .width(24)
        .textAlign(TextAlign.Center)
        .fontColor($r('app.color.c_text'))
      Text(label)
        .fontSize(14)
        .fontWeight(600)
        .fontColor($r('app.color.c_text'))
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
      Blank()
      Text(this.accounts.length.toString())
        .fontSize(12)
        .fontColor($r('app.color.c_text_secondary'))
      Text(collapsed ? '▸' : '▾')
        .fontSize(12)
        .fontColor($r('app.color.c_text_secondary'))
        .width(16)
        .textAlign(TextAlign.Center)
    }
    .width('100%')
    .height(DRAWER_ROW_H)
    .padding({ left: 16, right: 16 })
    .backgroundColor(Color.Transparent)
    .onClick(() => this.toggleGroup(group))
  }

  /** 分组折叠开关（当前仅账户总分组）。 */
  private toggleGroup(group: string): void {
    if (group === 'accounts') {
      this.accountsCollapsed = !this.accountsCollapsed;
    }
  }

  /** 当前抽屉高亮/选中的是否该账户（账号行或该账户文件夹）。 */
  private accountSelected(accountId: number): boolean {
    return selectedAccountOfDest(this.activeDest) === accountId;
  }

  /**
   * 账户行点击的展开/折叠判定：
   * - 未选中账户首次点击：仅确保展开（已展开保持不变），不影响其他账户；
   * - 已选中账户再点：切换展开/折叠，不影响其他账户。
   */
  private toggleAccountFolders(accountId: number): void {
    if (this.accountSelected(accountId)) {
      this.expandedFolderAccounts = toggledExpandedAccounts(this.expandedFolderAccounts, accountId);
      return;
    }
    if (!this.isAccountFoldersExpanded(accountId)) {
      this.expandedFolderAccounts = toggledExpandedAccounts(this.expandedFolderAccounts, accountId);
    }
  }

  private isAccountFoldersExpanded(accountId: number): boolean {
    return this.expandedFolderAccounts.indexOf(accountId) >= 0;
  }

  private accountFolders(accountId: number): FolderDto[] {
    for (let i = 0; i < this.foldersByAccount.length; i++) {
      const section = this.foldersByAccount[i];
      if (section.accountId === accountId) {
        return section.folders;
      }
    }
    return [];
  }

  private accountFolderError(accountId: number): string {
    for (let i = 0; i < this.foldersByAccount.length; i++) {
      const section = this.foldersByAccount[i];
      if (section.accountId === accountId) {
        return section.error;
      }
    }
    return '';
  }

  // ─────────────────────────────────────────────────────────────
  // 账号长按拖拽排序（仅账号行可发起；账号 + 展开的文件夹子树作为整组移动）
  // ─────────────────────────────────────────────────────────────

  private accountIndexOf(accountId: number): number {
    for (let i = 0; i < this.accounts.length; i++) {
      if (this.accounts[i].id === accountId) {
        return i;
      }
    }
    return -1;
  }

  private isAccountDragging(accountId: number): boolean {
    return this.dragAccountId === accountId;
  }

  /** 插入位置指示：0=无；1=目标组上沿（向上吃）；2=目标组下沿（向下吃）。 */
  private accountDropEdge(accountId: number): number {
    if (this.dragAccountId < 0 || this.dragFromIndex === this.dragToIndex) {
      return 0;
    }
    if (this.accountIndexOf(accountId) !== this.dragToIndex) {
      return 0;
    }
    return this.dragToIndex > this.dragFromIndex ? 2 : 1;
  }

  private clearAccountDragTimer(): void {
    if (this.accountDragTimer >= 0) {
      clearTimeout(this.accountDragTimer);
      this.accountDragTimer = -1;
    }
  }

  private clearAccountClickTimer(): void {
    if (this.accountClickTimer >= 0) {
      clearTimeout(this.accountClickTimer);
      this.accountClickTimer = -1;
    }
  }

  /** 消费一次长按/拖拽后松手产生的点击：返回 true 表示本次点击应被忽略。 */
  private consumeAccountClickSuppression(): boolean {
    if (!this.suppressAccountClick) {
      return false;
    }
    this.suppressAccountClick = false;
    this.clearAccountClickTimer();
    return true;
  }

  private resetAccountDragState(): void {
    this.dragAccountId = -1;
    this.dragFromIndex = -1;
    this.dragToIndex = -1;
    this.dragOffsetY = 0;
  }

  /** 长按满 500ms：进入拖拽态（浮起反馈由 isAccountDragging 驱动），并标记抑制松手点击。 */
  private beginAccountDrag(accountId: number, startY: number): void {
    const idx = this.accountIndexOf(accountId);
    if (idx < 0) {
      return;
    }
    this.clearAccountClickTimer();
    this.dragAccountId = accountId;
    this.dragFromIndex = idx;
    this.dragToIndex = idx;
    this.dragOffsetY = 0;
    this.dragStartY = startY;
    this.suppressAccountClick = true;
  }

  /** 拖动中：按位移折算目标位（44vp 一档，越界钳制到首尾）。 */
  private updateAccountDrag(accountId: number, offsetY: number): void {
    if (this.dragAccountId !== accountId) {
      return;
    }
    this.dragOffsetY = offsetY;
    let target = this.dragFromIndex + Math.round(offsetY / ACCOUNT_DRAG_STEP_VP);
    if (target < 0) {
      target = 0;
    }
    if (target >= this.accounts.length) {
      target = this.accounts.length - 1;
    }
    this.dragToIndex = target;
  }

  /** 松手：位置变化才提交新顺序；长按未拖动/移回原位按取消处理（不改顺序）。点击抑制保持到本次点击消费或 300ms 后。 */
  private finishAccountDrag(): void {
    if (this.dragAccountId < 0) {
      return;
    }
    const movedAccountId = this.dragAccountId;
    const from = this.dragFromIndex;
    const to = this.dragToIndex;
    const ids: number[] = [];
    for (let i = 0; i < this.accounts.length; i++) {
      ids.push(this.accounts[i].id);
    }
    this.resetAccountDragState();
    this.releaseAccountClickSuppression();
    if (from === to) {
      return;
    }
    const next = moveAccountOrder(ids, from, to);
    if (next.length === ids.length) {
      this.onReorderAccounts(next, movedAccountId);
    }
  }

  private cancelAccountDrag(): void {
    this.resetAccountDragState();
    this.releaseAccountClickSuppression();
  }

  /** 拖拽结束后短暂保留点击抑制，覆盖松手瞬间产生的 onClick；超时自动解除避免影响下一次正常点击。 */
  private releaseAccountClickSuppression(): void {
    this.clearAccountClickTimer();
    this.accountClickTimer = setTimeout((): void => {
      this.suppressAccountClick = false;
      this.accountClickTimer = -1;
    }, ACCOUNT_CLICK_SUPPRESS_MS);
  }

  private currentTouchY(event: TouchEvent, fallback: number): number {
    for (let i = 0; i < event.touches.length; i++) {
      if (event.touches[i].id === this.accountTouchId) {
        return event.touches[i].windowY;
      }
    }
    for (let i = 0; i < event.changedTouches.length; i++) {
      if (event.changedTouches[i].id === this.accountTouchId) {
        return event.changedTouches[i].windowY;
      }
    }
    return fallback;
  }

  /**
   * 账号行触摸状态机（只挂在账号行 Row 上，文件夹行不挂）：
   * Down 起 500ms 计时；未满阈值前滑动超过 8vp 视为滚动并撤计时（交给 Scroll）；
   * 满阈值进入拖拽；Move 更新浮起位移/目标位；Up 提交或取消；Cancel 取消。
   */
  private handleAccountTouch(accountId: number, event: TouchEvent): void {
    if (event.type === TouchType.Down) {
      if (this.dragAccountId >= 0) {
        return;
      }
      this.suppressAccountClick = false;
      this.clearAccountClickTimer();
      if (event.touches.length === 0) {
        return;
      }
      this.accountTouchId = event.touches[0].id;
      this.accountTouchY = event.touches[0].windowY;
      this.clearAccountDragTimer();
      this.accountDragTimer = setTimeout((): void => {
        this.accountDragTimer = -1;
        this.beginAccountDrag(accountId, this.accountTouchY);
      }, ACCOUNT_LONG_PRESS_MS);
      return;
    }
    if (event.type === TouchType.Move) {
      const y = this.currentTouchY(event, this.accountTouchY);
      if (this.dragAccountId === accountId) {
        this.updateAccountDrag(accountId, y - this.dragStartY);
        return;
      }
      if (this.accountDragTimer >= 0 && Math.abs(y - this.accountTouchY) > ACCOUNT_DRAG_SLOP_VP) {
        this.clearAccountDragTimer(); // 长按未满即滑动：按滚动处理，不进入拖拽
      }
      return;
    }
    if (event.type === TouchType.Up) {
      this.clearAccountDragTimer();
      if (this.dragAccountId === accountId) {
        this.finishAccountDrag();
      }
      this.accountTouchId = -1;
      return;
    }
    // TouchType.Cancel
    this.clearAccountDragTimer();
    if (this.dragAccountId === accountId) {
      this.cancelAccountDrag();
    }
    this.accountTouchId = -1;
  }

  /** Resource 文本同步解析（accessibility 拼串用）。 */
  private resText(res: Resource): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id);
    } catch (err) {
      return '';
    }
  }

  /** 账号行读屏文本：账号名 +（拖拽中）拖拽状态。 */
  private accountA11yText(accountId: number, label: string): string {
    if (this.isAccountDragging(accountId)) {
      return `${label} · ${this.resText($r('app.string.drawer_account_drag_active'))}`;
    }
    return label;
  }

  @Builder
  drawerRow(icon: string, label: ResourceStr, dest: string, count: string, indented: boolean, groupHeader: boolean) {
    Row({ space: 10 }) {
      Text(icon)
        .fontSize(16)
        .width(24)
        .textAlign(TextAlign.Center)
        .fontColor(this.rowIconColor(dest, groupHeader))
      Text(label)
        .fontSize(14)
        .fontWeight(this.rowWeight(dest, groupHeader))
        .fontColor(this.rowTextColor(dest, groupHeader))
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
      Blank()
      if (count !== '') {
        Text(count)
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
      }
    }
    .width('100%')
    .height(DRAWER_ROW_H)
    .padding({ left: indented ? INDENT_FOLDER : 16, right: 16 })
    .backgroundColor(this.rowBg(dest))
    .onClick(() => this.onNavigate(dest))
  }

  /** 账户行 + 该账户文件夹列表：点账户整行选中账户并切换本账户文件夹展开态（不关闭抽屉）；▾/▸ 仅作状态指示。 */
  @Builder
  accountRow(accountId: number, label: string) {
    Column() {
      Row() {
        Row({ space: 10 }) {
          Text('✉')
            .fontSize(16)
            .width(24)
            .textAlign(TextAlign.Center)
            .fontColor(this.rowIconColor(`account:${accountId}`, false))
          Text(label)
            .fontSize(14)
            .fontWeight(this.rowWeight(`account:${accountId}`, false))
            .fontColor(this.rowTextColor(`account:${accountId}`, false))
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          Blank()
        }
        .layoutWeight(1)
        .height('100%')
        Row() {
          Text(this.isAccountFoldersExpanded(accountId) ? '▾' : '▸')
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
        }
        .width(32)
        .height('100%')
        .justifyContent(FlexAlign.Center)
      }
      .width('100%')
      .height(DRAWER_ROW_H)
      .padding({ left: 16, right: 16 })
      .backgroundColor(this.rowBg(`account:${accountId}`))
      .accessibilityGroup(true)
      .accessibilityText(this.accountA11yText(accountId, label))
      .accessibilityDescription(this.resText($r('app.string.drawer_account_drag_hint')))
      .onTouch((event: TouchEvent): void => {
        this.handleAccountTouch(accountId, event);
      })
      .onClick(() => {
        if (this.consumeAccountClickSuppression()) {
          return; // 长按/拖拽后的松手点击不误切换展开、不误选账号
        }
        // 整行点击：切该账户文件夹展开态（不影响其他账户）+ 选中账户，但不关闭抽屉
        this.toggleAccountFolders(accountId);
        this.onSelectAccountKeepOpen(accountId);
      })

      if (this.isAccountFoldersExpanded(accountId)) {
        // 该账户文件夹加载失败：错误展示在该账户行下（不隐藏分组、不与其他账户串扰）
        if (this.accountFolderError(accountId) !== '') {
          Row({ space: 10 }) {
            Text('⚠')
              .fontSize(12)
              .width(24)
              .textAlign(TextAlign.Center)
              .fontColor($r('app.color.c_text_secondary'))
            Text(this.accountFolderError(accountId))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .maxLines(2)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
              .layoutWeight(1)
          }
          .width('100%')
          .constraintSize({ minHeight: 32 })
          .padding({ left: INDENT_FOLDER, right: 16, top: 4, bottom: 4 })
        }
        // 该账户的文件夹（specialUse 图标）；dest 同时携带 accountId + folderId
        ForEach(this.accountFolders(accountId), (f: FolderDto) => {
          this.drawerRow(this.folderIcon(f), f.displayName, `folder:${accountId}:${f.id}`, '', true, false)
        }, (f: FolderDto) => `folder-${accountId}-${f.id}`)
      }
    }
    .width('100%')
    // 拖拽浮起反馈：整组（账号行 + 已展开文件夹子树）一起平移/放大/投影，分组不拆散
    .translate({ y: this.isAccountDragging(accountId) ? this.dragOffsetY : 0 })
    .scale({
      x: this.isAccountDragging(accountId) ? 1.02 : 1,
      y: this.isAccountDragging(accountId) ? 1.02 : 1
    })
    .shadow({
      radius: this.isAccountDragging(accountId) ? 12 : 0,
      color: $r('app.color.c_border'),
      offsetY: this.isAccountDragging(accountId) ? 3 : 0
    })
    .zIndex(this.isAccountDragging(accountId) ? 10 : 0)
    .opacity(this.isAccountDragging(accountId) ? 0.96 : 1)
    // 插入位置反馈：目标账号组上沿/下沿画主题色指示线
    .border({
      width: {
        top: this.accountDropEdge(accountId) === 1 ? 2 : 0,
        bottom: this.accountDropEdge(accountId) === 2 ? 2 : 0
      },
      color: $r('app.color.c_primary')
    })
  }

  private rowBg(dest: string): ResourceColor {
    return this.activeDest === dest ? $r('app.color.c_surface_alt') : Color.Transparent;
  }

  private rowTextColor(dest: string, groupHeader: boolean): ResourceColor {
    if (this.activeDest === dest) {
      return $r('app.color.c_primary');
    }
    return $r('app.color.c_text');
  }

  private rowIconColor(dest: string, groupHeader: boolean): ResourceColor {
    if (this.activeDest === dest) {
      return $r('app.color.c_primary');
    }
    return groupHeader ? $r('app.color.c_text') : $r('app.color.c_text_secondary');
  }

  private rowWeight(dest: string, groupHeader: boolean): number {
    if (this.activeDest === dest) {
      return 600;
    }
    return groupHeader ? 600 : 400;
  }

  /** 文件夹图标按 specialUse（无 = 📁 通用）。 */
  private folderIcon(f: FolderDto): string {
    if (f.specialUse === 'inbox') {
      return '📥';
    }
    if (f.specialUse === 'sent') {
      return '📤';
    }
    if (f.specialUse === 'drafts') {
      return '📝';
    }
    if (f.specialUse === 'trash') {
      return '🗑';
    }
    if (f.specialUse === 'junk') {
      return '🚫';
    }
    return '📁';
  }

  build() {
    Column() {
      // 品牌区：高 = mobile.top_bar_height（docs/10 §2.2）
      BrandHeader()
      Divider()
        .color($r('app.color.c_border'))
        .strokeWidth(1)

      Scroll() {
        Column() {
          // 聚合收件箱（默认选中；相关改进：独立显示模式下隐藏本入口）
          if (this.showAggregate) {
            this.drawerRow('◉', $r('app.string.drawer_aggregate'), 'aggregate', '', false, false)
          }

          // 账户分组（可折叠；开发阶段 修复：旧实现 dest=accounts_group 在 Index.navigateDrawer
          // 无分支 → 分组头点击完全无反应；现改为本地折叠开关，状态留在本组件 @Local）
          // 数量不在调用点传值参（Builder 内直接读 this.accounts.length，避免首渲染固化 "0"）
          this.groupRow('👥', $r('app.string.drawer_accounts'), this.accountsCollapsed, 'accounts')
          if (!this.accountsCollapsed) {
            // 每个账户行下各自展开其文件夹（多账户同时可见）
            ForEach(this.accounts, (a: AccountDto) => {
              this.accountRow(a.id, a.displayName !== null && a.displayName !== '' ? a.displayName : a.email)
            }, (a: AccountDto) => `account-${a.id}`)
          }

          // 添加账户入口（向导）
          this.drawerRow('＋', $r('app.string.drawer_add_account'), 'wizard', '', false, false)
        }
        .alignItems(HorizontalAlign.Start)
        .width('100%')
      }
      .width('100%')
      .layoutWeight(1)
      .align(Alignment.TopStart)
      // 拖拽期间关闭列表滚动，避免父子手势争夺把拖动吞成滚动
      .enableScrollInteraction(this.dragAccountId < 0)

      Divider()
        .color($r('app.color.c_border'))
        .strokeWidth(1)
      // 底部固定：设置入口
      this.drawerRow('⚙', $r('app.string.drawer_settings'), 'settings', '', false, false)
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_surface'))
    .alignItems(HorizontalAlign.Start)
  }
}
