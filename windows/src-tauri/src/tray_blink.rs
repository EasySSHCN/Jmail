// 2026-12-26 相关改进：Windows 托盘新邮件提示——纯双态图标闪烁状态机。
//
// 设计（docs/Windows托盘未读闪烁-设计-20261226.md）：
// - 取消角标/红点/数字/overlay；普通态 `tray-32.png`（红底白 J）与提示态
//   `tray-blink-32.png`（白底红 J）按 600ms 交替；
// - 仅在「未读合计 > 0」且未被用户「查看」确认（paused=false）时闪烁；
// - ack（左键托盘 / openThread 成功 / 标已读）→ 停闪、静态普通图标、paused=true；
// - 新邮件 → 清除 paused，若 unread>0 则起闪；
// - unread=0 → 停闪、普通图标、复位 paused（与降级标记）；
// - 多账号由前端汇总为一个 unread 布尔，本状态机无账号分支。
//
// 本模块是纯逻辑（不触碰 Tauri/tray/async）；真实 set_icon 与单一时钟循环在
// commands.rs（spawn_tray_blink_loop / execute_tray_blink_plan_locked）。状态机用
// `running + generation` 防重：任一时刻至多一个有效循环，旧循环代次失效后
// 于下一拍退出（ack/清零/降级/退出都不会留下继续 set_icon 的任务）。
//
// 并发约定（独立复核 §2.7 / r6b §1.2 修复）：`AppState.tray_blink` 的 Mutex 同时是
// 「操作锁」。所有路径（tick / ack / 清零 / 降级 / 新邮件 / 退出）都必须在同一临界区内
// 完成「状态迁移 + set_icon」；循环侧用 `tick_and_write` 把取相位与写图标锁在一起。
// 并且所有 `set_icon` 均在主线程执行（commands.rs `run_tray_blink_on_main_thread` /
// 主线程节拍闭包 `tick_tray_blink_on_main_thread`）：worker 只投递任务、不持锁等待
// 主线程，主线程闭包内持锁调用 Tauri `set_icon`（主线程调用内联执行，不跨线程阻塞），
// 因此既无旧 tick 覆盖普通图标的竞态，也无锁-主线程互等死锁。

/// 双态闪烁节拍（设计建议 500–800ms，取 600ms）。
pub const BLINK_INTERVAL_MS: u64 = 600;

/// 托盘图标相位：普通（红底白 J）/ 提示（白底红 J，纯图标无 overlay）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BlinkPhase {
    #[default]
    Normal,
    Blink,
}

impl BlinkPhase {
    pub fn flipped(self) -> Self {
        match self {
            BlinkPhase::Normal => BlinkPhase::Blink,
            BlinkPhase::Blink => BlinkPhase::Normal,
        }
    }
}

/// 状态迁移后壳侧需要执行的图标/循环计划。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayBlinkPlan {
    /// 无需动作（例如已在闪烁中继续、paused 时忽略 unread>0）。
    None,
    /// 立即显示静态普通图标（停止闪烁，无循环）。
    Normal,
    /// 确保以 generation 为代次的单一 600ms 循环运行；调用方先显示普通图标再派生循环。
    EnsureRunning { generation: u64 },
}

/// 托盘闪烁状态机（放在 AppState.tray_blink: Mutex<TrayBlinkState>）。
#[derive(Debug, Default)]
pub struct TrayBlinkState {
    unread: bool,
    paused: bool,
    degraded: bool,
    running: bool,
    phase: BlinkPhase,
    generation: u64,
}

impl TrayBlinkState {
    /// `set_tray_unread_state(unread, tooltip)` 的 unread 分量。
    /// unread=0 → 停闪、普通图标、复位 paused 与降级标记；
    /// unread>0 且未 paused/未降级 → 启动或继续闪烁。
    pub fn set_unread_state(&mut self, unread: bool) -> TrayBlinkPlan {
        self.unread = unread;
        if !unread {
            self.paused = false;
            self.degraded = false;
            self.stop();
            self.phase = BlinkPhase::Normal;
            TrayBlinkPlan::Normal
        } else if self.paused || self.degraded || self.running {
            TrayBlinkPlan::None
        } else {
            self.start()
        }
    }

    /// 查看/打开/标已读：停止闪烁、静态普通图标、paused=true。
    pub fn ack(&mut self) -> TrayBlinkPlan {
        self.paused = true;
        self.stop();
        self.phase = BlinkPhase::Normal;
        TrayBlinkPlan::Normal
    }

    /// 新邮件到达：清除 paused（及降级标记以便重新尝试闪烁）；unread>0 起闪。
    pub fn notify_new_mail(&mut self) -> TrayBlinkPlan {
        self.paused = false;
        self.degraded = false;
        if self.unread && !self.running {
            self.start()
        } else {
            TrayBlinkPlan::None
        }
    }

    /// 循环节拍：仅当仍为当前代次且运行中才翻转相位；否则返回 None（循环退出）。
    pub fn tick(&mut self, generation: u64) -> Option<BlinkPhase> {
        if !self.running || generation != self.generation {
            return None;
        }
        self.phase = self.phase.flipped();
        Some(self.phase)
    }

    /// 在操作锁内原子执行「取节拍相位 + 写图标」：`write_icon` 只在代次仍有效时被调用，
    /// 且调用方必须仍持有 `AppState.tray_blink` 的锁直至本函数返回（runtime 在主线程
    /// 节拍闭包 `tick_tray_blink_on_main_thread` 内调用）。这样旧 tick 要么先完成写入
    /// （随后被 ack/清零在同一把锁内写入的普通图标覆盖），要么在写图标前看到代次失效
    /// 而返回 None——不存在「ack 写 Normal 后旧 tick 又写 Blink」。
    pub fn tick_and_write<T>(
        &mut self,
        generation: u64,
        write_icon: impl FnOnce(BlinkPhase) -> T,
    ) -> Option<(BlinkPhase, T)> {
        let phase = self.tick(generation)?;
        let out = write_icon(phase);
        Some((phase, out))
    }

    /// set_icon 失败：停止闪烁并标记降级（静态 `tray-blink-32.png`），在飞循环代次失效。
    pub fn degrade(&mut self) {
        self.degraded = true;
        self.stop();
        self.phase = BlinkPhase::Blink;
    }

    /// 退出/清理：停止并让在飞循环代次失效，后续 tick 一律 None。
    pub fn shutdown(&mut self) {
        self.running = false;
        self.generation = self.generation.wrapping_add(1);
    }

    fn start(&mut self) -> TrayBlinkPlan {
        self.running = true;
        self.phase = BlinkPhase::Normal;
        self.generation = self.generation.wrapping_add(1);
        TrayBlinkPlan::EnsureRunning {
            generation: self.generation,
        }
    }

    fn stop(&mut self) {
        self.running = false;
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn is_degraded(&self) -> bool {
        self.degraded
    }

    pub fn phase(&self) -> BlinkPhase {
        self.phase
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blink_interval_is_600ms() {
        assert_eq!(BLINK_INTERVAL_MS, 600);
        assert!((500..=800).contains(&BLINK_INTERVAL_MS), "节拍落在设计建议区间");
    }

    #[test]
    fn unread_starts_blink_and_ticks_alternate() {
        let mut s = TrayBlinkState::default();
        let plan = s.set_unread_state(true);
        let TrayBlinkPlan::EnsureRunning { generation } = plan else {
            panic!("unread>0 且未 paused 应起闪: {plan:?}");
        };
        assert!(s.is_running() && !s.is_paused());
        assert_eq!(s.phase(), BlinkPhase::Normal, "起始普通态");
        assert_eq!(s.tick(generation), Some(BlinkPhase::Blink));
        assert_eq!(s.tick(generation), Some(BlinkPhase::Normal));
        assert_eq!(s.tick(generation), Some(BlinkPhase::Blink));
    }

    #[test]
    fn repeated_unread_continues_without_spawning_second_loop() {
        let mut s = TrayBlinkState::default();
        let TrayBlinkPlan::EnsureRunning { generation } = s.set_unread_state(true) else {
            panic!("应起闪");
        };
        // 后续 unread 刷新（含多账号聚合 unread>0 的连续上报）不重启/不派生第二个循环
        for _ in 0..5 {
            assert_eq!(s.set_unread_state(true), TrayBlinkPlan::None);
            assert_eq!(s.generation(), generation, "代次不变 → 仍只有原循环有效");
        }
        assert_eq!(s.tick(generation), Some(BlinkPhase::Blink));
    }

    #[test]
    fn ack_stops_blink_marks_paused_and_invalidates_loop() {
        let mut s = TrayBlinkState::default();
        let TrayBlinkPlan::EnsureRunning { generation } = s.set_unread_state(true) else {
            panic!("应起闪");
        };
        assert_eq!(s.tick(generation), Some(BlinkPhase::Blink));
        assert_eq!(s.ack(), TrayBlinkPlan::Normal, "ack → 静态普通图标");
        assert!(s.is_paused(), "ack 后 paused=true");
        assert!(!s.is_running());
        assert_eq!(s.phase(), BlinkPhase::Normal);
        assert_eq!(s.tick(generation), None, "旧循环代次失效，下一拍退出");
        // ack 后未读仍 >0 的刷新不得重新起闪
        assert_eq!(s.set_unread_state(true), TrayBlinkPlan::None);
        assert!(!s.is_running());
        // ack 幂等
        assert_eq!(s.ack(), TrayBlinkPlan::Normal);
    }

    #[test]
    fn new_mail_clears_paused_and_restarts_blink() {
        let mut s = TrayBlinkState::default();
        let TrayBlinkPlan::EnsureRunning { generation: g1 } = s.set_unread_state(true) else {
            panic!("应起闪");
        };
        s.ack();
        assert_eq!(s.tick(g1), None);
        let plan = s.notify_new_mail();
        let TrayBlinkPlan::EnsureRunning { generation: g2 } = plan else {
            panic!("新邮件应重新起闪: {plan:?}");
        };
        assert_ne!(g1, g2, "新循环代次");
        assert!(!s.is_paused());
        assert_eq!(s.tick(g1), None, "旧循环仍失效");
        assert_eq!(s.tick(g2), Some(BlinkPhase::Blink));
    }

    #[test]
    fn new_mail_with_zero_unread_does_not_start_blink() {
        let mut s = TrayBlinkState::default();
        s.ack(); // paused=true，但 unread 仍 false
        assert_eq!(s.notify_new_mail(), TrayBlinkPlan::None);
        assert!(!s.is_running());
        assert!(!s.is_paused(), "notify 清除 paused");
        let plan = s.set_unread_state(true);
        assert!(matches!(plan, TrayBlinkPlan::EnsureRunning { .. }), "{plan:?}");
        assert!(s.is_running());
    }

    #[test]
    fn unread_zero_stops_resets_paused_and_allows_restart() {
        let mut s = TrayBlinkState::default();
        let TrayBlinkPlan::EnsureRunning { generation } = s.set_unread_state(true) else {
            panic!("应起闪");
        };
        s.ack();
        assert!(s.is_paused());
        assert_eq!(s.set_unread_state(false), TrayBlinkPlan::Normal);
        assert!(!s.is_running());
        assert!(!s.is_paused(), "unread=0 复位 paused");
        assert!(!s.is_degraded());
        assert_eq!(s.phase(), BlinkPhase::Normal);
        assert_eq!(s.tick(generation), None);
        // 清零后下一封新邮件（聚合 unread>0）重新起闪
        let plan = s.set_unread_state(true);
        assert!(matches!(plan, TrayBlinkPlan::EnsureRunning { .. }), "{plan:?}");
    }

    #[test]
    fn unread_zero_while_paused_shows_normal_and_resets() {
        let mut s = TrayBlinkState::default();
        s.set_unread_state(true);
        s.ack();
        assert_eq!(s.set_unread_state(false), TrayBlinkPlan::Normal);
        assert!(!s.is_paused());
        assert!(!s.is_running());
    }

    #[test]
    fn multi_account_has_no_special_branch_single_aggregate_state() {
        // 前端把各账号收件箱未读求和为 unread 布尔；壳侧只认聚合值，无账号参数/分支。
        let mut s = TrayBlinkState::default();
        assert_eq!(s.set_unread_state(true), TrayBlinkPlan::EnsureRunning { generation: 1 });
        // 账号 A 清零但账号 B 仍 >0 → 前端聚合仍 true：继续闪烁，不重建
        assert_eq!(s.set_unread_state(true), TrayBlinkPlan::None);
        assert!(s.is_running());
        // 全部账号清零 → 聚合 false：停止
        assert_eq!(s.set_unread_state(false), TrayBlinkPlan::Normal);
        assert!(!s.is_running());
        // 新邮件（任意账号）→ 聚合 true：重新起闪，行为与首封一致
        assert!(matches!(
            s.set_unread_state(true),
            TrayBlinkPlan::EnsureRunning { .. }
        ));
    }

    #[test]
    fn icon_failure_degrades_to_static_blink_and_stops() {
        let mut s = TrayBlinkState::default();
        let TrayBlinkPlan::EnsureRunning { generation } = s.set_unread_state(true) else {
            panic!("应起闪");
        };
        s.degrade();
        assert!(s.is_degraded());
        assert!(!s.is_running());
        assert_eq!(s.phase(), BlinkPhase::Blink, "降级静态 = tray-blink-32.png");
        assert_eq!(s.tick(generation), None, "降级后循环失效");
        // 降级期间 unread>0 的刷新不得重新起闪
        assert_eq!(s.set_unread_state(true), TrayBlinkPlan::None);
        assert!(!s.is_running());
        // 新邮件允许重新尝试闪烁（清除降级标记）
        let plan = s.notify_new_mail();
        let TrayBlinkPlan::EnsureRunning { generation: g2 } = plan else {
            panic!("新邮件应重试起闪: {plan:?}");
        };
        assert!(!s.is_degraded());
        assert_eq!(s.tick(g2), Some(BlinkPhase::Blink));
        // 清零同时复位降级标记
        s.degrade();
        assert_eq!(s.set_unread_state(false), TrayBlinkPlan::Normal);
        assert!(!s.is_degraded());
        assert!(!s.is_paused());
    }

    #[test]
    fn shutdown_stops_loop_without_icon_work() {
        let mut s = TrayBlinkState::default();
        let TrayBlinkPlan::EnsureRunning { generation } = s.set_unread_state(true) else {
            panic!("应起闪");
        };
        s.shutdown();
        assert!(!s.is_running());
        assert_eq!(s.tick(generation), None);
    }

    #[test]
    fn stale_generation_tick_is_ignored() {
        let mut s = TrayBlinkState::default();
        let TrayBlinkPlan::EnsureRunning { generation } = s.set_unread_state(true) else {
            panic!("应起闪");
        };
        assert_eq!(s.tick(generation + 1), None, "非当代次不翻转");
        assert_eq!(s.phase(), BlinkPhase::Normal);
        assert_eq!(s.tick(generation), Some(BlinkPhase::Blink));
    }

    // ── 独立复核 §2.7：状态迁移 + set_icon 串行化（旧 tick 晚到不覆盖普通图标）────────

    #[test]
    fn late_tick_after_ack_does_not_overwrite_normal_icon() {
        let mut s = TrayBlinkState::default();
        let TrayBlinkPlan::EnsureRunning { generation } = s.set_unread_state(true) else {
            panic!("应起闪");
        };
        // ack 先执行：状态转 paused + Normal，并在同一操作锁内写普通图标。
        assert_eq!(s.ack(), TrayBlinkPlan::Normal);
        let mut writes: Vec<BlinkPhase> = Vec::new();
        // 旧循环 tick 晚到：同一把锁内复核代次失败 → 写图标回调不得被调用。
        let late = s.tick_and_write(generation, |phase| writes.push(phase));
        assert!(late.is_none(), "旧代次不得再写图标");
        assert!(writes.is_empty(), "ack 后旧 tick 不得覆盖普通图标");
        assert_eq!(s.phase(), BlinkPhase::Normal);
        assert!(!s.is_running());
    }

    #[test]
    fn late_tick_after_unread_zero_does_not_overwrite_normal_icon() {
        let mut s = TrayBlinkState::default();
        let TrayBlinkPlan::EnsureRunning { generation } = s.set_unread_state(true) else {
            panic!("应起闪");
        };
        // 未读清零先执行：停闪 + 普通相位（同一操作锁内写普通图标）。
        assert_eq!(s.set_unread_state(false), TrayBlinkPlan::Normal);
        let mut writes: Vec<BlinkPhase> = Vec::new();
        let late = s.tick_and_write(generation, |phase| writes.push(phase));
        assert!(late.is_none(), "清零后旧代次不得再写图标");
        assert!(writes.is_empty(), "清零后旧 tick 不得覆盖普通图标");
        assert_eq!(s.phase(), BlinkPhase::Normal);
    }

    #[test]
    fn tick_and_write_writes_current_generation_phase() {
        let mut s = TrayBlinkState::default();
        let TrayBlinkPlan::EnsureRunning { generation } = s.set_unread_state(true) else {
            panic!("应起闪");
        };
        let mut writes: Vec<BlinkPhase> = Vec::new();
        let got = s.tick_and_write(generation, |phase| writes.push(phase));
        assert_eq!(got.map(|(phase, ())| phase), Some(BlinkPhase::Blink));
        assert_eq!(writes, vec![BlinkPhase::Blink]);
    }

    #[test]
    fn concurrent_ack_and_tick_serialized_final_icon_is_normal() {
        use std::sync::{Arc, Barrier, Mutex};
        use std::thread;

        for _ in 0..200 {
            let state = Arc::new(Mutex::new(TrayBlinkState::default()));
            let generation = {
                let mut s = state.lock().expect("state lock");
                match s.set_unread_state(true) {
                    TrayBlinkPlan::EnsureRunning { generation } => generation,
                    other => panic!("应起闪: {other:?}"),
                }
            };
            let icon = Arc::new(Mutex::new(BlinkPhase::Normal));
            let barrier = Arc::new(Barrier::new(2));

            // 循环线程：同一把操作锁内 tick_and_write（取相位 + 写图标）。
            let (s1, i1, b1) = (Arc::clone(&state), Arc::clone(&icon), Arc::clone(&barrier));
            let t_tick = thread::spawn(move || {
                b1.wait();
                let mut s = s1.lock().expect("state lock");
                let _ = s.tick_and_write(generation, |phase| {
                    *i1.lock().expect("icon lock") = phase;
                });
            });
            // ack 线程：同一把操作锁内 ack + 写普通图标。
            let (s2, i2, b2) = (Arc::clone(&state), Arc::clone(&icon), Arc::clone(&barrier));
            let t_ack = thread::spawn(move || {
                b2.wait();
                let mut s = s2.lock().expect("state lock");
                let plan = s.ack();
                assert_eq!(plan, TrayBlinkPlan::Normal);
                *i2.lock().expect("icon lock") = BlinkPhase::Normal;
            });
            t_tick.join().expect("tick thread");
            t_ack.join().expect("ack thread");

            let final_icon = *icon.lock().expect("icon lock");
            assert_eq!(
                final_icon,
                BlinkPhase::Normal,
                "ack 后最终必须是普通静态图标（旧 tick 不得覆盖）"
            );
            let s = state.lock().expect("state lock");
            assert!(!s.is_running());
            assert!(s.is_paused());
        }
    }
}
