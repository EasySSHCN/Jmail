/**
 * 抽屉内容（docs/10 §2.2：承接 Windows 左栏）。
 * 结构：品牌区（56，BrandHeader 复用）→ 聚合收件箱（默认选中）→ 账户分组头（600）→
 * 文件夹行（缩进 32vp、count 灰 xs）→ 底部固定设置入口 + 添加账户入口。
 * M3 W1~W2 接真数据：accounts/folders 经 commons/core（listAccounts/listFolders）注入；
 * dest 协议：'aggregate' | 'account:<id>' | 'folder:<id>' | 'wizard' | 'settings'。
 * 行高全部 44vp（mobile.drawer_row_height）；选中行 = surfaceAlt 底 + primary 文字 + 600（compact 选中态变体语义）。
 * lg（≥840）形态下本组件同时作为 GridRow 三栏的常驻左树复用（抽屉退役，树提升常驻）。
 */

import { BrandHeader } from './BrandHeader';
import { AccountDto, FolderDto } from '../commons/core/JmailDtos';

const DRAWER_ROW_H: Length = $r('app.float.mobile_drawer_row_height');
const INDENT_FOLDER: number = 32; // 文件夹行缩进（docs/10 §2.2 缩进 32vp = 2×lg）

@ComponentV2
export struct DrawerContent {
  @Param activeDest: string = 'aggregate';
  @Param accounts: AccountDto[] = [];
  @Param folders: FolderDto[] = [];
  /** 邮件聚合显示开关（R-20261221-003 · 0.8.22）：false = 隐藏「聚合收件箱」入口。 */
  @Param showAggregate: boolean = true;
  @Param onNavigate: (dest: string) => void = (dest: string) => {
  };
  /** 分组折叠态（本地 UI 状态，不落盘；跨形态保活——sm/md 抽屉与 lg 常驻树共用本组件） */
  @Local accountsCollapsed: boolean = false;
  @Local foldersCollapsed: boolean = false;

  /** 分组头行：可折叠（▾ 展开 / ▸ 收起）。参数只收值（group 字符串），
   *  折叠态回派到 toggleGroup —— @Builder 收函数参数会转译出非法语句（ArkTS 限制）。 */
  @Builder
  groupRow(icon: string, label: ResourceStr, count: string, collapsed: boolean, group: string) {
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
      if (count !== '') {
        Text(count)
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
      }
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

  /** 分组折叠开关（'accounts' | 'folders'）。 */
  private toggleGroup(group: string): void {
    if (group === 'accounts') {
      this.accountsCollapsed = !this.accountsCollapsed;
      return;
    }
    if (group === 'folders') {
      this.foldersCollapsed = !this.foldersCollapsed;
    }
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
          // 聚合收件箱（默认选中；R-20261221-003：独立显示模式下隐藏本入口）
          if (this.showAggregate) {
            this.drawerRow('◉', $r('app.string.drawer_aggregate'), 'aggregate', '', false, false)
          }

          // 账户分组（可折叠；M3-W3 修复：旧实现 dest=accounts_group 在 Index.navigateDrawer
          // 无分支 → 分组头点击完全无反应；现改为本地折叠开关，状态留在本组件 @Local）
          this.groupRow('👥', $r('app.string.drawer_accounts'), this.accounts.length.toString(),
            this.accountsCollapsed, 'accounts')
          if (!this.accountsCollapsed) {
            ForEach(this.accounts, (a: AccountDto) => {
              this.drawerRow('✉', a.displayName !== null && a.displayName !== '' ? a.displayName : a.email,
                `account:${a.id}`, '', false, false)
            }, (a: AccountDto) => `account-${a.id}`)
          }

          // 当前账户文件夹树（可折叠；specialUse 图标）
          if (this.folders.length > 0) {
            this.groupRow('📁', $r('app.string.drawer_folders'), '', this.foldersCollapsed, 'folders')
            if (!this.foldersCollapsed) {
              ForEach(this.folders, (f: FolderDto) => {
                this.drawerRow(this.folderIcon(f), f.displayName, `folder:${f.id}`, '', true, false)
              }, (f: FolderDto) => `folder-${f.id}`)
            }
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
