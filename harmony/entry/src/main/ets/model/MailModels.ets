/**
 * Jmail 鸿蒙 M3 骨架占位数据模型（M3-W1~W2）。
 * 红线：占位数据全部虚构（演示口径，无真实人名/地址/邮件）；真实数据 M3-W5+ 经 commons/core（NAPI）接入，
 * UI 层零协议零 SQL（AGENTS.md 架构红线 2）。
 */

export class ThreadItem {
  from: string = '';
  subject: string = '';
  snippet: string = '';
  time: string = '';
  unread: boolean = false;
  unreadCount: number = 0;
  avatarText: string = '';
  avatarColor: ResourceColor = $r('app.color.c_primary');

  constructor(from: string, subject: string, snippet: string, time: string,
    unread: boolean, unreadCount: number, avatarText: string, avatarColor: ResourceColor) {
    this.from = from;
    this.subject = subject;
    this.snippet = snippet;
    this.time = time;
    this.unread = unread;
    this.unreadCount = unreadCount;
    this.avatarText = avatarText;
    this.avatarColor = avatarColor;
  }
}

/** 虚构演示数据：10 条会话（3 未读 + 7 已读），仅骨架走查用。 */
export function demoThreads(): ThreadItem[] {
  const list: ThreadItem[] = [];
  list.push(new ThreadItem('张三', 'Re: 合同评审第3稿', '合同要点已按你意见修改，详见附件标注部分，请复核。',
    '14:02', true, 2, '张', $r('app.color.c_primary')));
  list.push(new ThreadItem('李四', '【通知】系统备份完成', '本轮全量备份已完成，日志归档正常，无异常项。',
    '昨天', true, 1, '李', $r('app.color.c_accent')));
  list.push(new ThreadItem('王五', '周报 w49', '本周进展：联调环境恢复，接口冒烟通过 12 项。',
    '周一', true, 3, '王', $r('app.color.c_success')));
  list.push(new ThreadItem('赵六', '会议室预约确认', '周四 10:00-11:00 三层会议室已为您保留。',
    '周日', false, 0, '赵', $r('app.color.c_warning')));
  list.push(new ThreadItem('钱七', '季度对账单', '第三季度对账单已生成，明细见附表，如有疑问请回复。',
    '12-06', false, 0, '钱', $r('app.color.c_danger')));
  list.push(new ThreadItem('孙八', '文档评审邀请', '邀请你参与新文档的评审，预计阅读时间 20 分钟。',
    '12-05', false, 0, '孙', $r('app.color.c_primary')));
  list.push(new ThreadItem('周九', '出差报销进度', '你提交的报销单已进入财务复核环节。',
    '12-04', false, 0, '周', $r('app.color.c_accent')));
  list.push(new ThreadItem('吴十', '版本发布计划', '下月发布窗口初步定在第一个完整周，方案草稿见内链。',
    '12-02', false, 0, '吴', $r('app.color.c_success')));
  list.push(new ThreadItem('郑十一', '培训报名回执', '你的报名信息已收到，开课前一天将发送提醒。',
    '12-01', false, 0, '郑', $r('app.color.c_warning')));
  list.push(new ThreadItem('王十二', '设备巡检通知', '本月设备例行巡检安排在本周五下午，请留人配合。',
    '11-30', false, 0, '王', $r('app.color.c_danger')));
  return list;
}
