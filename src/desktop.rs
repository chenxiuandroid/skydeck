use super::*;
#[path = "dashboard.rs"]
mod dashboard;
fn panes(ui: &mut Ui, mut draw: impl FnMut(&mut Ui, bool)) {
    if ui.available_width() >= 990. {
        ui.columns(2, |col| {
            draw(&mut col[0], false);
            draw(&mut col[1], true);
        });
    } else {
        draw(ui, false);
        ui.add_space(8.);
        draw(ui, true);
    }
}
use chrono::{DateTime, FixedOffset, Utc};
use eframe::egui::*;
use monitor::{Point, Values};
use tokio::runtime::Handle;

const INK: Color32 = Color32::from_rgb(25, 35, 58);
const SUB: Color32 = Color32::from_rgb(92, 108, 135);
const BLUE: Color32 = Color32::from_rgb(54, 92, 226);
const GREEN: Color32 = Color32::from_rgb(0, 123, 103);
const TEAL: Color32 = Color32::from_rgb(12, 167, 143);
const ORANGE: Color32 = Color32::from_rgb(238, 144, 38);
const RED: Color32 = Color32::from_rgb(191, 56, 68);
const AMBER: Color32 = Color32::from_rgb(169, 84, 9);
const BG: Color32 = Color32::from_rgb(243, 246, 251);
const LINE: Color32 = Color32::from_rgb(226, 232, 243);
const SHADOW: Color32 = Color32::from_rgba_premultiplied(1, 2, 4, 6);
const NAV: Color32 = Color32::from_rgb(23, 34, 62);
const MIST: Color32 = Color32::from_rgb(192, 206, 232);
const MINT: Color32 = Color32::from_rgb(69, 219, 182);
const SUN: Color32 = Color32::from_rgb(255, 184, 79);
fn em(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("heading".into()))
}
const WHITE: Color32 = Color32::WHITE;
const PRODUCTS: [&str; 6] = ["ecs", "swas", "cvm", "lighthouse", "rcs", "other"];
fn title(p: &str) -> &'static str {
    match p {
        "ecs" => "阿里云 ECS",
        "swas" => "阿里云轻量",
        "cvm" => "腾讯云 CVM",
        "lighthouse" => "腾讯云轻量",
        "rcs" => "雨云 RCS",
        "ali" => "阿里云",
        "tencent" => "腾讯云",
        "rain" => "雨云",
        _ => "其他",
    }
}
fn string(v: &Value) -> String {
    v.as_str().unwrap_or_default().into()
}
fn bj() -> FixedOffset {
    FixedOffset::east_opt(28800).unwrap()
}
fn clock(ts: i64) -> String {
    if ts == 0 {
        return "暂无".into();
    }
    DateTime::from_timestamp(ts, 0)
        .map(|t| t.with_timezone(&bj()).format("%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}
fn expiry(e: &Entry, now: i64) -> (Option<i64>, String) {
    let c = &e.config;
    let cloud = e.cloud.as_ref().filter(|_| c.auto);
    if cloud.is_some_and(|v| v.metered) {
        return (None, "按量付费".into());
    }
    let time = cloud
        .and_then(|v| v.expiry.as_deref())
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.with_timezone(&bj()));
    let day = time
        .map(|t| t.date_naive())
        .or_else(|| c.manual.parse().ok());
    let Some(day) = day else {
        return (None, if c.auto { "等待同步" } else { "未设置" }.into());
    };
    let n = DateTime::from_timestamp(now, 0)
        .unwrap()
        .with_timezone(&bj());
    let delta = (day - n.date_naive()).num_days();
    let days = if delta == 0 && time.is_some_and(|t| t < n) {
        -1
    } else {
        delta
    };
    (
        Some(days),
        time.map(|t| t.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| day.to_string()),
    )
}
fn power(r: &Entry) -> String {
    let t = r.cloud.as_ref().map(|x| x.power.as_str()).unwrap_or("");
    match t.to_ascii_lowercase().as_str() {
        "running" | "on" | "active" => "运行中",
        "stopped" | "off" | "shutdown" => "已关机",
        "starting" => "启动中",
        "stopping" => "关机中",
        "" => "状态未知",
        _ => t,
    }
    .into()
}
fn metric(p: Option<Point>, i: usize) -> String {
    let Some(p) = p else { return "—".into() };
    let v = p.value;
    if p.quantity {
        format!("{:.2} GiB", v / 1073741824.)
    } else if i < 3 {
        format!("{v:.1}%")
    } else if v >= 1048576. {
        format!("{:.2} MiB/s", v / 1048576.)
    } else if v >= 1024. {
        format!("{:.1} KiB/s", v / 1024.)
    } else {
        format!("{v:.0} B/s")
    }
}
fn color(p: Option<Point>) -> Color32 {
    match p {
        Some(m) if m.cloud => BLUE,
        Some(_) => GREEN,
        None => SUB,
    }
}

fn text(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) {
    let font = if size >= 16. {
        em(size)
    } else {
        FontId::proportional(size)
    };
    let mut job =
        eframe::egui::text::LayoutJob::simple(s.into(), font, color, ui.available_width());
    job.justify = false;
    job.first_row_min_height = size + 3.;
    if let Some(part) = job.sections.first_mut() {
        part.format.line_height = Some(size + 4.);
    }
    let galley = ui.fonts(|f| f.layout_job(job));
    ui.add(Label::new(galley));
}

// Place values in fixed columns so that timestamps stay on a single line at all window sizes.
fn metric_details(ui: &mut Ui, row: &Row) {
    let w = ui.available_width();
    let (head, _) = ui.allocate_exact_size(vec2(w, 32.), Sense::hover());
    ui.painter()
        .rect_filled(head, 6, Color32::from_rgb(244, 247, 252));
    let columns = [12., w * 0.22, w * 0.52, w - 12.];
    for (i, title) in ["指标", "当前值", "数据来源", "采样时间"]
        .iter()
        .enumerate()
    {
        ui.painter().text(
            head.left_center() + vec2(columns[i], 0.),
            if i == 3 {
                Align2::RIGHT_CENTER
            } else {
                Align2::LEFT_CENTER
            },
            title,
            em(13.),
            SUB,
        );
    }
    for (i, m) in row.values.iter().enumerate() {
        let (rect, _) = ui.allocate_exact_size(vec2(w, 32.), Sense::hover());
        let p = ui.painter();
        let at = |j: usize| rect.left_center() + vec2(columns[j], 0.);
        p.text(
            at(0),
            Align2::LEFT_CENTER,
            ["CPU", "内存", "磁盘", "网络入站", "网络出站"][i],
            FontId::proportional(14.),
            INK,
        );
        p.text(
            at(1),
            Align2::LEFT_CENTER,
            &row.labels[i],
            em(14.5),
            if m.is_some() { INK } else { SUB },
        );
        let c = color(*m);
        if let Some(m) = m {
            p.circle_filled(at(2) + vec2(3., 0.), 3., c);
            p.text(
                at(2) + vec2(13., 0.),
                Align2::LEFT_CENTER,
                if m.cloud { "云端" } else { "探针" },
                em(13.5),
                c,
            );
            p.text(
                at(3),
                Align2::RIGHT_CENTER,
                clock(m.at),
                FontId::proportional(13.5),
                SUB,
            );
        } else {
            p.text(
                at(2),
                Align2::LEFT_CENTER,
                "暂无数据",
                FontId::proportional(13.),
                SUB,
            );
            p.text(
                at(3),
                Align2::RIGHT_CENTER,
                "—",
                FontId::proportional(13.),
                SUB,
            );
        }
        p.line_segment(
            [
                rect.left_bottom() + vec2(0., 4.),
                rect.right_bottom() + vec2(0., 4.),
            ],
            Stroke::new(1.0f32, LINE),
        );
    }
}

fn primary(ui: &mut Ui, s: &str) -> bool {
    ui.add(
        Button::new(RichText::new(s).font(em(14.)).color(WHITE))
            .fill(BLUE)
            .stroke(Stroke::NONE)
            .corner_radius(7),
    )
    .clicked()
}
fn card() -> Frame {
    Frame::new()
        .inner_margin(22)
        .fill(WHITE)
        .corner_radius(14)
        .stroke(Stroke::new(1.0f32, LINE))
}
fn field(ui: &mut Ui, key: &str, v: &mut String, hint: &str, secret: bool) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(120., 36.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(120.);
                text(ui, key, 14., SUB);
            },
        );
        ui.add(
            TextEdit::singleline(v)
                .hint_text(hint)
                .password(secret)
                .desired_width((ui.available_width() - 22.).clamp(150., 435.))
                .margin(Margin::symmetric(10, 10)),
        );
    });
}
fn step(ui: &mut Ui, index: usize, description: &str) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(22.), Sense::hover());
        ui.painter()
            .circle_filled(r.center(), 11., Color32::from_rgb(232, 239, 255));
        ui.painter()
            .text(r.center(), Align2::CENTER_CENTER, index, em(13.5), BLUE);
        ui.vertical(|ui| {
            ui.add_space(1.);
            text(ui, description, 14.5, INK);
        });
    });
    ui.add_space(7.);
}

fn setup(ctx: &Context) {
    let mut f = FontDefinitions::default();
    let sans = FontFamily::Proportional;
    let bold = FontFamily::Name("heading".into());
    f.families.insert(bold.clone(), f.families[&sans].clone());
    // Use locally installed typefaces. Keep the bundled Latin and symbol fallbacks.
    let mut install =
        |name: &str, choices: &[(&str, u32, f32)], families: &[FontFamily], front: bool| {
            for &(path, index, scale) in choices {
                if let Ok(bytes) = std::fs::read(path) {
                    let mut d = FontData::from_owned(bytes);
                    d.index = index;
                    d.tweak.scale = scale;
                    f.font_data.insert(name.to_owned(), Arc::new(d));
                    for family in families {
                        let list = f.families.get_mut(family).unwrap();
                        if front {
                            list.insert(0, name.into())
                        } else {
                            list.push(name.into())
                        }
                    }
                    break;
                }
            }
        };
    install(
        "zh",
        &[
            (r"C:\Windows\Fonts\Noto Sans SC (TrueType).otf", 0, 1.02),
            (r"C:\Windows\Fonts\msyh.ttc", 0, 1.0),
            (r"C:\Windows\Fonts\simhei.ttf", 0, 1.0),
            (
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                2,
                1.02,
            ),
            ("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc", 0, 1.12),
            ("/System/Library/Fonts/PingFang.ttc", 0, 1.1),
        ],
        &[sans.clone(), bold.clone(), FontFamily::Monospace],
        false,
    );
    install(
        "zh-medium",
        &[
            (
                r"C:\Windows\Fonts\Noto Sans SC Medium (TrueType).otf",
                0,
                1.02,
            ),
            (r"C:\Windows\Fonts\msyhbd.ttc", 0, 1.0),
            (
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
                2,
                1.02,
            ),
        ],
        std::slice::from_ref(&bold),
        true,
    );
    install(
        "latin",
        &[(r"C:\Windows\Fonts\segoeui.ttf", 0, 1.05)],
        std::slice::from_ref(&sans),
        true,
    );
    install(
        "semibold",
        &[(r"C:\Windows\Fonts\seguisb.ttf", 0, 1.05)],
        std::slice::from_ref(&bold),
        true,
    );
    ctx.set_fonts(f);
    let mut v = Visuals::light();
    v.panel_fill = BG;
    v.window_fill = WHITE;
    v.hyperlink_color = BLUE;
    v.selection.bg_fill = Color32::from_rgb(224, 233, 255);
    v.selection.stroke = Stroke::new(1.0f32, BLUE);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0f32, LINE);
    v.widgets.noninteractive.fg_stroke.color = INK;
    for (state, fg, bg, edge) in [
        (
            &mut v.widgets.inactive,
            INK,
            WHITE,
            Color32::from_rgb(214, 223, 238),
        ),
        (
            &mut v.widgets.hovered,
            BLUE,
            Color32::from_rgb(239, 244, 255),
            Color32::from_rgb(171, 190, 245),
        ),
        (
            &mut v.widgets.active,
            BLUE,
            Color32::from_rgb(226, 235, 255),
            BLUE,
        ),
    ] {
        state.corner_radius = CornerRadius::same(7);
        state.bg_stroke = Stroke::new(1.0f32, edge);
        state.weak_bg_fill = bg;
        state.bg_fill = bg;
        state.fg_stroke.color = fg;
        state.expansion = 0.;
    }
    ctx.set_theme(ThemePreference::Light);
    ctx.all_styles_mut(|s| {
        s.visuals = v.clone();
        s.spacing.item_spacing = vec2(12., 6.);
        s.spacing.combo_width = 98.;
        s.spacing.button_padding = vec2(13., 7.);
        s.spacing.interact_size.y = 34.;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Button, em(14.));
        s.text_styles.insert(TextStyle::Heading, em(20.));
    });
}
struct Row {
    typeset: std::sync::OnceLock<dashboard::RowText>,
    flags: [bool; 4],
    keywords: String,
    subtitle: String,
    status: String,
    badge: String,
    labels: [String; 5],
    e: Entry,
    values: Values,
    issue: String,
    probe: Value,
    days: Option<i64>,
    date: String,
}
struct View {
    rows: Vec<Row>,
    accounts: Vec<Value>,
    jobs: Value,
    error: String,
    busy: bool,
    paused: bool,
    round: i64,
    endpoint: String,
}
impl View {
    fn capture(s: &State) -> Self {
        let live = probe::live(s);
        let now = Utc::now().timestamp();
        let rows = s
            .list
            .iter()
            .map(|e| {
                let p = live[&e.config.node].clone();
                let r = s.readings.get(&e.id).cloned().unwrap_or_default();
                let (days, date) = expiry(e, now);
                Row::create(
                    e.clone(),
                    monitor::resolve(&r, &p, now),
                    r.issue,
                    p,
                    days,
                    date,
                )
            })
            .collect();
        Self {
            rows,
            accounts: s.vault.accounts.iter().map(|a| a.public()).collect(),
            jobs: s.jobs.clone(),
            error: if s.disk_error {
                "文件写入失败，请检查目录权限".into()
            } else {
                s.monitor_error.clone()
            },
            busy: s.measuring || s.busy,
            paused: s.paused,
            round: s.round,
            endpoint: s
                .vault
                .receiver
                .as_ref()
                .filter(|_| s.listener.is_some())
                .map(|r| r.endpoint())
                .unwrap_or_default(),
        }
    }
    fn account(&self, id: &str) -> String {
        self.accounts
            .iter()
            .find(|a| a["id"] == id)
            .map(|a| string(&a["name"]))
            .unwrap_or_else(|| "未绑定".into())
    }
}
#[derive(Default)]
struct Form {
    id: String,
    name: String,
    provider: String,
    products: Vec<String>,
    regions: String,
    key: String,
    secret: String,
    token: String,
    legacy: bool,
}
#[derive(PartialEq, Clone, Copy, Debug, Hash)]
enum Page {
    Home,
    Accounts,
    Receiver,
    Edit,
    Account,
}
struct Desk {
    display: (f32, f32),
    cached: Option<(u64, i64, Arc<View>)>,
    empty_only: bool,
    app: Arc<App>,
    rt: Handle,
    page: Page,
    search: String,
    filter: usize,
    vendor: String,
    sort: usize,
    msg: String,
    bad: bool,
    edit: Entry,
    account: Form,
    confirm: String,
    host: String,
    port: String,
    remote: bool,
    target: String,
    os: String,
}
fn blank() -> Entry {
    Entry {
        id: String::new(),
        rev: String::new(),
        config: Config {
            os: "Linux".into(),
            product: "other".into(),
            ..Default::default()
        },
        cloud: None,
        error: String::new(),
    }
}
impl Desk {
    fn new(app: Arc<App>, rt: Handle) -> Self {
        let (host, port) = rt
            .block_on(app.state.lock())
            .vault
            .receiver
            .as_ref()
            .map(|r| (r.host.clone(), r.port.to_string()))
            .unwrap_or_else(|| ("127.0.0.1".into(), "17864".into()));
        Self {
            display: (0., 0.),
            cached: None,
            empty_only: false,
            app,
            rt,
            page: Page::Home,
            search: String::new(),
            filter: 0,
            vendor: String::new(),
            sort: 0,
            msg: String::new(),
            bad: false,
            edit: blank(),
            account: Form::default(),
            confirm: String::new(),
            host,
            port,
            remote: false,
            target: String::new(),
            os: "Linux".into(),
        }
    }
    fn go(&mut self, page: Page) {
        if page != Page::Account {
            self.account = Form::default()
        }
        self.page = page;
        self.confirm.clear();
        self.msg.clear();
        self.bad = false;
    }
    fn action(&mut self, path: &str, b: Value, ok: &str) -> bool {
        self.confirm.clear();
        match self.rt.block_on(operate(self.app.clone(), path, b)) {
            Ok(_) => {
                self.msg = ok.into();
                self.bad = false;
                true
            }
            Err(e) => {
                self.msg = e;
                self.bad = true;
                false
            }
        }
    }
    fn edit(&mut self, ui: &mut Ui, v: &View) {
        let id = self.edit.id.clone();
        let rev = self.edit.rev.clone();
        let row = v.rows.iter().find(|r| r.e.id == id);
        let mut save = false;
        panes(ui, |outer, right| {
            if !right {
                card().show(outer, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 10.;
                    text(
                        ui,
                        if id.is_empty() {
                            "添加服务器"
                        } else {
                            "编辑服务器"
                        },
                        21.,
                        INK,
                    );
                    let c = &mut self.edit.config;
                    field(ui, "名称", &mut c.name, "例如 生产机", false);
                    ui.horizontal(|ui| {
                        ui.label("操作系统");
                        for n in ["Linux", "Windows", "其他"] {
                            ui.selectable_value(&mut c.os, n.into(), n);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("云产品");
                        ComboBox::from_id_salt("product")
                            .selected_text(title(&c.product))
                            .show_ui(ui, |ui| {
                                for p in PRODUCTS {
                                    if ui
                                        .selectable_value(&mut c.product, p.into(), title(p))
                                        .changed()
                                    {
                                        c.account.clear();
                                        c.auto = p != "other";
                                        c.instance.clear();
                                        c.region.clear();
                                    }
                                }
                            });
                        if c.product != "other" {
                            ComboBox::from_id_salt("acc")
                                .width(175.)
                                .selected_text(v.account(&c.account))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut c.account,
                                        "".into(),
                                        "未绑定 / 环境变量",
                                    );
                                    for a in &v.accounts {
                                        if a["provider"] == cloud::vendor(&c.product) {
                                            ui.selectable_value(
                                                &mut c.account,
                                                string(&a["id"]),
                                                string(&a["name"]),
                                            );
                                        }
                                    }
                                });
                        }
                    });
                    if c.product != "other" {
                        if c.product != "rcs" {
                            field(
                                ui,
                                "地域代码",
                                &mut c.region,
                                "cn-hangzhou 或 ap-shanghai",
                                false,
                            );
                        }
                        field(
                            ui,
                            "实例 ID",
                            &mut c.instance,
                            "从厂商控制台复制，雨云填写数字",
                            false,
                        );
                        ui.checkbox(&mut c.auto, "自动同步到期时间和开关机状态");
                    }
                    field(
                        ui,
                        if c.auto {
                            "备用到期日"
                        } else {
                            "手动到期日"
                        },
                        &mut c.manual,
                        "YYYY-MM-DD，可留空",
                        false,
                    );
                    field(ui, "备注", &mut c.note, "可选", false);
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        save = primary(ui, "保存");
                        if ui.button("取消").clicked() {
                            self.go(Page::Home)
                        }
                        if !id.is_empty() {
                            if self.confirm == "delete" {
                                if ui
                                    .button(RichText::new("确认移除本地记录").color(RED))
                                    .clicked()
                                    && self.action("/remove", json!({"id":id,"rev":rev}), "已移除")
                                {
                                    self.go(Page::Home)
                                }
                            } else if ui.button("移除").clicked() {
                                self.confirm = "delete".into()
                            }
                        }
                    });
                    if self.confirm == "delete" {
                        text(
                            ui,
                            "移除本地记录会解除探针绑定，云厂商的实例保持原样。",
                            14.,
                            RED,
                        );
                    }
                });
            } else {
                card().show(outer,|ui|{
 ui.set_width(ui.available_width());ui.spacing_mut().item_spacing.y=10.;
 text(ui,"监控详情",21.,INK);
 if let Some(r)=row{
 let e=&r.e;
 text(ui,format!("{}   ·   {}   ·   {}",r.status,if e.config.auto&&e.cloud.is_some(){"自动同步"}else if e.config.auto{"备用日期"}else{"手动日期"},r.date),15.,SUB);
 if let Some(c)=&e.cloud{text(ui,format!("云状态上次同步    {}",clock(c.synced)),14.,SUB);}
 if !e.error.is_empty(){text(ui,&e.error,14.,RED);}
 metric_details(ui,r);ui.add_space(3.);
 if !r.issue.is_empty(){text(ui,&r.issue,14.,AMBER);}
 if e.config.product!="other"{text(ui,format!("云监控只读权限   {}",monitor::permission(&e.config.product)),14.,SUB);}
 text(ui,"云端网络为公网速率，探针为系统网卡汇总。云端磁盘可能取使用率最高的分区。",14.,SUB);
 if e.config.node.is_empty(){
 if ui.button("为这台服务器配置探针").clicked(){self.target=id.clone();self.os=if e.config.os=="Windows"{"Windows"}else{"Linux"}.into();self.go(Page::Receiver);}
 }else{
 let p=&r.probe;
 text(ui,if p["online"]==true{format!("探针在线   {}   已运行 {} 小时",string(&p["host"]),p["uptime"].as_u64().unwrap_or(0)/3600)}else{format!("探针未上报   最近一次 {}",clock(p["seen"].as_i64().unwrap_or(0)))},15.,SUB);
 if ui.button(if self.confirm=="unbind"{"确认解除绑定"}else{"解除探针绑定"}).clicked(){
 if self.confirm!="unbind"{self.confirm="unbind".into()}else if self.action("/unbind",json!({"id":id,"rev":rev}),"已解绑"){self.go(Page::Home)}
 }
 }
 }else{
 text(ui,"可以先填名称和到期日。绑定云账号并填写实例信息后，桌面程序会优先获取云监控。",15.,SUB);
 text(ui,"使用手动日期的服务器也可以同步监控数据。",15.,SUB);
 }
 });
            }
        });
        if save {
            let c = &mut self.edit.config;
            c.name = c.name.trim().into();
            c.region = c.region.trim().into();
            c.instance = c.instance.trim().into();
            c.manual = c.manual.trim().into();
            let body = json!({"id":id,"rev":rev,"config":c});
            if self.action("/save", body, "已保存") {
                self.go(Page::Home);
                self.filter = 0;
                self.empty_only = false;
                self.search.clear();
                self.vendor.clear();
            }
        }
    }
    fn accounts(&mut self, ui: &mut Ui, v: &View) {
        ui.horizontal(|ui| {
            text(ui, "云账号", 23., INK);
            if primary(ui, "＋ 添加云账号") {
                self.account = Form {
                    provider: "ali".into(),
                    products: vec!["ecs".into(), "swas".into()],
                    ..Default::default()
                };
                self.go(Page::Account);
            }
        });
        text(
            ui,
            "导入时匹配账号、地域和实例 ID，保留手动维护的记录。每次修改权限后可重新导入。",
            15.,
            SUB,
        );
        if v.accounts.is_empty() {
            text(
                ui,
                "还没有账号。点上方添加云账号，查看各厂商的密钥获取教程。",
                16.,
                BLUE,
            );
        }
        for a in &v.accounts {
            let id = string(&a["id"]);
            let provider = string(&a["provider"]);
            let name = string(&a["name"]);
            let join = |key: &str| {
                a[key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(string)
                    .collect::<Vec<_>>()
            };
            let products = join("products");
            let regions = join("regions").join(", ");
            let job = &v.jobs[&id];
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 10.;
                ui.horizontal(|ui| {
                    let extra = if a["temporary"] == true { 535. } else { 448. };
                    let limit = (ui.available_width() - extra).clamp(95., 350.);
                    ui.allocate_ui_with_layout(
                        vec2(limit, 34.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add(
                                Label::new(RichText::new(&name).font(em(17.)).color(INK))
                                    .truncate(),
                            )
                            .on_hover_text(&name);
                        },
                    );
                    text(
                        ui,
                        format!(
                            "{}   ·   {} 台",
                            title(&provider),
                            v.rows.iter().filter(|r| r.e.config.account == id).count()
                        ),
                        15.,
                        BLUE,
                    );
                    if a["temporary"] == true {
                        text(ui, "临时凭据", 14., AMBER)
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if job["busy"] == true {
                            ui.label("正在导入…");
                            return;
                        }
                        if primary(ui, "一键导入") {
                            self.action("/import", json!({"id":id}), "已提交导入");
                        }
                        if ui.button("编辑与教程").clicked() {
                            self.account = Form {
                                id: id.clone(),
                                name,
                                provider: provider.clone(),
                                products: products.clone(),
                                regions: regions.clone(),
                                legacy: a["rain_auth"] == "legacy",
                                ..Default::default()
                            };
                            self.go(Page::Account)
                        }
                        if ui
                            .button(if self.confirm == id {
                                "确认移除账号"
                            } else {
                                "移除"
                            })
                            .clicked()
                        {
                            if self.confirm == id {
                                self.action("/forget", json!({"id":id}), "已移除账号");
                            } else {
                                self.confirm = id.clone()
                            }
                        }
                    });
                });
                text(
                    ui,
                    format!(
                        "{}     {}",
                        products
                            .iter()
                            .map(|p| title(p))
                            .collect::<Vec<_>>()
                            .join("   ·   "),
                        if regions.is_empty() {
                            "自动查询地域"
                        } else {
                            &regions
                        }
                    ),
                    14.,
                    SUB,
                );
                if let Some(s) = job["text"].as_str() {
                    text(
                        ui,
                        s,
                        15.,
                        if job["failed"] == true { AMBER } else { GREEN },
                    );
                }
            });
        }
    }
    fn account(&mut self, ui: &mut Ui) {
        let mut submit = false;
        let mut import = false;
        let mut back = false;
        let a = &mut self.account;
        panes(ui, |outer, right| {
            if !right {
                card().show(outer, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 10.;
                    text(
                        ui,
                        if a.id.is_empty() {
                            "添加云账号"
                        } else {
                            "修改云账号"
                        },
                        21.,
                        INK,
                    );
                    ui.add_enabled_ui(a.id.is_empty(), |ui| {
                        ui.horizontal(|ui| {
                            for p in ["ali", "tencent", "rain"] {
                                if ui
                                    .selectable_value(&mut a.provider, p.into(), title(p))
                                    .changed()
                                {
                                    a.products = PRODUCTS
                                        .iter()
                                        .filter(|x| cloud::vendor(x) == p)
                                        .map(|s| s.to_string())
                                        .collect();
                                    a.key.clear();
                                    a.secret.clear();
                                    a.token.clear();
                                    a.regions.clear();
                                    a.legacy = false;
                                }
                            }
                        });
                    });
                    field(ui, "账号名称", &mut a.name, "自定义，例如 生产环境", false);
                    let rain = a.provider == "rain";
                    let ali = a.provider == "ali";
                    if !a.id.is_empty() {
                        text(
                            ui,
                            "凭据全部留空沿用原值。换密钥时请填写完整的一组。",
                            14.,
                            SUB,
                        );
                    }
                    if rain {
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut a.legacy, false, "新版 Bearer");
                            ui.selectable_value(&mut a.legacy, true, "旧版 X-API-Key");
                        });
                    } else {
                        field(
                            ui,
                            if ali { "AccessKey ID" } else { "SecretId" },
                            &mut a.key,
                            "密钥 ID",
                            true,
                        );
                    }
                    field(
                        ui,
                        if rain {
                            "API Key"
                        } else if ali {
                            "AccessKey Secret"
                        } else {
                            "SecretKey"
                        },
                        &mut a.secret,
                        "粘贴完整密钥",
                        true,
                    );
                    if !rain {
                        field(ui, "临时 Token", &mut a.token, "仅临时凭据需要", true);
                        field(
                            ui,
                            "导入地域",
                            &mut a.regions,
                            "用逗号分隔，留空自动发现",
                            false,
                        );
                        ui.horizontal(|ui| {
                            ui.label("导入产品");
                            for p in PRODUCTS.iter().filter(|x| cloud::vendor(x) == a.provider) {
                                let mut has = a.products.iter().any(|t| t == p);
                                if ui.checkbox(&mut has, title(p)).changed() {
                                    a.products.retain(|s| s != p);
                                    if has {
                                        a.products.push(p.to_string())
                                    }
                                }
                            }
                        });
                    }
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        import = primary(ui, "保存并导入");
                        submit = ui.button("仅保存").clicked();
                        back = ui.button("取消").clicked();
                    });
                });
            } else {
                card().show(outer,|ui|{
 ui.set_width(ui.available_width());ui.spacing_mut().item_spacing.y=10.;
 text(ui,format!("{}密钥获取指南",title(&a.provider)),19.,INK);
 let (steps,links):(&[&str],&[(&str,&str)])=match a.provider.as_str(){
 "ali"=>(&["1   打开 RAM 控制台，创建只用于 API 访问的 RAM 用户。","2   给子用户授予所选产品的只读权限。ECS 使用 ecs:DescribeInstances 和 ecs:DescribeRegions，轻量使用 swas-open:ListInstances 和 swas-open:ListRegions。","3   监控另需 cms:DescribeMetricLast 或轻量的 swas-open:DescribeMonitorData。","4   在该用户的认证管理中创建 AccessKey，将 ID 和 Secret 分别复制到左侧。地域示例 cn-hangzhou。"],&[("RAM 控制台","https://ram.console.aliyun.com/"),("创建用户","https://help.aliyun.com/zh/ram/user-guide/create-a-ram-user"),("创建密钥","https://help.aliyun.com/zh/ram/user-guide/create-an-accesskey-pair"),("地域代码","https://help.aliyun.com/zh/ecs/user-guide/regions-and-zones")]),
 "tencent"=>(&["1   打开访问管理 CAM，创建支持编程访问的子用户。","2   按需授权 cvm:DescribeInstances、cvm:DescribeRegions 或 lighthouse:DescribeInstances、lighthouse:DescribeRegions。","3   添加 monitor:GetMonitorData 读取监控。","4   在子用户的 API 密钥中创建密钥，复制 SecretId 和 SecretKey。地域示例 ap-nanjing, ap-chengdu。"],&[("CAM 控制台","https://console.cloud.tencent.com/cam"),("创建用户","https://cloud.tencent.com/document/product/598/13674"),("管理密钥","https://cloud.tencent.com/document/product/598/37140"),("监控接口","https://cloud.tencent.com/document/api/248/31014"),("地域代码","https://cloud.tencent.com/document/product/213/6091")]),
 _=>(&["1   登录雨云，进入账户设置的 API 密钥页面，创建新版密钥。","2   勾选 rcs:read 读取实例和到期日，另选 rcs:monitor:read 读取监控。若限制来源 IP，请核对这台电脑的出口地址。","3   选新版 Bearer 并填写密钥，支持粘贴带 Bearer 前缀的值。已有旧密钥请选旧版。"],&[("雨云密钥管理","https://app.rainyun.com/account/settings/api-key"),("官方获取教程","https://www.rainyun.com/docs/platform/account/api-key")])
 };
 ui.add_space(9.);
 for (i,s) in steps.iter().enumerate(){step(ui,i+1,s.trim_start_matches(|c:char|c.is_ascii_digit()||c==' '));}
 ui.horizontal_wrapped(|ui|{for(l,url) in links{ui.hyperlink_to(RichText::new(format!("{l} ↗")).color(BLUE).size(13.5),*url);}});
 ui.separator();
 text(ui,"只授予查询权限。密钥保存在本地账号库中，探针包不携带云密钥。监控调用计入厂商 API 用量。",14.,SUB);
 });
            }
        });
        if back {
            self.go(Page::Accounts);
            return;
        }
        if import || submit {
            let name = a.name.trim().to_owned();
            let regions = a
                .regions
                .split(|c: char| c.is_whitespace() || c == ',' || c == '，')
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>();
            let b = json!({"id":a.id,"provider":a.provider,"name":name,"regions":regions,"products":a.products,"key_id":a.key.trim(),"secret":a.secret.trim(),"session":a.token.trim(),"rain_auth":if a.legacy{"legacy"}else{"bearer"}});
            if self.action("/account", b, "已保存") {
                self.go(Page::Accounts);
                if import {
                    let id = self
                        .rt
                        .block_on(self.app.state.lock())
                        .vault
                        .accounts
                        .iter()
                        .find(|a| a.name == name)
                        .map(|a| a.id.clone());
                    if let Some(id) = id {
                        self.action("/import", json!({"id":id}), "正在查询实例");
                    }
                }
            }
        }
    }

    fn receiver(&mut self, ui: &mut Ui, v: &View) {
        let active = !v.endpoint.is_empty();
        panes(ui, |outer, right| {
            if !right {
                card().show(outer,|ui|{
 ui.set_width(ui.available_width());ui.spacing_mut().item_spacing.y=10.;
 text(ui,"设置上报地址",20.,INK);
 text(ui,"仅缺少云监控指标时才需要探针。探针安装在被监控的服务器上，每 15 秒向这台电脑发送一次数据。",15.,SUB);
 if active{
 text(ui,format!("正在接收    {}",v.endpoint),16.,GREEN);
 text(ui,"停用后将暂停接收并使未激活的配对包失效。",14.,SUB);
 if ui.button(if self.confirm=="stop"{"确认停用"}else{"停用接收"}).clicked(){
 if self.confirm=="stop"{self.action("/stop",json!({}),"已停止接收");}else{self.confirm="stop".into()}
 }
 }else{
 field(ui,"本机地址",&mut self.host,"探针可到达的 IPv4 或域名",false);
 field(ui,"上报端口",&mut self.port,"17864",false);
 ui.checkbox(&mut self.remote,"允许远程探针连接（监听所有 IPv4 网卡）");
 text(ui,"127.0.0.1 只能用于本机。远程服务器建议通过私网连接，并将防火墙入站来源限制到对应服务器。",14.,SUB);
 if primary(ui,"启用 HTTPS 上报"){
 self.action("/receiver",json!({"host":self.host.trim(),"port":self.port.parse::<u16>().ok(),"remote":self.remote}),"已启用上报");
 }
 }
 });
            } else {
                card().show(outer,|ui|{
 ui.set_width(ui.available_width());ui.spacing_mut().item_spacing.y=10.;
 text(ui,"生成配对包",20.,INK);
 let selected=v.rows.iter().find(|r|r.e.id==self.target &&r.e.config.node.is_empty());
 ui.add_enabled_ui(active,|ui|{
 ComboBox::from_id_salt("target").width(330.).selected_text(selected.map(|r|r.e.config.name.as_str()).unwrap_or(if self.target.is_empty(){"首次上报时新建记录"}else{"请重新选择服务器"})).show_ui(ui,|ui|{
 ui.selectable_value(&mut self.target,"".into(),"首次上报时新建记录");
 for r in &v.rows{if r.e.config.node.is_empty()&&ui.selectable_value(&mut self.target,r.e.id.clone(),&r.e.config.name).clicked(){self.os=if r.e.config.os=="Windows"{"Windows"}else{"Linux"}.into();}}
 });
 ui.horizontal(|ui|{for os in ["Windows","Linux"]{ui.selectable_value(&mut self.os,os.into(),os);}});
 if primary(ui,"保存配对 ZIP"){
 let res=self.rt.block_on(operate(self.app.clone(),"/bundle",json!({"id":self.target,"os":self.os}))).and_then(|bytes|{
 let path=self.app.path.with_file_name(format!("Skydeck-Agent-{}-{}.zip",self.os,&unique()[..8]));
 let write=||->std::io::Result<()>{let mut tmp=tempfile::NamedTempFile::new_in(path.parent().unwrap())?;tmp.write_all(&bytes)?;tmp.persist_noclobber(&path)?;Ok(())};
 write().map_err(|_|"无法保存配对包，请检查目录权限".to_owned())?;Ok(path)
 });
 self.bad=res.is_err();self.msg=match res{Ok(p)=>format!("已保存到 {}",p.display()),Err(e)=>e};
 }
 });
 text(ui,"每台服务器单独生成，在 30 分钟内传到目标机器解压并启动。首次配对前请保持窗口开启。不要共享配对包或 agent.json。",15.,SUB);
 text(ui,if self.os=="Windows"{"Windows x64    双击 SkydeckAgent.exe，保持探针运行。"}else{"Linux x64    在解压目录执行 chmod +x skydeck-agent && ./skydeck-agent"},15.,INK);
 });
            }
        });
        ui.add_space(8.);
        text(ui, "已绑定的探针", 18., INK);
        let mut n = 0;
        for r in &v.rows {
            if !r.e.config.node.is_empty() {
                n += 1;
                ui.horizontal(|ui| {
                    ui.add(
                        Label::new(RichText::new(&r.e.config.name).font(em(16.)).color(INK))
                            .truncate(),
                    )
                    .on_hover_text(&r.e.config.name);
                    if r.probe["online"] == true {
                        text(ui, "在线", 15., GREEN)
                    } else {
                        text(ui, "未上报", 15., AMBER)
                    }
                    if ui.button("详情与解绑").clicked() {
                        self.edit = r.e.clone();
                        self.go(Page::Edit)
                    }
                });
            }
        }
        if n == 0 {
            text(
                ui,
                "还没有绑定探针。已获得所需云监控的服务器可以跳过这一步。",
                15.,
                SUB,
            );
        }
    }
}
impl eframe::App for Desk {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        BG.to_normalized_gamma_f32()
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.render(ctx)
    }
}
impl Desk {
    fn render(&mut self, ctx: &Context) {
        let display = (ctx.pixels_per_point(), ctx.screen_rect().width());
        if self.display != display {
            self.cached = None;
            self.display = display;
        }
        let now = Utc::now().timestamp();
        if let Ok(mut s) = self.app.state.try_lock() {
            if s.window.is_none() {
                s.window = Some(ctx.clone());
            }
            if self.cached.as_ref().is_none_or(|(rev, until, _)| {
                *rev != s.revision || now >= *until || *until - now > 15
            }) {
                let view = Arc::new(View::capture(&s));
                let deadline = view
                    .rows
                    .iter()
                    .flat_map(|r| r.values.iter().flatten())
                    .map(|p| p.at + if p.cloud { 601 } else { 56 })
                    .filter(|d| *d > now)
                    .min()
                    .unwrap_or(now + 15)
                    .min(now + 15);
                self.cached = Some((s.revision, deadline, view));
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
        let Some((_, until, v)) = &self.cached else {
            return;
        };
        ctx.request_repaint_after(Duration::from_secs((*until - now).clamp(1, 15) as u64));
        let v = v.clone();
        let small = ctx.screen_rect().width() < 1000.;
        let pad = if small { 14 } else { 24 };

        TopBottomPanel::top("nav")
            .frame(
                Frame::new()
                    .fill(NAV)
                    .inner_margin(Margin::symmetric(pad, 0)),
            )
            .show(ctx, |ui| {
                let (bar, _) = ui.allocate_exact_size(
                    vec2(ui.available_width(), if small { 56. } else { 64. }),
                    Sense::hover(),
                );
                let p = ui.painter();
                let mid = bar.left_center();
                dashboard::mark(p, mid + vec2(16., 0.));
                p.text(
                    mid + vec2(43., -1.),
                    Align2::LEFT_CENTER,
                    "Skydeck",
                    em(if small { 20. } else { 22. }),
                    WHITE,
                );
                let start = if small { 150. } else { 176. };
                if !small {
                    p.line_segment(
                        [mid + vec2(152., -11.), mid + vec2(152., 11.)],
                        Stroke::new(1.0f32, Color32::from_rgb(61, 77, 110)),
                    );
                }
                for (i, (page, label)) in [
                    (Page::Home, "服务器"),
                    (Page::Accounts, "云账号"),
                    (Page::Receiver, "探针"),
                ]
                .into_iter()
                .enumerate()
                {
                    let selected = self.page == page
                        || matches!(
                            (self.page, page),
                            (Page::Edit, Page::Home) | (Page::Account, Page::Accounts)
                        );
                    let w = if small { 90. } else { 102. };
                    let o = mid + vec2(start + w * (i as f32 + 0.5), 0.);
                    let rect = Rect::from_center_size(o, vec2(w - 6., 35.));
                    let resp = ui
                        .interact(rect, ui.id().with(page), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    let c = if selected || resp.hovered() {
                        WHITE
                    } else {
                        MIST
                    };
                    if selected || resp.hovered() {
                        p.rect_filled(
                            rect,
                            8,
                            if selected {
                                Color32::from_rgb(47, 65, 107)
                            } else {
                                Color32::from_rgb(38, 53, 84)
                            },
                        );
                    }
                    dashboard::nav_icon(p, o - vec2(if small { 25. } else { 26. }, 0.), i, c);
                    p.text(
                        o + vec2(12., 0.),
                        Align2::CENTER_CENTER,
                        label,
                        if selected {
                            em(14.5)
                        } else {
                            FontId::proportional(14.5)
                        },
                        c,
                    );
                    if resp.clicked() {
                        self.go(page);
                    }
                }
                let end = bar.right_center();
                let sync = Rect::from_center_size(end - vec2(52., 0.), vec2(104., 34.));
                let resp = ui.interact(
                    sync,
                    ui.id().with("sync"),
                    if v.busy {
                        Sense::hover()
                    } else {
                        Sense::click()
                    },
                );
                p.rect_filled(
                    sync,
                    8,
                    if resp.hovered() {
                        Color32::from_rgb(58, 83, 134)
                    } else {
                        Color32::from_rgb(39, 56, 92)
                    },
                );
                p.rect_stroke(
                    sync,
                    8,
                    Stroke::new(1.0f32, Color32::from_rgb(70, 92, 133)),
                    StrokeKind::Inside,
                );
                dashboard::nav_icon(p, sync.left_center() + vec2(18., 0.), 3, WHITE);
                p.text(
                    sync.center() + vec2(10., 0.),
                    Align2::CENTER_CENTER,
                    if v.busy { "同步中" } else { "立即同步" },
                    em(14.),
                    WHITE,
                );
                if !v.busy && resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.action("/sync", json!({}), "");
                }
                let pause = Rect::from_center_size(end - vec2(133., 0.), vec2(34., 34.));
                let tip = if v.paused {
                    "恢复云监控"
                } else {
                    "暂停云监控，本次运行有效。到期日照常同步。"
                };
                let toggle = ui
                    .interact(pause, ui.id().with("toggle"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(tip);
                if toggle.hovered() {
                    p.rect_filled(pause, 8, Color32::from_white_alpha(26));
                }
                dashboard::nav_icon(p, pause.center(), if v.paused { 5 } else { 4 }, MIST);
                if toggle.clicked() {
                    self.action("/pause", json!({"paused":!v.paused}), "");
                }
                if !small || v.paused {
                    let (message, dot) = if v.paused {
                        ("监控已暂停".into(), SUN)
                    } else if v.busy {
                        ("正在同步".into(), MIST)
                    } else if v.rows.is_empty() || v.round == 0 {
                        ("等待同步".into(), MIST)
                    } else {
                        (format!("上次检查  {}", clock(v.round)), MINT)
                    };
                    let a = p.text(
                        end - vec2(161., 0.),
                        Align2::RIGHT_CENTER,
                        message,
                        FontId::proportional(13.),
                        MIST,
                    );
                    p.circle_filled(a.left_center() - vec2(11., 0.), 3.5, dot);
                }
            });
        TopBottomPanel::bottom("foot")
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(Margin::symmetric(pad, 9)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    text(ui, "Skydeck   /   0.6", 12., SUB);
                    ui.add_space(4.);
                    text(
                        ui,
                        "云监控 5 分钟     ·     到期与状态 6 小时     ·     探针 15 秒",
                        12.,
                        SUB,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        text(
                            ui,
                            if small {
                                "北京时间"
                            } else {
                                "北京时间    ·    最小化可保持同步"
                            },
                            12.,
                            SUB,
                        );
                    });
                });
            });
        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin {
                left: pad,
                right: pad,
                top: 16,
                bottom: 1,
            }))
            .show(ctx, |ui| {
                if !v.error.is_empty() {
                    text(ui, &v.error, 15., RED);
                }
                if !self.msg.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        text(ui, &self.msg, 14., if self.bad { RED } else { GREEN });
                        if ui.small_button("关闭提示").clicked() {
                            self.msg.clear();
                        }
                    });
                }
                if self.page == Page::Home {
                    self.home(ui, &v);
                    return;
                }
                ScrollArea::vertical()
                    .id_salt(self.page)
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Edit => self.edit(ui, &v),
                        Page::Accounts => self.accounts(ui, &v),
                        Page::Receiver => self.receiver(ui, &v),
                        Page::Account => self.account(ui),
                        Page::Home => {}
                    });
            });
    }
}
fn window_icon() -> IconData {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for j in 0..64 {
        for i in 0..64 {
            let x = (i as f32 - 31.5).abs();
            let y = j as f32 - 31.5;
            let inside = (x - 14.).max(0.).hypot((y.abs() - 14.).max(0.)) < 18.;
            let layer = x <= 20.
                && ((y + 9.).abs() + x * 0.45 < 9.5
                    || (y - x * 0.45).abs() < 1.9
                    || (y - 8. - x * 0.45).abs() < 1.9);
            let pixel = if !inside {
                Color32::TRANSPARENT
            } else if layer {
                WHITE
            } else {
                BLUE
            };
            rgba.extend_from_slice(&pixel.to_array());
        }
    }
    IconData {
        rgba,
        width: 64,
        height: 64,
    }
}
pub fn open(app: Arc<App>, rt: Handle) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(window_icon())
            .with_inner_size([1280., 820.])
            .with_min_inner_size([780., 540.]),
        ..Default::default()
    };
    eframe::run_native(
        "Skydeck   ·   多云服务器管理",
        options,
        Box::new(move |cc| {
            setup(&cc.egui_ctx);
            Ok(Box::new(Desk::new(app, rt)))
        }),
    )
}

#[cfg(test)]
mod performance {
    use super::*;
    fn sample(i: usize) -> Entry {
        let mut e = blank();
        e.id = format!("row-{i}");
        e.rev = "1".into();
        e.config.name = format!("应用服务器 {i:02}");
        e.config.product = if i % 2 == 0 { "ecs" } else { "lighthouse" }.into();
        e.config.os = if i % 2 == 0 { "Linux" } else { "Windows" }.into();
        e.config.region = "cn-hangzhou".into();
        e.config.instance = format!("instance-{i}");
        e.config.node = format!("{i:064x}");
        e.config.manual = format!("2031-01-{:02}", 1 + i % 28);
        e
    }
    #[test]
    #[ignore = "local CPU timing; run with --release --ignored --nocapture"]
    fn dashboard_timing() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let mut s = State {
            metrics: json!({}),
            ..Default::default()
        };
        let now = Utc::now().timestamp();
        for i in 0..10 {
            let e = sample(i);
            s.metrics[&e.config.node] = json!({"seen":now,"host":"demo","cpu":21.8,"ram":123,"ram_total":512,"disk":301,"disk_total":512,"net_in":12476,"net_out":924672,"uptime":500});
            s.list.push(e)
        }
        let app = Arc::new(App {
            path: temp.path().join("servers.json"),
            vault_path: temp.path().join("servers.vault"),
            state: Mutex::new(s),
            wake: Notify::new(),
            measure: Notify::new(),
            client: reqwest::Client::new(),
        });
        let mut desk = Desk::new(app.clone(), rt.handle().clone());
        let ctx = Context::default();
        setup(&ctx);
        let mut times = Vec::new();
        for n in 0..1550 {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 820.))),
                time: Some(n as f64 / 60.),
                ..Default::default()
            };
            input
                .events
                .push(Event::PointerMoved(pos2(370., 260. + (n % 430) as f32)));
            let start = std::time::Instant::now();
            let out = ctx.run(input, |cx| desk.render(cx));
            std::hint::black_box(ctx.tessellate(out.shapes, out.pixels_per_point));
            if n >= 50 {
                times.push(start.elapsed().as_nanos() as u64)
            }
        }
        times.sort_unstable();
        println!(
            "CPU frame us p50={:.1} p95={:.1}",
            times[750] as f64 / 1000.,
            times[1425] as f64 / 1000.
        );
    }

    #[test]
    fn dashboard_clicks_cache_and_small_window() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let mut state = State::default();
        state.list = (0..10).map(sample).collect();
        let app = Arc::new(App {
            path: temp.path().join("servers.json"),
            vault_path: temp.path().join("servers.vault"),
            state: Mutex::new(state),
            wake: Notify::new(),
            measure: Notify::new(),
            client: reqwest::Client::new(),
        });
        let mut desk = Desk::new(app.clone(), rt.handle().clone());
        let ctx = Context::default();
        setup(&ctx);
        let mut t = 0.;
        let mut frame = |d: &mut Desk, width: f32, events: Vec<Event>| {
            t += 0.04;
            let input = RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(width, if width < 900. { 560. } else { 820. }),
                )),
                time: Some(t),
                ..Default::default()
            };
            let out = ctx.run(input, |cx| d.render(cx));
            assert!(!out.shapes.is_empty());
        };
        for _ in 0..3 {
            frame(&mut desk, 1280., vec![]);
        }
        let initial = desk.cached.as_ref().unwrap().2.clone();
        frame(&mut desk, 1280., vec![]);
        assert!(Arc::ptr_eq(&initial, &desk.cached.as_ref().unwrap().2));
        {
            let mut s = app.state.blocking_lock();
            s.list[0].config.name = "改名".into();
            s.changed();
        }
        frame(&mut desk, 1280., vec![]);
        let v = desk.cached.as_ref().unwrap().2.clone();
        assert_eq!(v.rows[0].e.config.name, "改名");
        desk.search = "CN-HANGZHOU".into();
        assert_eq!(desk.filtered(&v).len(), 10);
        desk.vendor = "ali".into();
        assert_eq!(desk.filtered(&v).len(), 5);
        desk.search = "改名".into();
        assert_eq!(desk.filtered(&v).len(), 1);
        desk.vendor.clear();
        desk.search.clear();
        for page in [
            Page::Accounts,
            Page::Account,
            Page::Receiver,
            Page::Edit,
            Page::Home,
        ] {
            desk.go(page);
            for width in [780., 1060., 1280.] {
                frame(&mut desk, width, vec![]);
            }
        }
        let mut click = |d: &mut Desk, pos: Pos2| {
            for pressed in [true, false] {
                frame(
                    d,
                    1280.,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
            frame(d, 1280., vec![]);
        };
        click(&mut desk, pos2(1070., 110.));
        assert_eq!(desk.filter, 3);
        click(&mut desk, pos2(80., 105.));
        assert_eq!(desk.filter, 0);
        click(&mut desk, pos2(129., 286.));
        assert_eq!(desk.page, Page::Edit);
        assert_eq!(desk.edit.config.name, "改名");
        click(&mut desk, pos2(350., 34.));
        assert_eq!(desk.page, Page::Accounts);
        click(&mut desk, pos2(449., 32.));
        assert_eq!(desk.page, Page::Receiver);
    }
    #[test]
    fn detail_readings_stay_on_one_line() {
        let ctx = Context::default();
        setup(&ctx);
        let time = Utc::now().timestamp();
        let values = std::array::from_fn(|i| {
            Some(Point {
                value: if i < 3 { 99.9 } else { 145302. },
                cloud: i % 2 == 0,
                quantity: false,
                at: time,
            })
        });
        let row = Row::create(
            sample(0),
            values,
            String::new(),
            Value::Null,
            None,
            String::new(),
        );
        for width in [438., 568., 730.] {
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 600.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| metric_details(ui, &row));
                },
            );
            let mut samples = 0;
            for shape in out.shapes {
                if let Shape::Text(t) = shape.shape {
                    if t.galley.text() == clock(time) {
                        samples += 1;
                    }
                    assert_eq!(t.galley.rows.len(), 1);
                    assert!(t.pos.x + t.galley.size().x <= width);
                }
            }
            assert_eq!(samples, 5);
        }
    }
    #[test]
    fn dates_use_beijing_and_account_for_exact_expiry() {
        let mut e = sample(0);
        e.config.manual = "2031-01-01".into();
        let ts = DateTime::parse_from_rfc3339("2030-12-31T16:15:00Z")
            .unwrap()
            .timestamp();
        assert_eq!(expiry(&e, ts).0, Some(0));
        e.config.auto = true;
        e.cloud = Some(Snapshot {
            expiry: Some("2031-01-01T00:01:00+08:00".into()),
            ..Default::default()
        });
        assert!(expiry(&e, ts).0.unwrap() < 0);
        e.cloud.as_mut().unwrap().metered = true;
        assert_eq!(expiry(&e, ts).0, None);
    }
}
