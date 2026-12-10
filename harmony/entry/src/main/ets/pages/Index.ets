/**
 * Jmail（捷妹儿）M3 W1~W2 主壳（鸿蒙实现线 · 真数据接线版）。
 *
 * 断点（docs/06 §3.1 + docs/10 §1.1/§3）：
 *   compact (<600vp)：单栏推栈 + 底部三 Tab + 抽屉（SideBarContainer，autoHide）
 *   medium   (600–840vp)：邮箱 Tab 内双栏（列表 320vp + 右阅读窗格就地替换，不推栈）+ 底部三 Tab + 抽屉
 *   expanded (≥840vp)：GridRow 三栏（左树常驻复用 DrawerContent / 列表 / 阅读），底部导航退役（A2）
 *
 * M3 W1~W2 数据接线（架构红线 2：UI → commons/core → NAPI so → jmail-api 门面，零协议零 SQL）：
 *   - 抽屉：listAccounts / listFolders 真数据；dest 协议 account:<id> / folder:<id> / wizard
 *   - 邮箱页：listThreads 分页（offset/limit）+ syncAccount 同步芯片（threadsafe function 进度）
 *   - 阅读页：listThreadMessages 堆叠 + getMessage 级正文（safe_html Web 禁 JS 渲染，docs/10 §7-1）
 *   - 撰写页：sendMail（无附件通道）+ processOutbox 投递
 *   - 搜索页：searchThreads 防抖 300ms（TabPanes 内实现）
 *   - 账户向导：testConnection → addAccount → syncAccount（AccountWizardPane）
 *
 * 推栈（docs/10 §2.3）：read / compose / wizard 全屏 NavDestination；返回 navStack.pop()。
 * 状态管理 V2（@ComponentV2/@Local）。
 */

import { ThreadItem } from '../model/MailModels';
import { BrandHeader } from '../components/BrandHeader';
import { DrawerContent } from '../components/DrawerContent';
import { ThreadListPane, ThreadListView } from '../components/ThreadListPane';
import { MailThreadView, formatMailTime } from '../components/ReadPanes';
import { SearchPane, SettingsPane } from '../components/TabPanes';
import { AccountWizardPane } from '../components/AccountWizardPane';
import { JmailRepository, MsgFlags } from '../commons/core/JmailRepository';
import { AccountDto, ComposeInput, FolderDto, MessageDto, SyncEventDto, ThreadDto } from '../commons/core/JmailDtos';

const SIDEBAR_MIN_WIDTH: number = 280; // 抽屉最小内容宽（任务口径 minContentWidth 类 280）
const READ_BAR_ICON: number = 22;
const PAGE_SIZE: number = 50; // listThreads 分页（首屏 50）
const AVATAR_COLORS: ResourceColor[] = [
  $r('app.color.c_primary'), $r('app.color.c_accent'), $r('app.color.c_success'),
  $r('app.color.c_warning'), $r('app.color.c_danger')
];

/** 阅读页底部动作栏五动作（docs/10 §4-8：动作栏 56 纯图标；真实动作 W3+ 全接通）。 */
class ReadAction {
  icon: string = '';
  label: ResourceStr = '';

  constructor(icon: string, label: ResourceStr) {
    this.icon = icon;
    this.label = label;
  }
}

const READ_ACTIONS: ReadAction[] = [
  new ReadAction('↩', $r('app.string.read_action_reply')),
  new ReadAction('⇄', $r('app.string.read_action_reply_all')),
  new ReadAction('➤', $r('app.string.read_action_forward')),
  new ReadAction('📥', $r('app.string.read_action_archive')),
  new ReadAction('🗑', $r('app.string.read_action_delete'))
];

/** ThreadDto → 列表 UI 模型（头像色按 index 轮换五 token 色；空主题占位文案由宿主经资源解析传入）。 */
function toThreadItem(t: ThreadDto, idx: number, noSubject: string): ThreadItem {
  const avatar = t.fromText.trim().charAt(0).toUpperCase();
  return new ThreadItem(
    t.fromText,
    t.subject ?? noSubject,
    t.snippet,
    formatMailTime(t.lastAt),
    t.unreadCount > 0,
    t.unreadCount,
    avatar,
    AVATAR_COLORS[idx % AVATAR_COLORS.length]
  );
}

@Entry
@ComponentV2
struct Index {
  @Local bp: string = 'sm'; // sm | md | lg（GridRow onBreakpointChange 驱动，切换不重启不丢状态 UC-1）
  @Local drawerOpen: boolean = false;
  @Local selectedTab: number = 0;
  @Local selectedIndex: number = -1;
  @Local activeDest: string = 'aggregate';
  @Local listTitle: ResourceStr = $r('app.string.top_bar_title_inbox');

  // ── 核心数据（M3 W1~W2 真接线）──
  @Local accounts: AccountDto[] = [];
  @Local folders: FolderDto[] = [];
  @Local rawThreads: ThreadDto[] = [];
  @Local threads: ThreadItem[] = [];
  @Local currentAccountId: number = -1;
  @Local currentFolderId: number = -1; // -1 = 全账户聚合
  @Local syncState: string = 'idle'; // idle | syncing | failed
  @Local syncText: string = '';
  @Local bootError: string = '';

  // 阅读态
  @Local readMessages: MessageDto[] = [];
  @Local readSubject: string = '';

  // 撰写态
  @Local composeTo: string = '';
  @Local composeSubject: string = '';
  @Local composeBody: string = '';
  @Local composeBusy: boolean = false;
  @Local composeTip: string = '';

  navStack: NavPathStack = new NavPathStack();

  /** 资源字符串解析（[object Object] 修复：模板串内 $r 资源必须先 getStringSync 拿到实际文案再拼接）。 */
  private resStr(res: Resource): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    return ctx.resourceManager.getStringSync(res.id);
  }

  aboutToAppear(): void {
    this.restoreInitialTab();
    this.bootstrap();
  }

  /** 语言切换重建链消费端（TabPanes.applyLanguage 写 jmailInitialTab → replaceUrl 重建本页）：
   *  一次性读取该键并立即复位为 0——复位理由：信号语义仅对「本次重建」有效，残留值会让下次
   *  冷启误落非邮箱页；冷启无该键时保持 0 = 邮箱页，行为不变。
   *  （赋值放 aboutToAppear 而非 @Local 字段初始化器：AppStorage 可用性与赋值时机在此确定，
   *  且 build 首帧前完成，Tabs({ index }) 首绘即正确；上界 2 = 三 Tab（邮箱/搜索/设置）。） */
  private restoreInitialTab(): void {
    const initialTab = AppStorage.get<number>('jmailInitialTab');
    if (initialTab !== undefined && initialTab >= 0 && initialTab <= 2) {
      this.selectedTab = initialTab;
    }
    AppStorage.setOrCreate('jmailInitialTab', 0);
  }

  /** 启动加载（init 幂等单飞；EntryAbility 已并发 init，此处等待并兜底）。 */
  private async bootstrap(): Promise<void> {
    try {
      if (!JmailRepository.isInitialized()) {
        // EntryAbility 先行 init（AppStorage 携带 dataDir）；兜底等待其完成
        const dataDir = AppStorage.get<string>('jmailDataDir') ?? '';
        await JmailRepository.init(dataDir);
      }
      await this.loadAccounts();
    } catch (e) {
      this.bootError = (e as Error).message;
      this.syncState = 'failed';
      this.syncText = this.bootError;
    }
  }

  private async loadAccounts(): Promise<void> {
    this.accounts = await JmailRepository.listAccounts();
    if (this.accounts.length > 0 && this.currentAccountId < 0) {
      await this.selectAccount(this.accounts[0].id);
    } else if (this.accounts.length === 0) {
      this.threads = [];
      this.rawThreads = [];
      this.folders = [];
    }
  }

  private async selectAccount(accountId: number): Promise<void> {
    this.currentAccountId = accountId;
    try {
      this.folders = await JmailRepository.listFolders(accountId);
    } catch (e) {
      this.folders = [];
    }
    await this.loadThreads();
  }

  /** 会话列表分页加载（listThreads offset/limit；置顶优先 → 最近活跃排序由核心负责）。 */
  private async loadThreads(): Promise<void> {
    if (this.currentAccountId < 0) {
      return;
    }
    const folderId = this.currentFolderId >= 0 ? this.currentFolderId : null;
    try {
      this.rawThreads = await JmailRepository.listThreads(this.currentAccountId, folderId, 0, PAGE_SIZE);
      this.threads = this.rawThreads.map((t: ThreadDto, idx: number) => toThreadItem(t, idx, this.resStr($r('app.string.read_no_subject'))));
      this.syncState = 'idle';
      this.syncText = '';
    } catch (e) {
      this.syncState = 'failed';
      this.syncText = (e as Error).message;
    }
  }

  /** 顶栏刷新钮 / 同步：当前账户全量同步，进度芯片实时（threadsafe function）。 */
  private async runSync(): Promise<void> {
    if (this.currentAccountId < 0 || this.syncState === 'syncing') {
      return;
    }
    const accountId = this.currentAccountId;
    this.syncState = 'syncing';
    this.syncText = '';
    try {
      const report = await JmailRepository.syncAccount(accountId, (ev: SyncEventDto): void => {
        if (this.currentAccountId === accountId) {
          this.syncText = `${ev.kind}${ev.folder !== null ? ' · ' + ev.folder : ''}`;
        }
      });
      this.syncText = `+${report.pulledNew}`;
      this.syncState = 'idle';
      await this.loadFolders();
      await this.loadThreads();
    } catch (e) {
      this.syncState = 'failed';
      this.syncText = (e as Error).message;
    }
  }

  private async loadFolders(): Promise<void> {
    if (this.currentAccountId < 0) {
      return;
    }
    try {
      this.folders = await JmailRepository.listFolders(this.currentAccountId);
    } catch (e) {
      // 文件夹刷新失败不阻断列表
    }
  }

  /** 打开会话：listThreadMessages → 阅读态；compact 推栈 / medium-lg 右窗格就地替换。 */
  private async openThread(idx: number): Promise<void> {
    if (idx < 0 || idx >= this.rawThreads.length) {
      return;
    }
    const t = this.rawThreads[idx];
    this.selectedIndex = idx;
    this.readSubject = t.subject ?? this.resStr($r('app.string.read_no_subject'));
    try {
      this.readMessages = await JmailRepository.listThreadMessages(t.threadId, 0, 20);
      // 打开即整会话标记已读（docs/10 §5.3；SEEN 位本地生效 + STORE 回放）
      const seen = MsgFlags.SEEN;
      for (const m of this.readMessages) {
        if ((m.flags & seen) === 0) {
          await JmailRepository.setMessageFlags(m.id, m.flags | seen);
        }
      }
    } catch (e) {
      this.readMessages = [];
      this.syncState = 'failed';
      this.syncText = (e as Error).message;
    }
    if (this.bp === 'sm') {
      // compact：阅读页全屏推栈（docs/10 §2.3）；medium/lg 右窗格就地替换，不推栈（§3）
      this.navStack.pushPathByName('read', '');
    }
  }

  /** 抽屉导航（真数据 dest 协议）。 */
  private navigateDrawer(dest: string): void {
    if (dest === 'settings') {
      if (this.bp !== 'lg') {
        this.selectedTab = 2;
      }
    } else if (dest === 'wizard') {
      this.navStack.pushPathByName('wizard', '');
    } else if (dest === 'aggregate') {
      this.currentFolderId = -1;
      this.activeDest = dest;
      this.listTitle = $r('app.string.top_bar_title_inbox');
      this.loadThreads();
    } else if (dest.startsWith('account:')) {
      const id = Number(dest.substring('account:'.length));
      this.currentFolderId = -1;
      this.activeDest = dest;
      this.listTitle = this.accountLabel(id);
      this.selectAccount(id);
    } else if (dest.startsWith('folder:')) {
      const id = Number(dest.substring('folder:'.length));
      const f = this.folders.find((x: FolderDto) => x.id === id);
      if (f !== undefined) {
        if (f.accountId !== this.currentAccountId) {
          this.selectAccount(f.accountId);
        }
        this.currentFolderId = id;
        this.activeDest = dest;
        this.listTitle = f.displayName;
        this.loadThreads();
      }
    }
    if (this.bp !== 'lg') {
      this.drawerOpen = false;
    }
  }

  private accountLabel(accountId: number): string {
    const a = this.accounts.find((x: AccountDto) => x.id === accountId);
    return a !== undefined ? (a.displayName !== null && a.displayName !== '' ? a.displayName : a.email) : '';
  }

  @Builder
  tabItem(idx: number, icon: string, label: ResourceStr) {
    Column({ space: 2 }) {
      Text(icon)
        .fontSize(20)
        .fontColor(this.selectedTab === idx ? $r('app.color.c_primary') : $r('app.color.c_text_secondary'))
      Text(label)
        .fontSize(12)
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .fontColor(this.selectedTab === idx ? $r('app.color.c_primary') : $r('app.color.c_text_secondary'))
    }
    .justifyContent(FlexAlign.Center)
    .width('100%')
    .height('100%')
  }

  /** 推栈目的地注册（NavDestination builder；main_pages.json 零改动——页面内导航走 NavPathStack）。 */
  @Builder
  PageMap(name: string, param: object) {
    if (name === 'read') {
      NavDestination() {
        Column() {
          // 顶部线程条 56vp：返回 + 会话主题（docs/10 §4-8）
          Row({ space: 4 }) {
            Text('←')
              .fontSize(READ_BAR_ICON)
              .width($r('app.float.mobile_touch_target_min'))
              .height($r('app.float.mobile_touch_target_min'))
              .textAlign(TextAlign.Center)
              .fontColor($r('app.color.c_text'))
              .onClick(() => {
                this.navStack.pop();
              })
            Text(this.readSubject)
              .fontSize(16)
              .fontWeight(600)
              .fontColor($r('app.color.c_text'))
              .layoutWeight(1)
              .maxLines(1)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
          }
          .width('100%')
          .height($r('app.float.mobile_top_bar_height'))
          .padding({ left: 4, right: 8 })
          .backgroundColor($r('app.color.c_surface'))

          Divider()
            .color($r('app.color.c_border'))
            .strokeWidth(1)

          // 会话堆叠正文（safe_html Web 禁 JS / 纯文本双通道；docs/10 §7-1）
          MailThreadView({ messages: this.readMessages, subject: '' })

          // 底部动作栏 56vp：五动作（真实动作 W3+；本波占位）
          Row() {
            ForEach(READ_ACTIONS, (a: ReadAction) => {
              Column({ space: 2 }) {
                Text(a.icon)
                  .fontSize(20)
                  .fontColor($r('app.color.c_text'))
                Text(a.label)
                  .fontSize(12)
                  .fontColor($r('app.color.c_text_secondary'))
                  .maxLines(1)
              }
              .justifyContent(FlexAlign.Center)
              .width('100%')
              .height($r('app.float.mobile_action_bar_height'))
              .constraintSize({ minHeight: $r('app.float.mobile_touch_target_min') })
            }, (a: ReadAction) => a.icon)
          }
          .width('100%')
          .height($r('app.float.mobile_action_bar_height'))
          .backgroundColor($r('app.color.c_surface'))
          .border({ width: { top: 1 }, color: { top: $r('app.color.c_border') } })
        }
        .width('100%')
        .height('100%')
      }
        .hideTitleBar(true)
    } else if (name === 'compose') {
      // 撰写页全屏推栈（docs/10 §4-9 / A1）：收件人/主题/正文 + 发送（sendMail + processOutbox）
      NavDestination() {
        Column() {
          Row({ space: 4 }) {
            Text('←')
              .fontSize(READ_BAR_ICON)
              .width($r('app.float.mobile_touch_target_min'))
              .height($r('app.float.mobile_touch_target_min'))
              .textAlign(TextAlign.Center)
              .fontColor($r('app.color.c_text'))
              .onClick(() => {
                this.navStack.pop();
              })
            Text($r('app.string.fab_compose'))
              .fontSize(16)
              .fontWeight(600)
              .fontColor($r('app.color.c_text'))
              .layoutWeight(1)
          }
          .width('100%')
          .height($r('app.float.mobile_top_bar_height'))
          .padding({ left: 4, right: 16 })
          .backgroundColor($r('app.color.c_surface'))

          Divider()
            .color($r('app.color.c_border'))
            .strokeWidth(1)

          Column({ space: 10 }) {
            TextInput({ text: this.composeTo, placeholder: $r('app.string.compose_to') })
              .fontSize(14)
              .height($r('app.float.mobile_touch_target_min'))
              .width('100%')
              .backgroundColor($r('app.color.c_surface_alt'))
              .borderRadius(10)
              .onChange((v: string) => {
                this.composeTo = v;
              })
            TextInput({ text: this.composeSubject, placeholder: $r('app.string.compose_subject') })
              .fontSize(14)
              .height($r('app.float.mobile_touch_target_min'))
              .width('100%')
              .backgroundColor($r('app.color.c_surface_alt'))
              .borderRadius(10)
              .onChange((v: string) => {
                this.composeSubject = v;
              })
            TextArea({ text: this.composeBody, placeholder: $r('app.string.compose_body') })
              .fontSize(14)
              .height(220)
              .width('100%')
              .backgroundColor($r('app.color.c_surface_alt'))
              .borderRadius(10)
              .onChange((v: string) => {
                this.composeBody = v;
              })
            if (this.composeTip !== '') {
              Text(this.composeTip)
                .fontSize(12)
                .fontColor($r('app.color.c_text_secondary'))
                .width('100%')
            }
            Button($r('app.string.compose_send'))
              .width('100%')
              .height($r('app.float.mobile_touch_target_min'))
              .backgroundColor($r('app.color.c_primary'))
              .fontColor($r('app.color.c_on_brand'))
              .enabled(!this.composeBusy && this.composeTo.trim().length > 0)
              .onClick(() => {
                this.sendCompose();
              })
          }
          .width('100%')
          .layoutWeight(1)
          .alignItems(HorizontalAlign.Start)
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 12
          })
          .backgroundColor($r('app.color.c_bg'))
        }
        .width('100%')
        .height('100%')
      }
        .hideTitleBar(true)
    } else if (name === 'wizard') {
      // 账户向导（L3 全屏，docs/10 §5.8；表单+分探+入库+首同步）
      NavDestination() {
        AccountWizardPane({
          onFinished: (): void => {
            this.currentAccountId = -1;
            this.navStack.pop();
            this.loadAccounts();
          }
        })
      }
        .hideTitleBar(true)
    }
  }

  /** 撰写发送（07 §5 outbox 状态机：send 入队 → processOutbox 投递 → 回执提示）。 */
  private async sendCompose(): Promise<void> {
    if (this.currentAccountId < 0 || this.composeBusy) {
      return;
    }
    this.composeBusy = true;
    this.composeTip = '';
    try {
      const toList = this.composeTo.split(/[,;，；]/).map((s: string) => s.trim())
        .filter((s: string) => s.length > 0);
      const compose: ComposeInput = {
        accountId: this.currentAccountId,
        to: toList,
        cc: [],
        bcc: [],
        subject: this.composeSubject,
        bodyText: this.composeBody
      } as ComposeInput;
      await JmailRepository.sendMail(compose, []);
      const processed = await JmailRepository.processOutbox(this.currentAccountId, 5);
      this.composeTip = `${this.resStr($r('app.string.compose_sent_ok'))}（processed=${processed}）`;
      this.composeTo = '';
      this.composeSubject = '';
      this.composeBody = '';
      setTimeout(() => {
        this.navStack.pop();
      }, 600);
    } catch (e) {
      this.composeTip = (e as Error).message;
    }
    this.composeBusy = false;
  }

  build() {
    SideBarContainer(SideBarContainerType.Embed) {
      // 侧栏：抽屉内容（真数据：accounts/folders）；lg 形态抽屉退役、本组件作为常驻左树内联复用
      DrawerContent({
        activeDest: this.activeDest,
        accounts: this.accounts,
        folders: this.folders,
        onNavigate: (dest: string): void => {
          this.navigateDrawer(dest);
        }
      })

      // 主区
      Navigation(this.navStack) {
        if (this.bp === 'lg') {
          // expanded ≥840：三栏（左树/列表/阅读），底部导航退役（docs/10 §1.1 A2 / §11）
          GridRow({
            columns: { sm: 4, md: 8, lg: 12 },
            gutter: 12,
            breakpoints: { value: ['600vp', '840vp'], reference: BreakpointsReference.WindowSize }
          }) {
            GridCol({ span: { sm: 4, md: 0, lg: 3 } }) {
              DrawerContent({
                activeDest: this.activeDest,
                accounts: this.accounts,
                folders: this.folders,
                onNavigate: (dest: string): void => {
          this.navigateDrawer(dest);
        }
              })
            }
            GridCol({ span: { sm: 4, md: 8, lg: 5 } }) {
              ThreadListView({
                threads: this.threads,
                selectedIndex: this.selectedIndex,
                onSelect: (idx: number): void => {
                  this.openThread(idx);
                }
              })
            }
            GridCol({ span: { sm: 0, md: 0, lg: 4 } }) {
              MailThreadView({ messages: this.readMessages, subject: this.readSubject })
            }
          }
            .onBreakpointChange((bp: string) => {
              this.bp = bp;
            })
        } else {
          // compact/medium：底部三 Tab（barPosition=End；选中态 primary）
          Tabs({ barPosition: BarPosition.End, index: this.selectedTab }) {
            TabContent() {
              if (this.bp === 'md') {
                // medium 600–840：双栏 = 列表 320vp + 右阅读窗格（树仍在抽屉 B4）
                Row() {
                  ThreadListPane({
                    title: this.listTitle,
                    threads: this.threads,
                    selectedIndex: this.selectedIndex,
                    compact: false,
                    syncState: this.syncState,
                    syncText: this.syncText,
                    onSelect: (idx: number): void => {
                    this.openThread(idx);
                  },
                    onCompose: (): void => this.pushCompose(),
                    onToggleDrawer: (): void => this.toggleDrawer(),
                    onOpenSearch: (): void => {
                      this.selectedTab = 1;
                    },
                    onSync: (): void => {
                    this.runSync();
                  }
                  })
                    .width($r('app.float.thread_list_width'))
                  MailThreadView({ messages: this.readMessages, subject: this.readSubject })
                    .layoutWeight(1)
                }
                .width('100%')
                .height('100%')
              } else {
                // compact <600：单栏列表（阅读页推栈）
                ThreadListPane({
                  title: this.listTitle,
                  threads: this.threads,
                  selectedIndex: this.selectedIndex,
                  compact: true,
                  syncState: this.syncState,
                  syncText: this.syncText,
                  onSelect: (idx: number): void => {
                    this.openThread(idx);
                  },
                  onCompose: (): void => this.pushCompose(),
                  onToggleDrawer: (): void => this.toggleDrawer(),
                  onOpenSearch: (): void => {
                    this.selectedTab = 1;
                  },
                  onSync: (): void => {
                    this.runSync();
                  }
                })
              }
            }
              .tabBar(this.tabItem(0, '✉', $r('app.string.tab_mail')))

            TabContent() {
              SearchPane({
                onCompose: (): void => this.pushCompose(),
                onOpenThread: (threadId: number): void => {
                  // 搜索结果直达：切邮箱 Tab 并按 threadId 定位打开（保持搜索状态）
                  const idx = this.rawThreads.findIndex((t: ThreadDto) => t.threadId === threadId);
                  if (idx >= 0) {
                    this.selectedTab = 0;
                    this.openThread(idx);
                  } else {
                    this.selectedTab = 0;
                  }
                }
              })
            }
              .tabBar(this.tabItem(1, '🔍', $r('app.string.tab_search')))

            TabContent() {
              SettingsPane()
            }
              .tabBar(this.tabItem(2, '⚙', $r('app.string.tab_settings')))
          }
            .barHeight($r('app.float.mobile_bottom_nav_height'))
            .onChange((idx: number) => {
              this.selectedTab = idx;
            })
            .width('100%')
            .height('100%')
        }
      }
        .mode(NavigationMode.Auto) // sm 推栈语义（06 §3.2）；md/lg 内联渲染不受影响
        .navDestination(this.PageMap)
        .width('100%')
        .height('100%')
        .hideTitleBar(true)
    }
      .showSideBar(this.bp === 'lg' ? false : this.drawerOpen) // lg：抽屉退役（树常驻）；compact/medium：☰ 驱动
      .showControlButton(false) // 关闭 SideBarContainer 默认手柄：鸿蒙 7 上该按钮渲染为横线图标叠在同步芯片行上（遮挡同步芯片），抽屉开关由列表顶栏 ☰ 负责
      .autoHide(true) // 点击内容区自动收起
      .sideBarPosition(SideBarPosition.Start)
      .minContentWidth(SIDEBAR_MIN_WIDTH)
      .onChange((visible: boolean) => {
        if (this.bp !== 'lg') {
          this.drawerOpen = visible;
        }
      })
  }

  private toggleDrawer(): void {
    this.drawerOpen = !this.drawerOpen;
  }

  private pushCompose(): void {
    this.navStack.pushPathByName('compose', '');
  }
}
