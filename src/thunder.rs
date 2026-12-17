use crate::{HEIGHT, SpriteInstance, WIDTH, rnd};

struct BoltSegment {
    from: [f32; 2],
    to: [f32; 2],
    width: f32,
}

// APK weather3d 只有 RAIN；这是桌面雷阵雨额外的无声闪电效果。
// 每次雷击包含两次短闪，间隔数秒，切换天气会创建全新的状态。
pub(crate) struct ThunderEffect {
    age: f32,
    segments: Vec<BoltSegment>,
}

impl ThunderEffect {
    pub(crate) fn new() -> Self {
        let mut effect = Self { age: -0.8, segments: Vec::new() };
        effect.make_bolt();
        effect
    }

    pub(crate) fn update(&mut self, dt: f32) {
        self.age += dt;
        if self.age >= 0.7 {
            self.age = -(3.4 + rnd() * 3.2);
            self.make_bolt();
        }
    }

    pub(crate) fn intensity(&self) -> f32 {
        fn pulse(t: f32, start: f32, end: f32, peak: f32) -> f32 {
            if t < start || t >= end { return 0.0; }
            let attack = 0.025;
            ((t - start) / attack).min(1.0) * ((end - t) / (end - start - attack)).min(1.0) * peak
        }
        pulse(self.age, 0.0, 0.14, 1.0) + pulse(self.age, 0.20, 0.46, 0.85)
    }

    fn make_bolt(&mut self) {
        self.segments.clear();
        // 放在大温度与右上天气图标之间，避免闪电压住预报文字。
        let origin = 254.0 + rnd() * 22.0;
        let mut point = [origin, -8.0];
        let mut points = vec![point];
        for i in 0..8 {
            let next = [
                (origin + (rnd() - 0.5) * 36.0).clamp(234.0, 286.0),
                (10.0 + i as f32 * 14.0 + rnd() * 5.0).min(120.0),
            ];
            self.segments.push(BoltSegment { from: point, to: next, width: 1.0 });
            points.push(next);
            point = next;
        }
        for (index, direction) in [(3, -1.0), (5, 1.0)] {
            let mut point = points[index];
            for _ in 0..3 {
                let next = [
                    (point[0] + direction * (8.0 + rnd() * 14.0)).clamp(230.0, 292.0),
                    (point[1] + 6.0 + rnd() * 9.0).min(124.0),
                ];
                self.segments.push(BoltSegment { from: point, to: next, width: 0.55 });
                point = next;
            }
        }
    }

    pub(crate) fn collect(&self, out: &mut Vec<(&'static str, SpriteInstance)>) {
        if !cfg!(test) && !crate::ui_feedback::motion_allowed() { return; }
        let intensity = self.intensity();
        if intensity <= 0.0 { return; }
        out.push(("lightning_0_sky", SpriteInstance {
            rect: [0.0, 0.0, WIDTH as f32, HEIGHT as f32],
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [1.0, 1.0, 1.0, intensity * 0.18],
            flags: [0.0; 4],
        }));
        for segment in &self.segments {
            let dx = segment.to[0] - segment.from[0];
            let dy = segment.to[1] - segment.from[1];
            let length = dx.hypot(dy);
            let center = [(segment.from[0] + segment.to[0]) * 0.5, (segment.from[1] + segment.to[1]) * 0.5];
            // quad 的长轴为 Y，因此从竖直方向计算旋转角。
            let rotation = (-dx).atan2(dy);
            for (texture, width, alpha, tint) in [
                ("lightning_1_glow", 10.0, 0.07, [0.64, 0.79, 1.0]),
                ("lightning_1_glow", 5.0, 0.16, [0.74, 0.86, 1.0]),
                ("lightning_2_core", 1.8, 0.96, [0.92, 0.96, 1.0]),
            ] {
                let width = width * segment.width;
                out.push((texture, SpriteInstance {
                    rect: [center[0] - width * 0.5, center[1] - length * 0.5, width, length + 1.0],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    color: [tint[0], tint[1], tint[2], alpha * intensity],
                    flags: [0.0, rotation, 0.0, 0.0],
                }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lightning_has_two_flashes_and_a_quiet_gap() {
        let mut effect = ThunderEffect::new();
        assert_eq!(effect.intensity(), 0.0);
        effect.update(0.83);
        assert!(effect.intensity() > 0.8);
        effect.update(0.14);
        assert_eq!(effect.intensity(), 0.0);
        effect.update(0.06);
        assert!(effect.intensity() > 0.7);
        effect.update(0.5);
        assert_eq!(effect.intensity(), 0.0);
        assert!((-6.6..=-3.4).contains(&effect.age));
    }

    #[test]
    fn lightning_emits_visible_branched_geometry_only_during_a_flash() {
        let mut effect = ThunderEffect::new();
        let mut sprites = Vec::new();
        effect.collect(&mut sprites);
        assert!(sprites.is_empty());
        effect.update(0.83);
        effect.collect(&mut sprites);
        assert_eq!(effect.segments.len(), 14);
        assert_eq!(sprites.len(), 43);
        assert!(sprites.iter().any(|(key, instance)| *key == "lightning_2_core" && instance.color[3] > 0.7));
        assert!(sprites.iter().all(|(_, instance)| instance.rect.iter().all(|value| value.is_finite())));
    }
}
