use crate::qweather::{QWeatherConfig, WeatherProvider};
use crate::weather_data::{Location, Settings};
use egui::{Color32, RichText, Stroke};

const INK: Color32 = Color32::from_rgb(30, 41, 59);
const MUTED: Color32 = Color32::from_rgb(112, 126, 148);
const BLUE: Color32 = Color32::from_rgb(54, 111, 246);
const LINE: Color32 = Color32::from_rgb(226, 232, 241);
const CANVAS: Color32 = Color32::from_rgb(246, 248, 252);
const NAV: Color32 = Color32::from_rgb(19, 29, 48);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    #[default]
    Weather,
    Location,
    Updates,
    Notifications,
}

impl SettingsPage {
    fn title(self) -> &'static str {
        match self {
            Self::Weather => "天气服务",
            Self::Location => "位置管理",
            Self::Updates => "更新频率",
            Self::Notifications => "通知设置",
        }
    }
    fn subtitle(self) -> &'static str {
        match self {
            Self::Weather => "连接天气数据，让桌面卡片保持准确。",
            Self::Location => "选择你关心的地点，获取附近的天气。",
            Self::Updates => "按你的节奏更新天气，提前了解降水变化。",
            Self::Notifications => "雨雪来临前提醒你，夜间保持安静。",
        }
    }
}

#[derive(Default)]
pub(crate) struct LocationDialog {
    pub open: bool,
    pub locating: bool,
    pub latitude: String,
    pub longitude: String,
    pub place: String,
    pub interval: String,
    pub network_location: bool,
    pub message: String,
    pub map_link: String,
    pub provider: WeatherProvider,
    pub qweather: QWeatherConfig,
    pub notifications: crate::notifications::NotificationConfig,
    pub page: SettingsPage,
    pub notification_feedback: Option<Result<String, String>>,
    saved: Option<Settings>,
    show_key: bool,
}

pub(crate) enum Action {
    Locate,
    Save(Settings),
    TestNotification,
}

impl LocationDialog {
    pub fn show_settings(&mut self, settings: &Settings) {
        *self = Self {
            open: true,
            latitude: settings
                .location
                .as_ref()
                .map(|l| l.latitude.to_string())
                .unwrap_or_default(),
            longitude: settings
                .location
                .as_ref()
                .map(|l| l.longitude.to_string())
                .unwrap_or_default(),
            place: settings
                .location
                .as_ref()
                .map(|l| l.place.clone())
                .unwrap_or_default(),
            interval: settings.refresh_minutes.to_string(),
            network_location: settings.network_location,
            provider: settings.provider,
            qweather: settings.qweather.clone(),
            notifications: settings.notifications.clone(),
            saved: Some(settings.clone()),
            ..Self::default()
        };
    }

    pub(crate) fn has_changes(&self) -> bool {
        let Some(saved) = &self.saved else {
            return true;
        };
        self.settings().map_or(true, |settings| settings != *saved)
    }

    pub fn set_location(&mut self, location: Location) {
        self.latitude = format!("{:.6}", location.latitude);
        self.longitude = format!("{:.6}", location.longitude);
        self.place = location.place;
        self.network_location = true;
        self.locating = false;
        self.message = "已按公网 IP 定位，请核对城市后保存。".into();
    }

    fn settings(&self) -> Result<Settings, String> {
        let settings = Settings {
            location: Some(Location {
                latitude: self.latitude.trim().parse().map_err(|_| "纬度请输入数字")?,
                longitude: self
                    .longitude
                    .trim()
                    .parse()
                    .map_err(|_| "经度请输入数字")?,
                place: self.place.trim().to_string(),
            }),
            refresh_minutes: self
                .interval
                .trim()
                .parse()
                .map_err(|_| "刷新间隔请输入整数")?,
            network_location: self.network_location,
            provider: self.provider,
            qweather: QWeatherConfig {
                api_host: self.qweather.api_host.trim().to_owned(),
                api_key: self.qweather.api_key.trim().to_owned(),
                minutely: self.qweather.minutely,
            },
            notifications: self.notifications.clone(),
        };
        settings.validate()?;
        Ok(settings)
    }

    fn import_map_link(&mut self) -> Result<(), String> {
        let (longitude, latitude) = parse_map_link(&self.map_link)?;
        self.longitude = longitude.to_string();
        self.latitude = latitude.to_string();
        self.network_location = false;
        self.message = "已填入地图坐标，点击保存后更新天气。".into();
        Ok(())
    }

    pub fn draw(&mut self, root: &mut egui::Ui) -> Option<Action> {
        if !self.open {
            return None;
        }
        let mut action = None;
        let has_changes = self.has_changes();
        egui::Panel::left("settings-navigation")
            .resizable(false)
            .exact_size(164.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(NAV).inner_margin(18.0))
            .show(root, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                    draw_sun(
                        ui.painter(),
                        rect.center(),
                        8.0,
                        Color32::from_rgb(117, 183, 255),
                    );
                    ui.label(
                        RichText::new("天气卡片")
                            .size(18.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                });
                ui.add_space(5.0);
                ui.label(
                    RichText::new("让天气，融入日常")
                        .size(11.0)
                        .color(Color32::from_rgb(144, 162, 187)),
                );
                ui.add_space(24.0);
                ui.label(
                    RichText::new("偏好设置")
                        .size(11.0)
                        .color(Color32::from_rgb(120, 139, 166)),
                );
                ui.add_space(3.0);
                for page in [
                    SettingsPage::Weather,
                    SettingsPage::Location,
                    SettingsPage::Updates,
                    SettingsPage::Notifications,
                ] {
                    let active = self.page == page;
                    let fill = if active { BLUE } else { NAV };
                    let color = if active {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(164, 181, 205)
                    };
                    let response = ui.add_sized(
                        [ui.available_width(), 44.0],
                        egui::Button::new(RichText::new(page.title()).size(14.0).color(color))
                            .fill(fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(9),
                    );
                    if response.clicked() {
                        self.page = page;
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("你的桌面天气伴侣")
                            .size(11.0)
                            .color(Color32::from_rgb(120, 139, 166)),
                    );
                    ui.label(
                        RichText::new("DESKTOP WEATHER")
                            .size(10.0)
                            .color(Color32::from_rgb(92, 116, 148)),
                    );
                });
            });
        egui::Panel::bottom("settings-actions")
            .resizable(false)
            .exact_size(70.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(1.0, LINE))
                    .inner_margin(egui::Margin::symmetric(22, 13)),
            )
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if has_changes {
                            "有未保存的更改"
                        } else {
                            "设置已保存"
                        })
                        .size(12.0)
                        .color(if has_changes { BLUE } else { MUTED }),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                !self.locating && has_changes,
                                egui::Button::new(
                                    RichText::new("保存并更新")
                                        .size(14.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(BLUE)
                                .stroke(Stroke::NONE)
                                .corner_radius(9)
                                .min_size(egui::vec2(132.0, 42.0)),
                            )
                            .clicked()
                        {
                            match self.settings().and_then(|settings| {
                                settings.validate_weather()?;
                                Ok(settings)
                            }) {
                                Ok(settings) => action = Some(Action::Save(settings)),
                                Err(message) => self.message = message,
                            }
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new("取消").size(14.0).color(MUTED))
                                    .fill(Color32::WHITE)
                                    .stroke(Stroke::new(1.0, LINE))
                                    .corner_radius(9)
                                    .min_size(egui::vec2(66.0, 42.0)),
                            )
                            .clicked()
                        {
                            self.open = false;
                        }
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(CANVAS).inner_margin(22.0))
            .show(root, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
                ui.label(
                    RichText::new(self.page.title())
                        .size(23.0)
                        .strong()
                        .color(INK),
                );
                ui.label(RichText::new(self.page.subtitle()).size(13.0).color(MUTED));
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt(match self.page {
                        SettingsPage::Weather => "weather",
                        SettingsPage::Location => "location",
                        SettingsPage::Updates => "updates",
                        SettingsPage::Notifications => "notifications",
                    })
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if !self.message.is_empty() {
                            egui::Frame::new()
                                .fill(Color32::from_rgb(255, 248, 236))
                                .corner_radius(10)
                                .inner_margin(12.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(
                                        RichText::new(&self.message)
                                            .size(13.0)
                                            .color(Color32::from_rgb(160, 96, 31)),
                                    );
                                });
                            ui.add_space(4.0);
                        }
                        match self.page {
                            SettingsPage::Weather => self.weather_page(ui),
                            SettingsPage::Location => self.location_page(ui, &mut action),
                            SettingsPage::Updates => self.updates_page(ui),
                            SettingsPage::Notifications => self.notifications_page(ui, &mut action),
                        }
                    });
            });
        action
    }

    fn weather_page(&mut self, ui: &mut egui::Ui) {
        section_card(
            ui,
            "数据来源",
            if self.provider == WeatherProvider::QWeather {
                "每月 50,000 次免费请求，账号内的应用共用额度。"
            } else {
                "选择用于桌面卡片的天气服务"
            },
            if self.provider == WeatherProvider::QWeather {
                Some("免费额度")
            } else {
                None
            },
            |ui| {
                let width = (ui.available_width() - 12.0) / 2.0;
                ui.horizontal(|ui| {
                    for (provider, label) in [
                        (WeatherProvider::QWeather, "和风天气"),
                        (WeatherProvider::Caiyun, "彩云天气"),
                    ] {
                        let active = self.provider == provider;
                        let response = ui.add_sized(
                            [width, 44.0],
                            egui::Button::new(
                                RichText::new(label).size(14.0).strong().color(if active {
                                    BLUE
                                } else {
                                    MUTED
                                }),
                            )
                            .fill(if active {
                                Color32::from_rgb(237, 243, 255)
                            } else {
                                Color32::WHITE
                            })
                            .stroke(Stroke::new(
                                if active { 1.5 } else { 1.0 },
                                if active { BLUE } else { LINE },
                            ))
                            .corner_radius(9),
                        );
                        if response.clicked() {
                            self.provider = provider;
                            if provider == WeatherProvider::QWeather {
                                self.interval =
                                    self.interval.parse::<u64>().unwrap_or(5).max(5).to_string();
                            }
                            self.message.clear();
                        }
                    }
                });
            },
        );
        ui.add_space(4.0);
        if self.provider == WeatherProvider::QWeather {
            section(
                ui,
                "连接和风天气",
                "使用你自己的账号凭据",
                |ui| {
                    input(
                        ui,
                        "API Host",
                        &mut self.qweather.api_host,
                        "你的专属 …qweatherapi.com 域名",
                        false,
                    );
                    ui.add_space(2.0);
                    ui.label(RichText::new("API Key").size(12.0).strong().color(INK));
                    ui.horizontal(|ui| {
                        let width = (ui.available_width() - 74.0).max(100.0);
                        ui.add_sized(
                            [width, 40.0],
                            text_edit(
                                &mut self.qweather.api_key,
                                "输入项目中的 API Key",
                                !self.show_key,
                            ),
                        );
                        if ui
                            .add_sized(
                                [64.0, 40.0],
                                secondary_button(if self.show_key { "隐藏" } else { "显示" }),
                            )
                            .clicked()
                        {
                            self.show_key = !self.show_key;
                        }
                    });
                    ui.label(
                        RichText::new("凭据保存在本机，默认隐藏显示。")
                            .size(11.0)
                            .color(MUTED),
                    );
                },
            );
        } else {
            section(
                ui,
                "彩云天气",
                "无需在这里填写 API 凭据",
                |ui| {
                    ui.label(
                        RichText::new("使用已有的彩云天气数据服务。你的位置与更新偏好会继续保留。")
                            .size(13.0)
                            .color(MUTED),
                    );
                },
            );
        }
    }

    fn location_page(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        section(
            ui,
            "我的位置",
            "为地点起个名字，也可以手动微调坐标",
            |ui| {
                input(
                    ui,
                    "地点名称",
                    &mut self.place,
                    "例如：家、公司、广州",
                    false,
                );
                ui.columns(2, |columns| {
                    if input(
                        &mut columns[0],
                        "经度",
                        &mut self.longitude,
                        "-180 ～ 180",
                        false,
                    )
                    .changed()
                    {
                        self.network_location = false;
                    }
                    if input(
                        &mut columns[1],
                        "纬度",
                        &mut self.latitude,
                        "-90 ～ 90",
                        false,
                    )
                    .changed()
                    {
                        self.network_location = false;
                    }
                });
            },
        );
        ui.add_space(4.0);
        section(
            ui,
            "快速选择位置",
            "导入地图坐标，或按公网 IP 定位",
            |ui| {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 98.0).max(100.0);
                    ui.add_sized(
                        [width, 40.0],
                        text_edit(&mut self.map_link, "粘贴彩云天气地图链接", false),
                    );
                    if ui
                        .add_enabled(
                            !self.locating,
                            secondary_button("导入坐标").min_size(egui::vec2(88.0, 40.0)),
                        )
                        .clicked()
                    {
                        if let Err(message) = self.import_map_link() {
                            self.message = message;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !self.locating,
                            secondary_button(if self.locating {
                                "正在定位…"
                            } else {
                                "使用网络定位"
                            })
                            .min_size(egui::vec2(142.0, 40.0)),
                        )
                        .clicked()
                    {
                        self.locating = true;
                        self.message = "正在获取公网 IP 对应的位置…".into();
                        *action = Some(Action::Locate);
                    }
                    ui.checkbox(
                        &mut self.network_location,
                        RichText::new("启动时自动重新定位").size(12.0),
                    )
                    .on_hover_text("按公网 IP 重新定位。手动调整坐标后会自动关闭此选项。");
                });
                ui.label(
                    RichText::new("IP 定位为大致位置，代理可能影响结果；保存前请核对。")
                        .size(11.0)
                        .color(MUTED),
                );
            },
        );
    }

    fn notifications_page(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        section(ui, "系统通知", "", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("开启天气通知").size(13.0).strong().color(INK));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    toggle(ui, &mut self.notifications.enabled, "开启天气通知");
                    if ui
                        .add(secondary_button("测试通知"))
                        .on_hover_text("立即测试，不保存设置，不受应用免打扰限制")
                        .clicked()
                    {
                        self.notification_feedback = None;
                        *action = Some(Action::TestNotification);
                    }
                });
            });
            if let Some(result) = &self.notification_feedback {
                let (message, color) = match result {
                    Ok(message) => (message, Color32::from_rgb(37, 126, 95)),
                    Err(message) => (message, Color32::from_rgb(178, 70, 55)),
                };
                ui.label(RichText::new(message).size(11.0).color(color));
            }
        });
        section(
            ui,
            "提醒类型",
            "同一降水过程不重复提醒",
            |ui| {
                ui.add_enabled_ui(self.notifications.enabled, |ui| {
                    toggle_row(
                        ui,
                        "降雨提醒",
                        "降雨临近时提醒带伞",
                        &mut self.notifications.rain,
                    );
                    toggle_row(
                        ui,
                        "降雪提醒",
                        "根据分钟预报提醒可能降雪",
                        &mut self.notifications.snow,
                    );
                    toggle_row(
                        ui,
                        "恶劣天气",
                        "雷雨、大雨、大雪等实况提醒，非官方预警",
                        &mut self.notifications.severe,
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("提前时间").size(12.0).color(INK));
                        for minutes in [10, 20, 30, 60, 120] {
                            let active = self.notifications.lead_minutes == minutes;
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(crate::weather_data::friendly_duration(
                                            minutes as i64,
                                        ))
                                        .size(12.0)
                                        .color(if active { BLUE } else { MUTED }),
                                    )
                                    .fill(if active {
                                        Color32::from_rgb(233, 241, 255)
                                    } else {
                                        Color32::WHITE
                                    })
                                    .stroke(Stroke::new(1.0, if active { BLUE } else { LINE }))
                                    .corner_radius(7)
                                    .min_size(egui::vec2(54.0, 30.0)),
                                )
                                .clicked()
                            {
                                self.notifications.lead_minutes = minutes;
                            }
                        }
                    });
                });
                ui.label(
                    RichText::new("雨雪提醒需要有效分钟预报；模拟与缓存天气不发送通知。")
                        .size(11.0)
                        .color(MUTED),
                );
            },
        );
        section(ui, "免打扰", "所有自动通知遵守此时段", |ui| {
            toggle_row(
                ui,
                "夜间免打扰",
                "跨午夜生效；相同时间表示全天可提醒",
                &mut self.notifications.quiet,
            );
            ui.add_enabled_ui(
                self.notifications.enabled && self.notifications.quiet,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("静默时段").size(12.0).color(INK));
                        hour_select(ui, "quiet-start", &mut self.notifications.quiet_start);
                        ui.label(RichText::new("—").color(MUTED));
                        hour_select(ui, "quiet-end", &mut self.notifications.quiet_end);
                    });
                },
            );
        });
        section(
            ui,
            "每日简报",
            "按电脑本地时间，每天最多一次",
            |ui| {
                ui.add_enabled_ui(self.notifications.enabled, |ui| {
                    toggle_row(
                        ui,
                        "每日天气简报",
                        "当天温度与天气，需保持程序运行",
                        &mut self.notifications.daily,
                    );
                    ui.add_enabled_ui(self.notifications.daily, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("发送时间").size(12.0).color(INK));
                            egui::ComboBox::from_id_salt("daily-hour")
                                .selected_text(format!("{:02}", self.notifications.daily_hour))
                                .width(60.0)
                                .height(160.0)
                                .show_ui(ui, |ui| {
                                    for hour in 0..24 {
                                        ui.selectable_value(
                                            &mut self.notifications.daily_hour,
                                            hour,
                                            format!("{hour:02}"),
                                        );
                                    }
                                });
                            ui.label(":");
                            egui::ComboBox::from_id_salt("daily-minute")
                                .selected_text(format!("{:02}", self.notifications.daily_minute))
                                .width(60.0)
                                .height(160.0)
                                .show_ui(ui, |ui| {
                                    for minute in 0..60 {
                                        ui.selectable_value(
                                            &mut self.notifications.daily_minute,
                                            minute,
                                            format!("{minute:02}"),
                                        );
                                    }
                                });
                        });
                    });
                });
            },
        );
    }

    fn updates_page(&mut self, ui: &mut egui::Ui) {
        let interval = self.interval.trim().parse::<u64>().unwrap_or(5).clamp(
            if self.provider == WeatherProvider::QWeather {
                5
            } else {
                1
            },
            60,
        );
        let count = 31 * 24 * 60 / interval * if self.qweather.minutely { 4 } else { 3 };
        section(
            ui,
            "更新频率",
            "后台定时获取天气，窗口隐藏时也会更新",
            |ui| {
                ui.label(RichText::new("刷新间隔").size(12.0).strong().color(INK));
                ui.horizontal(|ui| {
                    ui.add_sized([84.0, 40.0], text_edit(&mut self.interval, "5", false));
                    ui.label(RichText::new("分钟").size(13.0).color(MUTED));
                    for minutes in [5, 15, 30, 60] {
                        let active = self.interval.trim() == minutes.to_string();
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(minutes.to_string())
                                        .size(12.0)
                                        .color(if active { BLUE } else { MUTED }),
                                )
                                .fill(if active {
                                    Color32::from_rgb(237, 243, 255)
                                } else {
                                    Color32::WHITE
                                })
                                .stroke(Stroke::new(1.0, if active { BLUE } else { LINE }))
                                .corner_radius(8)
                                .min_size(egui::vec2(44.0, 36.0)),
                            )
                            .clicked()
                        {
                            self.interval = minutes.to_string();
                        }
                    }
                });
                ui.label(
                    RichText::new(if self.provider == WeatherProvider::QWeather {
                        "和风免费额度模式支持 5～60 分钟，推荐 5 分钟。"
                    } else {
                        "支持 1～60 分钟，推荐 5 分钟。"
                    })
                    .size(11.0)
                    .color(MUTED),
                );
                if self.provider == WeatherProvider::QWeather {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!("本设置预计约 {count} 次 / 月"))
                            .size(16.0)
                            .strong()
                            .color(BLUE),
                    );
                    ui.label(
                        RichText::new("按连续运行 31 天估算，以控制台剩余额度为准。")
                            .size(11.0)
                            .color(MUTED),
                    );
                }
            },
        );
        ui.add_space(4.0);
        section(
            ui,
            "分钟级降水提醒",
            "提前了解附近的雨雪变化",
            |ui| {
                if self.provider == WeatherProvider::QWeather {
                    ui.checkbox(
                        &mut self.qweather.minutely,
                        RichText::new("获取分钟级降水预报").size(13.0),
                    );
                    ui.label(
                        RichText::new("开启后，天气卡片会显示预计降水时间或停止时间。")
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.label(
                        RichText::new("该接口不可用时，其他天气数据仍会正常显示。")
                            .size(11.0)
                            .color(MUTED),
                    );
                } else {
                    ui.label(
                        RichText::new("彩云天气会随天气更新获取分钟级降水预报。")
                            .size(13.0)
                            .color(INK),
                    );
                }
            },
        );
    }
}

fn toggle(ui: &mut egui::Ui, value: &mut bool, label: &str) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(40.0, 23.0), egui::Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *value, label)
    });
    let fill = if *value {
        BLUE
    } else {
        Color32::from_rgb(198, 208, 221)
    };
    let fill = if ui.is_enabled() {
        fill
    } else {
        fill.gamma_multiply(0.45)
    };
    ui.painter().rect_filled(rect, 12.0, fill);
    ui.painter().circle_filled(
        egui::pos2(
            if *value {
                rect.right() - 11.5
            } else {
                rect.left() + 11.5
            },
            rect.center().y,
        ),
        8.5,
        Color32::WHITE,
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            13.0,
            Stroke::new(1.0, BLUE),
            egui::StrokeKind::Outside,
        );
    }
    response.on_hover_text(if *value {
        format!("关闭{label}")
    } else {
        format!("开启{label}")
    })
}

fn toggle_row(ui: &mut egui::Ui, title: &str, description: &str, value: &mut bool) {
    let (rect, mut response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), egui::Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *value, title)
    });
    let painter = ui.painter();
    for (text, size, color, offset) in [(title, 13.0, INK, 0.0), (description, 11.0, MUTED, 19.0)] {
        let color = if ui.is_enabled() {
            color
        } else {
            color.gamma_multiply(0.45)
        };
        let mut job = egui::text::LayoutJob::simple(
            text.into(),
            egui::FontId::proportional(size),
            color,
            (rect.width() - 60.0).max(60.0),
        );
        job.wrap.max_rows = 1;
        let galley = painter.layout_job(job);
        painter.galley(rect.left_top() + egui::vec2(0.0, offset), galley, color);
    }
    let switch = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 20.0, rect.center().y),
        egui::vec2(40.0, 23.0),
    );
    let fill = if *value {
        BLUE
    } else {
        Color32::from_rgb(198, 208, 221)
    };
    painter.rect_filled(
        switch,
        12.0,
        if ui.is_enabled() {
            fill
        } else {
            fill.gamma_multiply(0.45)
        },
    );
    painter.circle_filled(
        egui::pos2(
            if *value {
                switch.right() - 11.5
            } else {
                switch.left() + 11.5
            },
            switch.center().y,
        ),
        8.5,
        Color32::WHITE,
    );
    if response.has_focus() {
        painter.rect_stroke(rect, 5.0, Stroke::new(1.0, BLUE), egui::StrokeKind::Inside);
    }
    response.on_hover_text(description);
}

fn hour_select(ui: &mut egui::Ui, id: &str, hour: &mut u8) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(format!("{hour:02}:00"))
        .width(78.0)
        .height(160.0)
        .show_ui(ui, |ui| {
            for value in 0..24 {
                ui.selectable_value(hour, value, format!("{value:02}:00"));
            }
        });
}

fn draw_sun(painter: &egui::Painter, center: egui::Pos2, radius: f32, color: Color32) {
    painter.circle_stroke(center, radius * 0.65, Stroke::new(2.0, color));
    for i in 0..8 {
        let angle = i as f32 * std::f32::consts::TAU / 8.0;
        let direction = egui::vec2(angle.cos(), angle.sin());
        painter.line_segment(
            [
                center + direction * radius,
                center + direction * (radius + 4.0),
            ],
            Stroke::new(1.6, color),
        );
    }
}

fn section(ui: &mut egui::Ui, title: &str, subtitle: &str, contents: impl FnOnce(&mut egui::Ui)) {
    section_card(ui, title, subtitle, None, contents);
}

fn section_card(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    badge: Option<&str>,
    contents: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::new()
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(12)
        .inner_margin(14.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 5.0);
            if let Some(badge) = badge {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).size(15.0).strong().color(INK));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::Frame::new()
                            .fill(Color32::from_rgb(233, 247, 242))
                            .corner_radius(6)
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(badge)
                                        .size(11.0)
                                        .color(Color32::from_rgb(39, 124, 91)),
                                );
                            });
                    });
                });
            } else {
                ui.label(RichText::new(title).size(15.0).strong().color(INK));
            }
            if !subtitle.is_empty() {
                ui.label(RichText::new(subtitle).size(11.0).color(MUTED));
            }
            ui.add_space(2.0);
            contents(ui);
        });
}

fn text_edit<'a>(
    value: &'a mut String,
    placeholder: &'a str,
    password: bool,
) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(value)
        .hint_text(placeholder)
        .password(password)
        .font(egui::FontId::proportional(13.0))
        .text_color(INK)
        .margin(egui::Margin::symmetric(12, 10))
        .desired_width(f32::INFINITY)
}

fn input(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    placeholder: &str,
    password: bool,
) -> egui::Response {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(12.0).strong().color(INK));
        ui.add_sized(
            [ui.available_width(), 40.0],
            text_edit(value, placeholder, password),
        )
    })
    .inner
}

fn secondary_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).size(12.0).color(INK))
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(8)
}

pub(crate) fn configure_style(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Light);
    ctx.global_style_mut(|style| {
        style.override_font_id = Some(egui::FontId::proportional(13.0));
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(12.0, 8.0);
        style.spacing.interact_size = egui::vec2(40.0, 36.0);
        style.visuals = egui::Visuals::light();
        style.visuals.override_text_color = Some(INK);
        style.visuals.weak_text_color = Some(MUTED);
        style.visuals.panel_fill = CANVAS;
        style.visuals.text_edit_bg_color = Some(Color32::from_rgb(248, 250, 253));
        style.visuals.hyperlink_color = BLUE;
        style.visuals.selection.bg_fill = Color32::from_rgb(220, 233, 255);
        style.visuals.selection.stroke = Stroke::new(1.0, BLUE);
        for widget in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
        ] {
            widget.corner_radius = egui::CornerRadius::same(8);
            widget.expansion = 0.0;
            widget.fg_stroke.color = BLUE;
        }
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
        style.visuals.widgets.inactive.bg_fill = Color32::WHITE;
        style.visuals.widgets.hovered.bg_stroke =
            Stroke::new(1.0, Color32::from_rgb(147, 180, 248));
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.5, BLUE);
    });
}

fn parse_map_link(text: &str) -> Result<(f64, f64), String> {
    let coordinates = text
        .trim()
        .split_once("caiyunapp.com/map/")
        .and_then(|(_, suffix)| suffix.split_once('#').map(|(_, hash)| hash))
        .ok_or("请粘贴带经纬度的彩云地图链接")?;
    let mut parts = coordinates
        .trim_end_matches(|c| c == ')' || c == ']')
        .split(',');
    let longitude: f64 = parts
        .next()
        .and_then(|s| s.trim().parse().ok())
        .ok_or("地图链接中的经度无效")?;
    let latitude: f64 = parts
        .next()
        .and_then(|s| s.trim().parse().ok())
        .ok_or("地图链接中的纬度无效")?;
    Location {
        longitude,
        latitude,
        place: String::new(),
    }
    .validate()?;
    Ok((longitude, latitude))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_link_import_preserves_coordinate_order_and_disables_ip_relocation() {
        let mut form = LocationDialog {
            map_link: "https://www.caiyunapp.com/map/#113.9294,22.7384".into(),
            network_location: true,
            interval: "5".into(),
            ..Default::default()
        };
        form.import_map_link().unwrap();
        let settings = form.settings().unwrap();
        let location = settings.location.unwrap();
        assert_eq!(location.longitude, 113.9294);
        assert_eq!(location.latitude, 22.7384);
        assert!(!settings.network_location);
        for invalid in [
            "https://example.com/",
            "https://www.caiyunapp.com/map/#NaN,23",
            "https://www.caiyunapp.com/map/#23,113",
        ] {
            assert!(parse_map_link(invalid).is_err());
        }
    }

    #[test]
    fn settings_form_rejects_invalid_coordinates_and_interval() {
        let mut form = LocationDialog {
            latitude: "91".into(),
            longitude: "113".into(),
            interval: "5".into(),
            ..Default::default()
        };
        assert!(form.settings().is_err());
        form.latitude = "22.5".into();
        form.interval = "0".into();
        assert!(form.settings().is_err());
        form.interval = "5".into();
        assert_eq!(form.settings().unwrap().location.unwrap().latitude, 22.5);
    }

    #[test]
    fn saved_form_only_becomes_dirty_when_preferences_change() {
        let settings = Settings {
            location: Some(Location {
                latitude: 22.5,
                longitude: 113.0,
                place: "家".into(),
            }),
            ..Default::default()
        };
        let mut form = LocationDialog::default();
        form.show_settings(&settings);
        assert!(!form.has_changes());
        form.page = SettingsPage::Notifications;
        form.notification_feedback = Some(Ok("测试已提交".into()));
        assert!(!form.has_changes());
        form.notifications.rain = !settings.notifications.rain;
        assert!(form.has_changes());
        form.notifications.rain = settings.notifications.rain;
        assert!(!form.has_changes());
        form.latitude = "无效".into();
        assert!(form.has_changes());
    }
}
