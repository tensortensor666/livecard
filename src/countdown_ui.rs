use crate::{
    business,
    countdown::{ALL_HOLIDAYS, Countdown, HolidayPreset, HolidayRule, LunarDate, Repeat},
    window_theme::palette,
};
use chrono::{Datelike, Local, Months, NaiveDate, NaiveTime};
use egui::{RichText, Stroke, vec2};
use std::collections::BTreeSet;

pub(crate) struct HolidayPicker {
    pub selected: BTreeSet<&'static str>,
}

impl HolidayPicker {
    pub fn open_for(existing: &[Countdown]) -> Self {
        let mut selected = BTreeSet::new();
        for preset in ALL_HOLIDAYS {
            if preset.statutory && !Self::already_exists(existing, preset.title) {
                selected.insert(preset.id);
            }
        }
        Self { selected }
    }

    pub fn already_exists(existing: &[Countdown], title: &str) -> bool {
        existing
            .iter()
            .any(|e| !e.deleted && e.title.trim() == title)
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, existing: &[Countdown]) {
        let now = Local::now();
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("仅选法定节假日").clicked() {
                self.selected.clear();
                for preset in ALL_HOLIDAYS {
                    if preset.statutory && !Self::already_exists(existing, preset.title) {
                        self.selected.insert(preset.id);
                    }
                }
            }
            if ui.small_button("全选未添加").clicked() {
                for preset in ALL_HOLIDAYS {
                    if !Self::already_exists(existing, preset.title) {
                        self.selected.insert(preset.id);
                    }
                }
            }
            if ui.small_button("清空选择").clicked() {
                self.selected.clear();
            }
        });
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .max_height(380.0)
            .show(ui, |ui| {
                for (heading, statutory) in [("法定节假日", true), ("传统与常见节日", false)] {
                    ui.label(RichText::new(heading).size(12.0).strong().color(palette().muted));
                    ui.add_space(4.0);
                    for preset in ALL_HOLIDAYS.iter().filter(|p| p.statutory == statutory) {
                        let exists = Self::already_exists(existing, preset.title);
                        let preview = preset.to_countdown(now, preset.id.into(), 1);
                        let status = preview.status(now);
                        let mut checked = !exists && self.selected.contains(preset.id);
                        egui::Frame::new()
                            .fill(if checked {
                                palette().selected.gamma_multiply(0.55)
                            } else {
                                palette().group
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if checked {
                                    palette().accent.gamma_multiply(0.6)
                                } else {
                                    palette().line
                                },
                            ))
                            .corner_radius(6)
                            .inner_margin(egui::Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.add_enabled_ui(!exists, |ui| {
                                        if ui.checkbox(&mut checked, "").changed() {
                                            if checked {
                                                self.selected.insert(preset.id);
                                            } else {
                                                self.selected.remove(preset.id);
                                            }
                                        }
                                    });
                                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 14.0), egui::Sense::hover());
                                    ui.painter().circle_filled(dot.center(), 4.0, color(preset.color));
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.label(
                                            RichText::new(preset.title)
                                                .size(14.0)
                                                .strong()
                                                .color(if exists {
                                                    palette().muted
                                                } else {
                                                    palette().ink
                                                }),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · 下次 {}",
                                                preset.subtitle, status.date
                                            ))
                                            .size(11.0)
                                            .color(palette().muted),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if exists {
                                                ui.label(
                                                    RichText::new("已添加")
                                                        .size(11.0)
                                                        .color(palette().muted),
                                                );
                                            } else {
                                                let badge = if status.unit().is_empty() {
                                                    status.value()
                                                } else {
                                                    format!("还有 {} {}", status.value(), status.unit())
                                                };
                                                ui.label(
                                                    RichText::new(badge)
                                                        .size(12.0)
                                                        .strong()
                                                        .color(color(preset.color)),
                                                );
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(4.0);
                    }
                    ui.add_space(6.0);
                }
            });
        ui.add_space(4.0);
        ui.label(
            RichText::new("节假日将自动归入「节假日」分类并按年精确循环（含除夕、清明、冬至、母亲/父亲节）。")
                .size(11.0)
                .color(palette().muted),
        );
    }

    pub fn build_countdowns(&self, existing: &[Countdown]) -> Vec<Countdown> {
        let now = Local::now();
        let ts = business::now();
        ALL_HOLIDAYS
            .iter()
            .filter(|p| self.selected.contains(p.id) && !Self::already_exists(existing, p.title))
            .map(|p| p.to_countdown(now, business::id(), ts))
            .collect()
    }
}

pub(crate) struct Form {
    pub id: Option<String>,
    pub title: String,
    pub date: String,
    pub lunar: bool,
    pub leap: bool,
    pub holiday: Option<HolidayRule>,
    pub category: String,
    pub pinned: bool,
    pub repeat: Repeat,
    pub end: String,
    pub time: String,
    pub precise: bool,
    pub include_today: bool,
    pub color: u8,
    created: i64,
    version: u64,
    month: NaiveDate,
    focus: bool,
    warning: String,
}
impl Default for Form {
    fn default() -> Self {
        let today = Local::now().date_naive();
        Self {
            id: None,
            title: String::new(),
            date: today.to_string(),
            lunar: false,
            leap: false,
            holiday: None,
            category: "生活".into(),
            pinned: false,
            repeat: Repeat::None,
            end: String::new(),
            time: "09:00".into(),
            precise: false,
            include_today: false,
            color: 0,
            created: business::now(),
            version: 0,
            month: today.with_day(1).unwrap(),
            focus: true,
            warning: String::new(),
        }
    }
}
impl Form {
    pub fn from_event(e: &Countdown) -> Self {
        Self {
            id: Some(e.id.clone()),
            title: e.title.clone(),
            date: e
                .lunar
                .as_ref()
                .map(|d| format!("{:04}-{:02}-{:02}", d.year, d.month, d.day))
                .unwrap_or_else(|| e.target.to_string()),
            lunar: e.lunar.is_some(),
            leap: e.lunar.as_ref().is_some_and(|d| d.leap),
            holiday: e.holiday,
            category: e.category.clone(),
            pinned: e.pinned,
            repeat: e.repeat,
            end: e.end.map(|d| d.to_string()).unwrap_or_default(),
            time: e
                .time
                .map(|t| t.format("%H:%M:%S").to_string())
                .unwrap_or_else(|| "09:00".into()),
            precise: e.time.is_some(),
            include_today: e.include_today,
            color: e.color,
            created: e.created,
            version: e.version,
            month: e.target.with_day(1).unwrap(),
            focus: false,
            warning: String::new(),
        }
    }
    fn target(&self) -> Result<(NaiveDate, Option<LunarDate>), String> {
        if self.lunar {
            let parts: Vec<_> = self.date.trim().split('-').collect();
            if parts.len() != 3 {
                return Err("农历日期格式为 YYYY-MM-DD".into());
            }
            let d = LunarDate {
                year: parts[0].parse().map_err(|_| "农历年份无效")?,
                month: parts[1].parse().map_err(|_| "农历月份无效")?,
                day: parts[2].parse().map_err(|_| "农历日期无效")?,
                leap: self.leap,
            };
            Ok((d.solar()?, Some(d)))
        } else {
            Ok((
                self.date
                    .trim()
                    .parse()
                    .map_err(|_| "请选择正确的目标日期（YYYY-MM-DD）")?,
                None,
            ))
        }
    }
    pub fn apply_preset(&mut self, preset: HolidayPreset) {
        let event = preset.to_countdown(Local::now(), String::new(), self.created);
        self.title = event.title;
        self.lunar = event.lunar.is_some();
        self.leap = event.lunar.as_ref().is_some_and(|d| d.leap);
        self.date = event
            .lunar
            .as_ref()
            .map(|d| format!("{:04}-{:02}-{:02}", d.year, d.month, d.day))
            .unwrap_or_else(|| event.target.to_string());
        self.holiday = event.holiday;
        self.category = event.category;
        self.repeat = event.repeat;
        self.color = event.color;
        self.month = event.target.with_day(1).unwrap();
        self.warning.clear();
    }
    pub fn event(&self) -> Result<Countdown, String> {
        if self.title.trim().is_empty() {
            return Err("请输入事件名称".into());
        }
        if self.category.trim().is_empty() {
            return Err("请输入倒数本分类".into());
        }
        let (target, lunar) = self.target()?;
        let end = if self.end.trim().is_empty() {
            None
        } else {
            Some(
                self.end
                    .trim()
                    .parse()
                    .map_err(|_| "结束日格式为 YYYY-MM-DD")?,
            )
        };
        let time = if self.precise {
            Some(
                NaiveTime::parse_from_str(self.time.trim(), "%H:%M:%S")
                    .or_else(|_| NaiveTime::parse_from_str(self.time.trim(), "%H:%M"))
                    .map_err(|_| "精确时间格式为 HH:MM 或 HH:MM:SS")?,
            )
        } else {
            None
        };
        let e = Countdown {
            id: self.id.clone().unwrap_or_else(business::id),
            title: self.title.trim().into(),
            target,
            lunar,
            holiday: if self.repeat == Repeat::Yearly {
                self.holiday
            } else {
                None
            },
            category: self.category.trim().into(),
            pinned: self.pinned,
            repeat: self.repeat,
            end,
            time,
            include_today: self.include_today,
            color: self.color,
            created: self.created,
            updated: business::now(),
            version: self.version + 1,
            deleted: false,
        };
        e.validate()?;
        Ok(e)
    }
    pub fn draw(&mut self, ui: &mut egui::Ui) -> bool {
        let mut delete = false;
        egui::ScrollArea::vertical().max_height(410.0).show(ui,|ui| {
            if self.id.is_none() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("快捷套用").size(12.0).color(palette().muted));
                    egui::ComboBox::from_id_salt("countdown-holiday-template")
                        .selected_text("选择常见节假日模板…")
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            for preset in ALL_HOLIDAYS {
                                if ui
                                    .selectable_label(
                                        false,
                                        format!("{}（{}）", preset.title, preset.subtitle),
                                    )
                                    .clicked()
                                {
                                    self.apply_preset(preset);
                                }
                            }
                        });
                });
                ui.add_space(6.0);
            }
            ui.label("事件名称"); let name=ui.add(egui::TextEdit::singleline(&mut self.title).hint_text("输入事件名称").desired_width(f32::INFINITY));if self.focus{name.request_focus();self.focus=false;}
            ui.add_space(8.0);ui.label("目标日");
            let old=self.lunar;
            ui.horizontal(|ui|{ui.selectable_value(&mut self.lunar,false,"公历");ui.selectable_value(&mut self.lunar,true,"农历");});
            if old!=self.lunar {
                let conversion=if self.lunar { self.date.trim().parse::<NaiveDate>().map_err(|_|"先输入有效的公历日期".to_string()).and_then(LunarDate::from_solar).map(|d|{self.date=format!("{:04}-{:02}-{:02}",d.year,d.month,d.day);self.leap=d.leap;}) }
                else { self.lunar=true;let result=self.target().map(|(d,_)|self.date=d.to_string());self.lunar=false;result };
                if let Err(e)=conversion{self.lunar=old;self.warning=e}else{self.warning.clear()}
            }
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.date)
                            .desired_width(240.0)
                            .hint_text("YYYY-MM-DD"),
                    )
                    .changed()
                {
                    self.holiday = None;
                }
                let button = ui.button("选择日期");
                let selected = self.target().ok().map(|v| v.0);
                let popup_id = egui::Popup::default_response_id(&button);
                let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
                if button.clicked()
                    && !is_open
                    && let Some(date) = selected
                {
                    self.month = date.with_day(1).unwrap();
                }
                egui::Popup::from_toggle_button_response(&button)
                    .align(egui::RectAlign::BOTTOM_END)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .width(320.0)
                    .show(|ui| {
                        if let Some(date) = calendar(ui, &mut self.month, selected) {
                            self.holiday = None;
                            if self.lunar {
                                match LunarDate::from_solar(date) {
                                    Ok(d) => {
                                        self.date = format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
                                        self.leap = d.leap;
                                        self.warning.clear();
                                    }
                                    Err(e) => self.warning = e,
                                }
                            } else {
                                self.date = date.to_string();
                                self.warning.clear();
                            }
                            ui.close();
                        }
                    });
            });
            if self.lunar {ui.checkbox(&mut self.leap,"闰月");ui.label(RichText::new("输入农历年月日；日期选择器使用公历。支持农历 1901–2100 年。").size(11.0).color(palette().muted));}
            if let Ok((d,lunar))=self.target(){ui.label(RichText::new(format!("{} 星期{}{}",d,["一","二","三","四","五","六","日"][d.weekday().num_days_from_monday() as usize],if lunar.is_some(){"（对应公历）"}else{""})).size(12.0).color(palette().accent));}
            ui.add_space(8.0);ui.label("倒数本 / 分类");ui.horizontal(|ui|{ui.add(egui::TextEdit::singleline(&mut self.category).desired_width(160.0));egui::ComboBox::from_id_salt("countdown-category").selected_text("常用分类").show_ui(ui,|ui|{for name in ["节假日","生活","生日","纪念日","工作","学习"]{ui.selectable_value(&mut self.category,name.into(),name);}});});
            ui.checkbox(&mut self.pinned,"置顶显示");
            ui.horizontal(|ui|{ui.label("重复");egui::ComboBox::from_id_salt("countdown-repeat").selected_text(self.repeat.label()).show_ui(ui,|ui|{for repeat in Repeat::ALL{ui.selectable_value(&mut self.repeat,repeat,repeat.label());}});});
            egui::CollapsingHeader::new("进阶设置").default_open(self.precise||self.include_today||!self.end.is_empty()||self.color!=0).show(ui,|ui| {
                ui.label(if self.lunar { "结束日（可选，公历 YYYY-MM-DD）" } else { "结束日（可选，YYYY-MM-DD）" });
                date_picker_field(ui, "countdown-end-date", &mut self.end, "不填写则只计算目标日", 240.0);
                ui.checkbox(&mut self.precise,"使用精确时间");if self.precise{ui.add(egui::TextEdit::singleline(&mut self.time).hint_text("HH:MM:SS").desired_width(160.0));}
                ui.add_enabled(!self.precise,egui::Checkbox::new(&mut self.include_today,"目标当天计入天数（+1 日）"));
                ui.label("颜色");ui.horizontal_wrapped(|ui|{for (i,name) in ["主题色","绿色","紫色","橙色","玫红"].into_iter().enumerate(){ui.selectable_value(&mut self.color,i as u8,name);}});
                ui.label(RichText::new("月底不足目标日期时按月末计算；农历闰月在无对应闰月年份按普通同名月计算。+1 日用于按天显示，精确时间按实际差值计算。").size(11.0).color(palette().muted));
            });
            if !self.warning.is_empty(){ui.colored_label(palette().error,&self.warning);}
            if self.id.is_some(){delete=ui.button("删除此倒数日（可撤销）").clicked();}
        });
        delete
    }
}

/// 跨模块复用的公历日期输入框 + 日历弹出选择器（供待办、攒钱、倒数日与统计共用）。
pub(crate) fn date_picker_field(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut String,
    hint: &str,
    width: f32,
) -> bool {
    let mut changed = false;
    let month_id = ui.make_persistent_id(format!("{id_salt}-month"));
    ui.horizontal(|ui| {
        if ui
            .add(
                egui::TextEdit::singleline(value)
                    .desired_width(width)
                    .hint_text(hint),
            )
            .changed()
        {
            changed = true;
        }
        let button = ui.button("选择");
        let selected = value.trim().parse::<NaiveDate>().ok();
        let popup_id = egui::Popup::default_response_id(&button);
        let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        let mut month = ui
            .ctx()
            .data(|d| d.get_temp::<NaiveDate>(month_id))
            .unwrap_or_else(|| {
                selected
                    .unwrap_or_else(|| Local::now().date_naive())
                    .with_day(1)
                    .unwrap()
            });
        if button.clicked()
            && !is_open
            && let Some(date) = selected
        {
            month = date.with_day(1).unwrap();
        }
        egui::Popup::from_toggle_button_response(&button)
            .align(egui::RectAlign::BOTTOM_END)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(320.0)
            .show(|ui| {
                if let Some(date) = calendar(ui, &mut month, selected) {
                    *value = date.to_string();
                    changed = true;
                    ui.close();
                }
                if !value.trim().is_empty() && ui.small_button("清除日期").clicked() {
                    value.clear();
                    changed = true;
                    ui.close();
                }
            });
        ui.ctx().data_mut(|d| d.insert_temp(month_id, month));
    });
    changed
}

pub(crate) fn calendar(
    ui: &mut egui::Ui,
    month: &mut NaiveDate,
    selected: Option<NaiveDate>,
) -> Option<NaiveDate> {
    let mut result = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if ui
            .add(egui::Button::new("«").min_size(vec2(26.0, 26.0)))
            .on_hover_text("上一年")
            .clicked()
            && let Some(d) = month.checked_sub_months(Months::new(12))
            && d.year() >= 1901
        {
            *month = d;
        }
        if ui
            .add(egui::Button::new("‹").min_size(vec2(26.0, 26.0)))
            .on_hover_text("上个月")
            .clicked()
            && let Some(d) = month.checked_sub_months(Months::new(1))
            && d.year() >= 1901
        {
            *month = d;
        }
        ui.add_space(2.0);
        ui.label(RichText::new(month.format("%Y 年 %m 月").to_string()).strong());
        ui.add_space(2.0);
        if ui
            .add(egui::Button::new("›").min_size(vec2(26.0, 26.0)))
            .on_hover_text("下个月")
            .clicked()
            && let Some(d) = month.checked_add_months(Months::new(1))
            && d.year() <= 2101
        {
            *month = d;
        }
        if ui
            .add(egui::Button::new("»").min_size(vec2(26.0, 26.0)))
            .on_hover_text("下一年")
            .clicked()
            && let Some(d) = month.checked_add_months(Months::new(12))
            && d.year() <= 2101
        {
            *month = d;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("今天").clicked() {
                let today = Local::now().date_naive();
                *month = today.with_day(1).unwrap();
                result = Some(today);
            }
        });
    });
    let offset = month.weekday().num_days_from_monday() as i64;
    egui::Grid::new(ui.scope_id().with("calendar-date-grid"))
        .spacing(vec2(4.0, 4.0))
        .show(ui, |ui| {
            for day in ["一", "二", "三", "四", "五", "六", "日"] {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(day).size(12.0).color(palette().muted));
                });
            }
            ui.end_row();
            for index in 0..42 {
                let date = *month + chrono::Duration::days(index - offset);
                let in_month = date.month() == month.month();
                let mut button =
                    egui::Button::new(date.day().to_string()).min_size(vec2(38.0, 28.0));
                if selected == Some(date) {
                    button = button.fill(palette().selected);
                }
                if ui.add_enabled(in_month, button).clicked() {
                    result = Some(date);
                }
                if index % 7 == 6 {
                    ui.end_row();
                }
            }
        });
    result
}

pub(crate) fn color(index: u8) -> egui::Color32 {
    palette().tag_color(index)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn form_validates_and_preserves_lunar_advanced_fields() {
        let mut f = Form::default();
        assert!(f.event().is_err());
        f.title = "春节".into();
        f.date = "2024-01-01".into();
        f.lunar = true;
        f.repeat = Repeat::Yearly;
        f.pinned = true;
        f.precise = true;
        f.time = "12:30".into();
        f.include_today = true;
        let e = f.event().unwrap();
        assert_eq!(e.target.to_string(), "2024-02-10");
        let restored = Form::from_event(&e).event().unwrap();
        assert_eq!(restored.id, e.id);
        assert_eq!(restored.lunar, e.lunar);
        assert!(restored.pinned && restored.include_today);
        f.end = "2020-01-01".into();
        assert!(f.event().is_err());
    }

    #[test]
    fn calendar_popup_switches_months_and_years_without_closing() {
        let ctx = crate::create_egui_context();
        crate::window_theme::configure(&ctx);
        let mut form = Form {
            date: "2026-12-15".into(),
            month: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            focus: false,
            ..Default::default()
        };
        let mut trigger_rect = egui::Rect::NOTHING;
        let mut next_month_rect = egui::Rect::NOTHING;
        let mut prev_month_rect = egui::Rect::NOTHING;
        let mut next_year_rect = egui::Rect::NOTHING;
        let mut day_10_rect = egui::Rect::NOTHING;
        let mut popup_was_open = false;

        let step = |ctx: &egui::Context,
                    form: &mut Form,
                    events: Vec<egui::Event>,
                    trigger_rect: &mut egui::Rect,
                    prev_month_rect: &mut egui::Rect,
                    next_month_rect: &mut egui::Rect,
                    next_year_rect: &mut egui::Rect,
                    day_10_rect: &mut egui::Rect,
                    popup_was_open: &mut bool| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(980.0, 760.0),
                    )),
                    events,
                    ..Default::default()
                },
                |root| {
                    let modal = egui::Modal::new(egui::Id::unique("test-calendar-modal")).show(
                        root,
                        |ui| {
                            ui.set_width(390.0);
                            let button = ui.button("选择日期");
                            *trigger_rect = button.rect;
                            let selected = form.target().ok().map(|v| v.0);
                            let popup_id = egui::Popup::default_response_id(&button);
                            let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
                            if button.clicked()
                                && !is_open
                                && let Some(date) = selected
                            {
                                form.month = date.with_day(1).unwrap();
                            }
                            *popup_was_open = false;
                            egui::Popup::from_toggle_button_response(&button)
                                .align(egui::RectAlign::BOTTOM_END)
                                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                                .width(296.0)
                                .show(|ui| {
                                    *popup_was_open = true;
                                    ui.horizontal(|ui| {
                                        let _ = ui.add(egui::Button::new("«").min_size(vec2(26.0, 26.0)));
                                        let pm = ui.add(egui::Button::new("‹").min_size(vec2(26.0, 26.0)));
                                        *prev_month_rect = pm.rect;
                                        if pm.clicked() {
                                            form.month = form.month.checked_sub_months(Months::new(1)).unwrap();
                                        }
                                        ui.label(form.month.format("%Y 年 %m 月").to_string());
                                        let nm = ui.add(egui::Button::new("›").min_size(vec2(26.0, 26.0)));
                                        *next_month_rect = nm.rect;
                                        if nm.clicked() {
                                            form.month = form.month.checked_add_months(Months::new(1)).unwrap();
                                        }
                                        let ny = ui.add(egui::Button::new("»").min_size(vec2(26.0, 26.0)));
                                        *next_year_rect = ny.rect;
                                        if ny.clicked() {
                                            form.month = form.month.checked_add_months(Months::new(12)).unwrap();
                                        }
                                    });
                                    let d10 = ui.button("10");
                                    *day_10_rect = d10.rect;
                                    if d10.clicked() {
                                        form.date = form.month.with_day(10).unwrap().to_string();
                                        ui.close();
                                    }
                                });
                        },
                    );
                    let modal_closed = modal.should_close()
                        && !modal.any_popup_open
                        && !egui::Popup::is_any_open(root.ctx());
                    assert!(
                        !modal_closed,
                        "操作日历弹窗不应关闭外层模态框 (backdrop={}, any_popup={}, is_any={})",
                        modal.backdrop_response.clicked(),
                        modal.any_popup_open,
                        egui::Popup::is_any_open(root.ctx())
                    );
                },
            );
            output.textures_delta.clear();
        };

        let click = |ctx: &egui::Context,
                     form: &mut Form,
                     pos: egui::Pos2,
                     tr: &mut egui::Rect,
                     pm: &mut egui::Rect,
                     nm: &mut egui::Rect,
                     ny: &mut egui::Rect,
                     d10: &mut egui::Rect,
                     open: &mut bool| {
            for ev in [
                vec![egui::Event::PointerMoved(pos)],
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                vec![],
            ] {
                step(ctx, form, ev, tr, pm, nm, ny, d10, open);
            }
        };

        // 预热两帧让居中 Modal 完成首次 sizing pass 定位
        step(&ctx, &mut form, vec![], &mut trigger_rect, &mut prev_month_rect, &mut next_month_rect, &mut next_year_rect, &mut day_10_rect, &mut popup_was_open);
        step(&ctx, &mut form, vec![], &mut trigger_rect, &mut prev_month_rect, &mut next_month_rect, &mut next_year_rect, &mut day_10_rect, &mut popup_was_open);
        click(&ctx, &mut form, trigger_rect.center(), &mut trigger_rect, &mut prev_month_rect, &mut next_month_rect, &mut next_year_rect, &mut day_10_rect, &mut popup_was_open);
        assert!(popup_was_open, "点击选择日期后弹窗应打开");

        click(&ctx, &mut form, next_month_rect.center(), &mut trigger_rect, &mut prev_month_rect, &mut next_month_rect, &mut next_year_rect, &mut day_10_rect, &mut popup_was_open);
        assert_eq!(form.month, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
        assert!(popup_was_open, "切换下个月后弹窗必须保持打开");

        click(&ctx, &mut form, prev_month_rect.center(), &mut trigger_rect, &mut prev_month_rect, &mut next_month_rect, &mut next_year_rect, &mut day_10_rect, &mut popup_was_open);
        assert_eq!(form.month, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        assert!(popup_was_open, "切换上个月后弹窗必须保持打开");

        click(&ctx, &mut form, next_year_rect.center(), &mut trigger_rect, &mut prev_month_rect, &mut next_month_rect, &mut next_year_rect, &mut day_10_rect, &mut popup_was_open);
        assert_eq!(form.month, NaiveDate::from_ymd_opt(2027, 12, 1).unwrap());
        assert!(popup_was_open, "切换年份后弹窗必须保持打开");

        click(&ctx, &mut form, day_10_rect.center(), &mut trigger_rect, &mut prev_month_rect, &mut next_month_rect, &mut next_year_rect, &mut day_10_rect, &mut popup_was_open);
        assert_eq!(form.date, "2027-12-10");
        assert!(!popup_was_open, "选中具体日期后弹窗应自动关闭");
    }

    #[test]
    fn holiday_picker_selects_statutory_and_skips_duplicates() {
        let picker = HolidayPicker::open_for(&[]);
        assert_eq!(picker.selected.len(), 8, "默认勾选全部 8 个法定节假日");
        let built = picker.build_countdowns(&[]);
        assert_eq!(built.len(), 8);
        assert!(built.iter().all(|c| c.validate().is_ok() && c.category == "节假日"));
        // 再次打开时，已添加的节假日不应重复勾选或生成
        let picker2 = HolidayPicker::open_for(&built);
        assert!(picker2.selected.is_empty());
        assert!(picker2.build_countdowns(&built).is_empty());
        // 表单套用节假日模板应自动填充并保留 HolidayRule
        let mut form = Form::default();
        let qingming = ALL_HOLIDAYS.iter().find(|h| h.id == "qingming").copied().unwrap();
        form.apply_preset(qingming);
        let ev = form.event().unwrap();
        assert_eq!(ev.title, "清明节");
        assert_eq!(ev.holiday, Some(HolidayRule::Qingming));
        assert_eq!(ev.repeat, Repeat::Yearly);
    }
}
