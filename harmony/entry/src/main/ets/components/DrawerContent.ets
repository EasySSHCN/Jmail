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
  @Param onNavigate: (dest: string) => void = (dest: string) => {
  };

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
          // 聚合收件箱（默认选中）
          this.drawerRow('◉', $r('app.string.drawer_aggregate'), 'aggregate', '', false, false)

          // 账户分组（真数据；空态引导向导）
          this.drawerRow('👥', $r('app.string.drawer_accounts'), 'accounts_group',
            this.accounts.length.toString(), false, true)
          ForEach(this.accounts, (a: AccountDto) => {
            this.drawerRow('✉', a.displayName !== null && a.displayName !== '' ? a.displayName : a.email,
              `account:${a.id}`, '', false, false)
          }, (a: AccountDto) => `account-${a.id}`)

          // 当前账户文件夹树（真数据；specialUse 图标）
          if (this.folders.length > 0) {
            this.drawerRow('📁', $r('app.string.drawer_folders'), 'folders_group', '', false, true)
            ForEach(this.folders, (f: FolderDto) => {
              this.drawerRow(this.folderIcon(f), f.displayName, `folder:${f.id}`, '', true, false)
            }, (f: FolderDto) => `folder-${f.id}`)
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
