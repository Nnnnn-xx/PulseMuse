use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize)]
pub struct WaveStep {
    pub strength: f64,
    pub seconds: f64,
}

/// 波形播放状态快照，供状态查询与界面展示。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct WaveInfo {
    pub active: bool,
    #[serde(rename = "loop")]
    pub loop_: bool,
    pub index: usize,
    pub total: usize,
    pub strength: f64,
    pub remaining: f64,
    pub elapsed: f64,
    pub duration: f64,
}

impl WaveInfo {
    pub fn from_sequencer(sequencer: &WaveSequencer, now: Instant) -> Self {
        match sequencer.current() {
            Some(step) => WaveInfo {
                active: true,
                loop_: sequencer.is_loop(),
                index: sequencer.index() + 1,
                total: sequencer.len(),
                strength: step.strength,
                remaining: (sequencer.remaining(now) * 100.0).round() / 100.0,
                elapsed: (sequencer.elapsed(now) * 100.0).round() / 100.0,
                duration: (sequencer.total_seconds() * 100.0).round() / 100.0,
            },
            None => WaveInfo::default(),
        }
    }
}

impl WaveStep {
    /// 0..100% 映射到设备强度 0..50。
    pub fn level(&self) -> u8 {
        (self.strength * 50.0 / 100.0).round().clamp(0.0, 50.0) as u8
    }
}

fn number(value: Option<&Value>, field: &str) -> Result<f64, String> {
    match value {
        Some(Value::Number(n)) => n
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("{field} 必须是数字")),
        _ => Err(format!("{field} 必须是数字")),
    }
}

/// 单个步骤允许的最长时长（秒），避免 `Duration::from_secs_f64` 溢出导致 worker 线程 panic。
pub const MAX_STEP_SECONDS: f64 = 3600.0;

/// 校验已构造的波形步骤，供桌面 JSON、FFI 与核心入口复用。
pub fn validate_steps(steps: &[WaveStep]) -> Result<(), String> {
    if steps.is_empty() {
        return Err("波形至少需要一个步骤".into());
    }
    for (i, step) in steps.iter().enumerate() {
        let idx = i + 1;
        if !step.strength.is_finite() || !(0.0..=100.0).contains(&step.strength) {
            return Err(format!(
                "第 {idx} 步的 strength 超出范围 0..100（收到 {}）",
                step.strength
            ));
        }
        if !step.seconds.is_finite() || step.seconds <= 0.0 {
            return Err(format!(
                "第 {idx} 步的 seconds 必须大于 0（收到 {}）",
                step.seconds
            ));
        }
        if step.seconds > MAX_STEP_SECONDS {
            return Err(format!(
                "第 {idx} 步的 seconds 不能超过 {MAX_STEP_SECONDS}（收到 {}）",
                step.seconds
            ));
        }
    }
    Ok(())
}

/// 校验并规范化步骤：接受数组或单个步骤对象。
pub fn parse_steps(raw: &Value) -> Result<Vec<WaveStep>, String> {
    let items: Vec<&Value> = match raw {
        Value::Array(arr) if !arr.is_empty() => arr.iter().collect(),
        Value::Array(_) => return Err("\"steps\" 必须是非空数组".into()),
        Value::Object(_) => vec![raw],
        _ => return Err("\"steps\" 必须是非空数组".into()),
    };
    let mut steps = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let idx = i + 1;
        let obj = item
            .as_object()
            .ok_or_else(|| format!("第 {idx} 步必须是对象（包含 strength 和 seconds）"))?;
        let strength = number(obj.get("strength"), &format!("第 {idx} 步的 strength"))?;
        let seconds = number(obj.get("seconds"), &format!("第 {idx} 步的 seconds"))?;
        if !(0.0..=100.0).contains(&strength) {
            return Err(format!(
                "第 {idx} 步的 strength 超出范围 0..100（收到 {strength}）"
            ));
        }
        if seconds <= 0.0 {
            return Err(format!("第 {idx} 步的 seconds 必须大于 0（收到 {seconds}）"));
        }
        if seconds > MAX_STEP_SECONDS {
            return Err(format!(
                "第 {idx} 步的 seconds 不能超过 {MAX_STEP_SECONDS}（收到 {seconds}）"
            ));
        }
        steps.push(WaveStep { strength, seconds });
    }
    validate_steps(&steps)?;
    Ok(steps)
}

#[derive(Default)]
pub struct WaveSequencer {
    steps: Vec<WaveStep>,
    loop_: bool,
    index: Option<usize>,
    deadline: Option<Instant>,
    started_at: Option<Instant>,
    total_seconds: f64,
}

impl WaveSequencer {
    pub fn active(&self) -> bool {
        self.index.is_some()
    }

    pub fn current(&self) -> Option<&WaveStep> {
        self.index.and_then(|i| self.steps.get(i))
    }

    pub fn index(&self) -> usize {
        self.index.unwrap_or(0)
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_loop(&self) -> bool {
        self.loop_
    }

    pub fn start(&mut self, steps: Vec<WaveStep>, loop_: bool, now: Instant) -> WaveStep {
        let first = steps[0].clone();
        self.deadline = Some(now + Duration::from_secs_f64(first.seconds));
        self.started_at = Some(now);
        self.total_seconds = steps.iter().map(|step| step.seconds).sum();
        self.steps = steps;
        self.loop_ = loop_;
        self.index = Some(0);
        first
    }

    /// 推进到 now：返回 (需要写入的新步骤或 None, 是否仍在播放)。
    pub fn tick(&mut self, now: Instant) -> (Option<WaveStep>, bool) {
        let Some(idx) = self.index else {
            return (None, false);
        };
        let Some(deadline) = self.deadline else {
            return (None, false);
        };
        if now < deadline {
            return (None, true);
        }
        let mut next = idx + 1;
        if next >= self.steps.len() {
            if !self.loop_ {
                self.stop();
                return (None, false);
            }
            next = 0;
        }
        self.index = Some(next);
        let step = self.steps[next].clone();
        let target = deadline + Duration::from_secs_f64(step.seconds);
        self.deadline = Some(if target <= now {
            now + Duration::from_secs_f64(step.seconds)
        } else {
            target
        });
        (Some(step), true)
    }

    pub fn remaining(&self, now: Instant) -> f64 {
        self.deadline
            .map(|d| d.saturating_duration_since(now).as_secs_f64())
            .unwrap_or(0.0)
    }

    pub fn total_seconds(&self) -> f64 {
        self.total_seconds
    }

    pub fn elapsed(&self, now: Instant) -> f64 {
        let Some(started) = self.started_at else {
            return 0.0;
        };
        let elapsed = now.saturating_duration_since(started).as_secs_f64();
        if self.loop_ {
            elapsed
        } else {
            elapsed.min(self.total_seconds)
        }
    }

    pub fn stop(&mut self) {
        self.steps.clear();
        self.index = None;
        self.deadline = None;
        self.started_at = None;
        self.total_seconds = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn steps() -> Vec<WaveStep> {
        parse_steps(&json!([
            {"strength": 30, "seconds": 5},
            {"strength": 50, "seconds": 10},
            {"strength": 10, "seconds": 20}
        ]))
        .unwrap()
    }

    #[test]
    fn validates_and_maps() {
        let s = steps();
        assert_eq!(s.iter().map(WaveStep::level).collect::<Vec<_>>(), vec![15, 25, 5]);
        assert_eq!(parse_steps(&json!({"strength": 30, "seconds": 10})).unwrap().len(), 1);
        for bad in [
            json!([]),
            json!(null),
            json!([{"strength": 101, "seconds": 1}]),
            json!([{"strength": -1, "seconds": 1}]),
            json!([{"strength": 30, "seconds": 0}]),
            json!([{"strength": true, "seconds": 1}]),
            json!([{"strength": 30}]),
            json!(["x"]),
        ] {
            assert!(parse_steps(&bad).is_err(), "should reject {bad}");
        }
    }

    #[test]
    fn wave_info_reports_progress() {
        let now = Instant::now();
        let mut seq = WaveSequencer::default();
        assert_eq!(WaveInfo::from_sequencer(&seq, now), WaveInfo::default());
        seq.start(steps(), false, now);
        let info = WaveInfo::from_sequencer(&seq, now + Duration::from_secs_f64(2.0));
        assert!(info.active);
        assert_eq!(info.index, 1);
        assert_eq!(info.total, 3);
        assert_eq!(info.strength, 30.0);
        assert_eq!(info.remaining, 3.0);
        assert_eq!(info.elapsed, 2.0);
        assert_eq!(info.duration, 35.0);
    }

    #[test]
    fn runs_sequence_once_and_loops() {
        let now = Instant::now();
        let s = steps();
        let mut seq = WaveSequencer::default();
        let first = seq.start(s.clone(), false, now);
        assert_eq!(first.level(), 15);
        assert_eq!(seq.total_seconds(), 35.0);
        assert_eq!(seq.elapsed(now + Duration::from_secs_f64(5.0)), 5.0);
        assert!(seq.tick(now + Duration::from_secs_f64(4.99)).0.is_none());
        let (step, alive) = seq.tick(now + Duration::from_secs_f64(5.0));
        assert_eq!(step.unwrap().level(), 25);
        assert!(alive);
        assert_eq!(seq.tick(now + Duration::from_secs_f64(15.0)).0.unwrap().level(), 5);
        assert!(seq.tick(now + Duration::from_secs_f64(34.99)).1);
        let (none, alive) = seq.tick(now + Duration::from_secs_f64(35.0));
        assert!(none.is_none() && !alive && !seq.active());
        assert_eq!(seq.total_seconds(), 0.0);

        let mut looped = WaveSequencer::default();
        looped.start(s.clone(), true, now);
        assert_eq!(
            looped.tick(now + Duration::from_secs_f64(5.0)).0.unwrap().level(),
            25
        );
        assert_eq!(
            looped.tick(now + Duration::from_secs_f64(15.0)).0.unwrap().level(),
            5
        );
        let (step, alive) = looped.tick(now + Duration::from_secs_f64(35.0));
        assert_eq!(step.unwrap().level(), 15);
        assert!(alive && looped.active());
        assert_eq!(looped.index(), 0);
        assert_eq!(looped.elapsed(now + Duration::from_secs_f64(40.0)), 40.0);

        let one = parse_steps(&json!({"strength": 30, "seconds": 10})).unwrap();
        let mut single = WaveSequencer::default();
        single.start(one.clone(), false, now);
        assert!(single.tick(now + Duration::from_secs(10)).1 == false);
        let mut looping_single = WaveSequencer::default();
        looping_single.start(one, true, now);
        assert!(looping_single.tick(now + Duration::from_secs(10)).0.is_some());
    }
}
