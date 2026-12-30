use super::*;

const TINT: Color32 = Color32::from_rgb(237, 243, 255);
const FAINT: Color32 = Color32::from_rgb(247, 249, 253);
const VIOLET: Color32 = Color32::from_rgb(131, 101, 224);

pub(super) fn mark(p: &Painter, o: Pos2) {
    p.rect_filled(Rect::from_center_size(o, vec2(31., 31.)), 9, BLUE);
    for d in [4., 0.] {
        p.add(Shape::line(
            vec![o + vec2(-9., d), o + vec2(0., d + 4.3), o + vec2(9., d)],
            Stroke::new(1.65_f32, WHITE),
        ));
    }
    p.add(Shape::convex_polygon(
        vec![
            o + vec2(-10., -4.3),
            o + vec2(0., -9.),
            o + vec2(10., -4.3),
            o,
        ],
        WHITE,
        Stroke::NONE,
    ));
}
fn icon(p: &Painter, o: Pos2, i: usize, c: Color32) {
    let line = Stroke::new(1.65_f32, c);
    let at = |x, y| o + vec2(x, y);
    let rect = |x, y, w, h| Rect::from_center_size(at(x, y), vec2(w, h));
    let path = |v| {
        p.add(Shape::line(v, line));
    };
    match i {
        0 => {
            for y in [-4.8, 4.8] {
                p.rect_stroke(rect(0., y, 19., 7.), 2, line, StrokeKind::Middle);
                p.circle_filled(at(-5.5, y), 1.1, c);
                p.line_segment([at(2., y), at(6., y)], line);
            }
        }
        1 => {
            path(vec![
                at(-11., 1.),
                at(-6., 1.),
                at(-3., -8.),
                at(2., 8.),
                at(5., -2.),
                at(7., 1.),
                at(11., 1.),
            ]);
        }
        2 => {
            p.rect_stroke(rect(0., 1., 18., 17.), 3, line, StrokeKind::Middle);
            for x in [-4.5, 4.5] {
                p.line_segment([at(x, -10.), at(x, -5.)], line);
            }
            p.line_segment([at(-9., -2.5), at(9., -2.5)], line);
            for x in [-4., 0., 4.] {
                p.circle_filled(at(x, 3.5), 1.05, c);
            }
        }
        _ => {
            p.circle_stroke(o, 9.4, line);
            p.line_segment([at(0., -5.), at(0., 1.5)], line);
            p.circle_filled(at(0., 5.), 1.1, c);
        }
    }
}

pub(super) fn nav_icon(p: &Painter, o: Pos2, i: usize, c: Color32) {
    let s = Stroke::new(1.45f32, c);
    let pt = |x, y| o + vec2(x, y);
    let path = |v| {
        p.add(Shape::line(v, s));
    };
    match i {
        0 => {
            for y in [-4., 4.] {
                p.rect_stroke(
                    Rect::from_center_size(pt(0., y), vec2(15., 5.6)),
                    1.7,
                    s,
                    StrokeKind::Middle,
                );
                p.circle_filled(pt(-4., y), 0.9, c);
            }
        }
        1 => {
            path(vec![
                pt(-4., 5.),
                pt(-6., 4.6),
                pt(-8., 3.),
                pt(-8.5, 1.),
                pt(-8., -1.),
                pt(-6., -3.),
                pt(-4., -3.5),
                pt(-3., -5.5),
                pt(-1., -7.),
                pt(2., -7.),
                pt(4., -6.),
                pt(5.5, -4.),
                pt(6., -2.),
                pt(8., -1.),
                pt(9., 1.5),
                pt(8., 4.),
                pt(6., 5.),
                pt(-4., 5.),
            ]);
        }
        2 => {
            path(vec![
                pt(-9., 0.),
                pt(-5., 0.),
                pt(-2., -7.),
                pt(2., 7.),
                pt(5., 0.),
                pt(9., 0.),
            ]);
        }
        3 => {
            for a in [0., std::f32::consts::PI] {
                path(
                    (0..=12)
                        .map(|j| {
                            let t = a + 0.32 + j as f32 * 0.2;
                            pt(t.cos() * 7., t.sin() * 7.)
                        })
                        .collect(),
                );
                let d = a.cos();
                path(vec![
                    pt(-6.6 * d, 6.8 * d),
                    pt(-6.6 * d, 2.8 * d),
                    pt(-2.6 * d, 2.8 * d),
                ]);
            }
        }
        4 => {
            p.circle_stroke(o, 8., s);
            for x in [-2., 2.] {
                p.line_segment([pt(x, -3.2), pt(x, 3.2)], s);
            }
        }
        _ => {
            p.circle_stroke(o, 8., s);
            p.add(Shape::convex_polygon(
                vec![pt(-2., -4.), pt(4., 0.), pt(-2., 4.)],
                c,
                Stroke::NONE,
            ));
        }
    }
}
fn ring(p: &Painter, o: Pos2, r: f32, c: Color32, count: usize, total: usize, i: usize) {
    let width = if r > 20. { 4.2 } else { 3. };
    p.circle_stroke(o, r, Stroke::new(width, c.gamma_multiply(0.14)));
    if count > 0 {
        let sweep = std::f32::consts::TAU * count as f32 / total.max(1) as f32;
        let n = (sweep * 10.).ceil() as usize;
        let points: Vec<_> = (0..=n)
            .map(|k| {
                let t = sweep * k as f32 / n as f32;
                o + vec2(t.sin(), -t.cos()) * r
            })
            .collect();
        for pos in [points[0], points[n]] {
            p.circle_filled(pos, width / 2., c);
        }
        p.add(Shape::line(points, Stroke::new(width, c)));
    }
    icon(p, o, i, c);
}

fn deck_card(p: &Painter, r: Rect, small: bool, active: bool) {
    let mut mesh = Mesh::default();
    // Rounded gradient in one draw call. No texture allocation during resize.
    let a = if active {
        [46., 78., 211.]
    } else {
        [54., 80., 161.]
    };
    let b = if active {
        [94., 133., 255.]
    } else {
        [107., 134., 214.]
    };
    for i in 0..=18 {
        let t = i as f32 / 18.;
        let x = if i < 6 {
            13. * (1. - (i as f32 * std::f32::consts::PI / 12.).cos())
        } else if i > 12 {
            r.width() - 13. * (1. - ((18 - i) as f32 * std::f32::consts::PI / 12.).cos())
        } else {
            13. + (r.width() - 26.) * (t * 3. - 1.)
        };
        let d = (13. - x.min(r.width() - x)).max(0.);
        let pad = 13. - (169. - d * d).max(0.).sqrt();
        for (y, u) in [(r.top() + pad, 0.), (r.bottom() - pad, 1.)] {
            let w = 0.85 * x / r.width() + u * 0.15;
            let channel = |j: usize| (a[j] + (b[j] - a[j]) * w) as u8;
            mesh.colored_vertex(
                pos2(r.left() + x, y),
                Color32::from_rgb(channel(0), channel(1), channel(2)),
            );
        }
        if i > 0 {
            let n = 2 * i;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
    }
    p.add(Shape::mesh(mesh));
    let o = r.right_center() - vec2(if small { 34. } else { 53. }, 0.);
    let k = if small {
        0.68
    } else if r.height() < 85. {
        0.88
    } else {
        1.03
    };
    let at = |x, y| o + vec2(x, y) * k;
    let p = p.with_clip_rect(r.shrink2(vec2(2., 1.)));
    for y in [-25., -8., 9., 26.] {
        let z = at(-28., y);
        let q = at(if small { -51. } else { -72. }, y + 16.);
        p.add(Shape::line(
            vec![z, q, q - vec2(if small { 10. } else { 30. }, 0.)],
            Stroke::new(1.0f32, Color32::from_rgb(106, 148, 246)),
        ));
        p.circle_filled(q, 1.8, Color32::from_rgb(146, 196, 255));
        p.line_segment(
            [at(13., y + 9.), at(49., y - 8.)],
            Stroke::new(1.0f32, Color32::from_rgb(131, 169, 255)),
        );
    }
    for (i, h) in [10., -2., -14.].into_iter().enumerate() {
        let l = at(-29., h);
        let m = at(0., h + 12.);
        let right = at(29., h);
        let down = vec2(0., 7. * k);
        let poly = |v, c| {
            p.add(Shape::convex_polygon(v, c, Stroke::NONE));
        };
        poly(
            vec![l, m, m + down, l + down],
            Color32::from_rgb(131, 169, 252),
        );
        poly(
            vec![m, right, right + down, m + down],
            Color32::from_rgb(86, 126, 231),
        );
        poly(
            vec![l, at(0., h - 12.), right, m],
            if i == 2 {
                Color32::from_rgb(237, 246, 255)
            } else {
                Color32::from_rgb(194, 218, 255)
            },
        );
        p.line_segment([l, m], Stroke::new(1.1f32, WHITE));
        for d in [5., 9.] {
            p.circle_filled(
                at(-29. + d, h + 3.8 + d * 0.41),
                1.18 * k,
                if i == 0 { MINT } else { WHITE },
            );
        }
        p.line_segment(
            [at(7., h + 12.7), at(23., h + 6.)],
            Stroke::new(1.4f32, Color32::from_rgb(179, 223, 255)),
        );
    }
}
fn os_icon(p: &Painter, o: Pos2, os: &str) {
    let bg = if os == "Windows" {
        TINT
    } else {
        Color32::from_rgb(240, 243, 249)
    };
    p.rect_filled(Rect::from_center_size(o, Vec2::splat(31.)), 8, bg);
    if os == "Windows" {
        for x in [-3.75, 3.75] {
            for y in [-3.75, 3.75] {
                p.rect_filled(
                    Rect::from_center_size(o + vec2(x, y), Vec2::splat(6.35)),
                    0,
                    BLUE,
                );
            }
        }
    } else {
        let stroke = Stroke::new(1.45_f32, SUB);
        p.rect_stroke(
            Rect::from_center_size(o, vec2(17., 14.)),
            2,
            stroke,
            StrokeKind::Middle,
        );
        p.add(Shape::line(
            vec![o + vec2(-5., -3.), o + vec2(-2., 0.), o + vec2(-5., 3.)],
            stroke,
        ));
        p.line_segment([o + vec2(0., 3.), o + vec2(5., 3.)], stroke);
    }
}
// Laid out once per visible row and display scale. Colors and hover are applied at paint time.
pub(super) struct RowText {
    name: Arc<Galley>,
    subtitle: Arc<Galley>,
    product: Arc<Galley>,
    state: Arc<Galley>,
    labels: [Arc<Galley>; 5],
    arrows: [Arc<Galley>; 2],
    date: Arc<Galley>,
    badge: Arc<Galley>,
}
impl Row {
    fn layout(&self, p: &Painter, small: bool) -> &RowText {
        self.typeset.get_or_init(|| {
            let make = |s: &str, size: f32| {
                p.layout_no_wrap(s.into(), FontId::proportional(size), Color32::PLACEHOLDER)
            };
            let strong =
                |s: &str, size: f32| p.layout_no_wrap(s.into(), em(size), Color32::PLACEHOLDER);
            RowText {
                name: strong(&self.e.config.name, if small { 13.5 } else { 15.5 }),
                subtitle: make(&self.subtitle, if small { 11.5 } else { 12.5 }),
                product: make(title(&self.e.config.product), if small { 13. } else { 14. }),
                state: make(&self.status, 12.5),
                labels: std::array::from_fn(|i| {
                    make(
                        &self.labels[i],
                        match (small, i < 3) {
                            (true, true) => 12.5,
                            (false, true) => 14.5,
                            (true, false) => 12.,
                            _ => 13.5,
                        },
                    )
                }),
                arrows: [make("↓", 14.), make("↑", 14.)],
                date: make(
                    if small {
                        self.date.get(..10).unwrap_or(&self.date)
                    } else {
                        &self.date
                    },
                    12.5,
                ),
                badge: strong(&self.badge, 12.5),
            }
        })
    }
    pub(super) fn create(
        e: Entry,
        values: Values,
        issue: String,
        probe: Value,
        days: Option<i64>,
        date: String,
    ) -> Self {
        let c = &e.config;
        let keywords = [&c.name, &c.instance, &c.note, &c.region, &c.os]
            .map(|s| s.as_str())
            .join("\n")
            .to_lowercase();
        let labels = std::array::from_fn(|i| metric(values[i], i));
        let subtitle = if c.region.is_empty() {
            c.os.clone()
        } else {
            format!("{}  ·  {}", c.os, c.region)
        };
        let status = if !e.error.is_empty() {
            "同步异常".into()
        } else if c.product == "other" || (!c.auto && e.cloud.is_none()) {
            if c.node.is_empty() {
                "手动维护".into()
            } else if probe["online"] == true {
                "探针在线".into()
            } else {
                "未上报".into()
            }
        } else {
            power(&e)
        };
        let badge = match days {
            Some(d) if d < 0 => "已过期".into(),
            Some(0) => "今天到期".into(),
            Some(d) => format!("剩 {d} 天"),
            None => date.clone(),
        };
        let cloud = values.iter().flatten().any(|p| p.cloud);
        let missing = values.iter().all(Option::is_none);
        let attention = missing
            || !e.error.is_empty()
            || (!c.node.is_empty() && probe["online"] != true)
            || values.iter().any(Option::is_none);
        let flags = [true, cloud, days.is_some_and(|d| d <= 30), attention];
        Self {
            e,
            values,
            issue,
            probe,
            days,
            date,
            typeset: Default::default(),
            keywords,
            labels,
            subtitle,
            status,
            badge,
            flags,
        }
    }
    fn tooltip(&self) -> String {
        use std::fmt::Write;
        let c = &self.e.config;
        let mut t = c.name.clone();
        for s in [&c.instance, &c.note] {
            if !s.is_empty() {
                let _ = write!(t, "\n{s}");
            }
        }
        let source = if !c.auto {
            "手动日期"
        } else if self.e.cloud.is_none() && !c.manual.is_empty() {
            "备用日期"
        } else {
            "云端同步"
        };
        let _ = write!(t, "\n{source}    {}", self.date);
        for (i, p) in self.values.iter().enumerate() {
            if let Some(p) = p {
                let _ = write!(
                    t,
                    "\n{}    {}    {}    {}",
                    ["CPU", "内存", "磁盘", "下载", "上传"][i],
                    self.labels[i],
                    if p.cloud { "云端" } else { "探针" },
                    clock(p.at)
                );
            }
        }
        for s in [&self.issue, &self.e.error] {
            if !s.is_empty() {
                let _ = write!(t, "\n{s}");
            }
        }
        t
    }
}
impl Desk {
    pub(super) fn filtered<'a>(&self, v: &'a View) -> Vec<&'a Row> {
        let q = self.search.trim().to_lowercase();
        let mut rows: Vec<_> = v
            .rows
            .iter()
            .filter(|r| {
                r.flags[self.filter]
                    && (self.vendor.is_empty() || self.vendor == cloud::vendor(&r.e.config.product))
                    && (q.is_empty() || r.keywords.contains(&q))
                    && (!self.empty_only || r.values.iter().all(Option::is_none))
            })
            .collect();
        rows.sort_by(|a, b| match self.sort {
            1 => a.e.config.name.cmp(&b.e.config.name),
            2..=4 => {
                let i = self.sort - 2;
                let value = |r: &Row| r.values[i].filter(|m| !m.quantity).map_or(-1., |m| m.value);
                value(b).total_cmp(&value(a))
            }
            _ => a.days.unwrap_or(i64::MAX).cmp(&b.days.unwrap_or(i64::MAX)),
        });
        rows
    }
    fn summary(&mut self, ui: &mut Ui, v: &View) {
        let narrow = ui.available_width() < 956.;
        let compact = narrow || ui.available_height() < 650. || v.rows.len() >= 9;
        let mut counts = [0usize; 4];
        for row in &v.rows {
            for (i, f) in row.flags.iter().enumerate() {
                counts[i] += usize::from(*f);
            }
        }
        ui.columns(4, |cols| {
            for (i, ui) in cols.iter_mut().enumerate() {
                let selected = i == self.filter;
                let label = ["全部服务器", "云监控可用", "到期提醒", "待检查"][i];
                let tip = [
                    "显示全部服务器并清除筛选",
                    "至少一项监控来自云端",
                    "30 天内到期或已过期",
                    "监控缺项、同步失败或已绑定的探针未上报",
                ][i];
                let accent = [BLUE, TEAL, ORANGE, VIOLET][i];
                let (r, res) = ui.allocate_exact_size(
                    vec2(
                        ui.available_width(),
                        if narrow {
                            72.
                        } else if compact {
                            76.
                        } else {
                            94.
                        },
                    ),
                    Sense::click(),
                );
                let p = ui.painter();
                p.rect_filled(r.translate(vec2(0., 2.)), 13, SHADOW);
                if i == 0 {
                    deck_card(p, r, narrow, selected || res.hovered());
                } else {
                    p.rect_filled(r, 13, WHITE);
                }
                p.rect_stroke(
                    r,
                    13,
                    Stroke::new(
                        if selected && i > 0 { 1.8f32 } else { 1.0f32 },
                        if i == 0 {
                            Color32::TRANSPARENT
                        } else if selected || res.hovered() {
                            accent
                        } else {
                            LINE
                        },
                    ),
                    StrokeKind::Inside,
                );
                let start = r.left_center() + vec2(if narrow { 14. } else { 20. }, 0.);
                let fg = if i == 0 { WHITE } else { INK };
                let muted = if i == 0 {
                    Color32::from_rgb(222, 233, 255)
                } else {
                    SUB
                };
                p.text(
                    start - vec2(0., if compact { 16. } else { 20. }),
                    Align2::LEFT_CENTER,
                    label,
                    em(if narrow { 13. } else { 14. }),
                    muted,
                );
                let n = p.text(
                    start + vec2(0., if compact { 10. } else { 12. }),
                    Align2::LEFT_CENTER,
                    counts[i],
                    em(if compact { 28. } else { 34. }),
                    fg,
                );
                p.text(
                    n.right_bottom() + vec2(6., -3.),
                    Align2::LEFT_BOTTOM,
                    "台",
                    FontId::proportional(13.),
                    muted,
                );
                let o = r.right_center() - vec2(if narrow { 34. } else { 50. }, 0.);
                if i != 0 {
                    ring(
                        p,
                        o,
                        if narrow { 19. } else { 24. },
                        accent,
                        counts[i],
                        counts[0],
                        i,
                    );
                }
                if res
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.filter = if selected { 0 } else { i };
                    self.empty_only = false;
                    if i == 0 {
                        self.search.clear();
                        self.vendor.clear();
                    }
                }
            }
        });
    }
    fn toolbar(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let small = width < 955.;
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding = vec2(if small { 8. } else { 13. }, 7.);
            if width > 1040. {
                ui.label(RichText::new("服务器列表").font(em(17.)).color(INK));
                ui.add_space(6.);
            }
            let search_id = ui.make_persistent_id("search");
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
                ui.memory_mut(|m| m.request_focus(search_id));
            }
            let r = ui.add(
                TextEdit::singleline(&mut self.search)
                    .id(search_id)
                    .hint_text(if small {
                        "搜索"
                    } else {
                        "搜索名称、地域或备注"
                    })
                    .desired_width((width - 740.).clamp(105., 209.))
                    .margin(Margin {
                        left: 31,
                        right: 28,
                        top: 8,
                        bottom: 8,
                    }),
            );
            let o = r.rect.left_center() - vec2(16., 1.);
            ui.painter()
                .circle_stroke(o, 5., Stroke::new(1.45_f32, SUB));
            ui.painter().line_segment(
                [o + vec2(3.6, 3.6), o + vec2(8., 8.)],
                Stroke::new(1.45_f32, SUB),
            );
            if !self.search.is_empty() {
                let x = r.rect.right_center() + vec2(14., 0.);
                ui.painter().text(
                    x,
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(18.),
                    SUB,
                );
                if ui
                    .interact(
                        Rect::from_center_size(x, Vec2::splat(23.)),
                        r.id.with("clear"),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    self.search.clear();
                }
            }
            ComboBox::from_id_salt("vendor")
                .width(96.)
                .selected_text(if small && self.empty_only {
                    "仅无数据"
                } else if self.vendor.is_empty() {
                    "全部厂商"
                } else {
                    title(&self.vendor)
                })
                .show_ui(ui, |ui| {
                    if small {
                        ui.checkbox(&mut self.empty_only, "仅无数据");
                        ui.separator();
                    }
                    for k in ["", "ali", "tencent", "rain", "other"] {
                        ui.selectable_value(
                            &mut self.vendor,
                            k.into(),
                            if k.is_empty() {
                                "全部厂商"
                            } else {
                                title(k)
                            },
                        );
                    }
                });
            let order = ["到期优先", "名称排序", "CPU 降序", "内存降序", "磁盘降序"];
            ComboBox::from_id_salt("sort")
                .width(105.)
                .selected_text(order[self.sort])
                .show_ui(ui, |ui| {
                    for (i, s) in order.iter().enumerate() {
                        ui.selectable_value(&mut self.sort, i, *s);
                    }
                });
            if !small {
                let (r, res) = ui.allocate_exact_size(vec2(104., 34.), Sense::click());
                let c = if self.empty_only || res.hovered() {
                    BLUE
                } else {
                    SUB
                };
                if self.empty_only || res.hovered() {
                    ui.painter().rect_filled(r, 7, TINT);
                }
                let o = r.left_center() + vec2(16., 0.);
                let at = |x, y| o + vec2(x, y);
                ui.painter().add(Shape::closed_line(
                    vec![
                        at(-6.5, -5.),
                        at(6.5, -5.),
                        at(1.5, 1.),
                        at(1.5, 5.),
                        at(-1.5, 6.5),
                        at(-1.5, 1.),
                    ],
                    Stroke::new(1.35f32, c),
                ));
                ui.painter().text(
                    o + vec2(14., 0.),
                    Align2::LEFT_CENTER,
                    "仅无数据",
                    FontId::proportional(14.),
                    c,
                );
                if res
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("只看缺少全部监控的服务器")
                    .clicked()
                {
                    self.empty_only = !self.empty_only;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary(
                    ui,
                    if small {
                        "＋ 添加"
                    } else {
                        "＋ 添加服务器"
                    },
                ) {
                    self.edit = blank();
                    self.go(Page::Edit)
                }
                if ui.button("从云端导入").clicked() {
                    self.go(Page::Accounts)
                }
            });
        });
    }
    pub(super) fn home(&mut self, ui: &mut Ui, v: &View) {
        self.summary(ui, v);
        ui.add_space(9.);
        let w = ui.available_width();
        let small = w < 955.;
        let body = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(body.translate(vec2(0., 2.)), 14, SHADOW);
        ui.painter().rect_filled(body, 14, WHITE);
        ui.painter()
            .rect_stroke(body, 14, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
        Frame::new()
            .inner_margin(Margin::symmetric(15, 9))
            .show(ui, |ui| {
                ui.set_width(w - 30.);
                self.toolbar(ui);
            });
        let rows = self.filtered(v);
        let (head, _) = ui.allocate_exact_size(vec2(w, 33.), Sense::hover());
        ui.painter()
            .rect_filled(head.shrink2(vec2(1., 0.)), 0, FAINT);
        let x = if small {
            [0.018, 0.241, 0.379, 0.462, 0.548, 0.644, 0.799]
        } else {
            [0.017, 0.249, 0.391, 0.487, 0.583, 0.68, 0.821]
        };
        for (i, n) in [
            "服务器 / 系统",
            "云产品 / 状态",
            "CPU",
            "内存",
            "磁盘",
            "网络 ↓ / ↑",
            if small {
                "到期时间"
            } else {
                "到期时间 · 北京"
            },
        ]
        .iter()
        .enumerate()
        {
            ui.painter().text(
                head.left_center() + vec2(w * x[i], 0.),
                Align2::LEFT_CENTER,
                *n,
                em(if small { 12. } else { 13. }),
                SUB,
            );
        }
        ui.spacing_mut().item_spacing.y = 0.;
        let height = (body.bottom() - ui.cursor().top() - 37.).max(100.);
        let capacity = ((height / 46.).floor() as usize).max(1);
        let h = ((height - 1.) / rows.len().clamp(1, capacity) as f32)
            .floor()
            .clamp(46., 76.);
        let mut clicked = None;
        if rows.is_empty() {
            ui.allocate_ui_with_layout(vec2(w, height), Layout::top_down(Align::Center), |ui| {
                ui.add_space((height * 0.5 - if height >= 220. { 95. } else { 58. }).max(0.));
                if height >= 220. {
                    let (r, _) = ui.allocate_exact_size(vec2(120., 75.), Sense::hover());
                    let p = ui.painter();
                    p.circle_filled(r.center(), 35., TINT);
                    for (dx, dy, rad) in [(-44., 12., 3.), (42., -12., 4.), (33., 22., 2.)] {
                        p.circle_filled(
                            r.center() + vec2(dx, dy),
                            rad,
                            Color32::from_rgb(184, 207, 255),
                        );
                    }
                    for j in [-10., 10.] {
                        let o = r.center() + vec2(0., j);
                        let a = Rect::from_center_size(o, vec2(44., 16.));
                        p.rect_filled(a, 4, WHITE);
                        p.rect_stroke(a, 4, Stroke::new(1.7f32, BLUE), StrokeKind::Inside);
                        p.circle_filled(o - vec2(14., 0.), 2., TEAL);
                        p.line_segment(
                            [o + vec2(4., 0.), o + vec2(15., 0.)],
                            Stroke::new(1.6f32, BLUE),
                        );
                    }
                    ui.add_space(12.);
                }
                let empty = v.rows.is_empty();
                text(
                    ui,
                    if empty {
                        "添加云账号，一键导入服务器"
                    } else {
                        "没有符合条件的服务器"
                    },
                    19.,
                    INK,
                );
                ui.add_space(9.);
                if empty {
                    text(ui, "先使用云监控，需要时再接入探针。", 14., SUB);
                    ui.add_space(12.);
                    if primary(ui, "配置云账号") {
                        self.go(Page::Accounts)
                    }
                } else if ui.button("清除筛选").clicked() {
                    self.filter = 0;
                    self.empty_only = false;
                    self.search.clear();
                    self.vendor.clear();
                }
            });
        } else {
            ScrollArea::vertical()
                .id_salt((
                    "servers",
                    self.filter,
                    &self.vendor,
                    &self.search,
                    self.sort,
                    self.empty_only,
                ))
                .max_height(if rows.len() > capacity {
                    capacity as f32 * h
                } else {
                    height
                })
                .scroll_bar_visibility(if rows.len() > capacity {
                    scroll_area::ScrollBarVisibility::AlwaysVisible
                } else {
                    scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                })
                .min_scrolled_height(50.)
                .auto_shrink([false, false])
                .show_rows(ui, h, rows.len(), |ui, range| {
                    for i in range {
                        let r = rows[i];
                        let (rect, res) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        let p = ui.painter();
                        if res.hovered() {
                            p.rect_filled(rect.shrink2(vec2(1., 0.)), 0, TINT);
                        }
                        let pos = |j: usize| rect.left_center() + vec2(x[j] * w, 0.);
                        let g = r.layout(p, small);
                        let label = |j: usize, dx: f32, y: f32, text: &Arc<Galley>, c| {
                            let origin = pos(j) + vec2(dx, y - text.size().y / 2.);
                            let right = rect.left() + w * x.get(j + 1).copied().unwrap_or(1.)
                                - if j == 6 {
                                    if small { 14. } else { 28. }
                                } else {
                                    6.
                                };
                            if origin.x + text.size().x <= right {
                                p.galley(origin, text.clone(), c);
                            } else {
                                // Fit even long mixed-language instance names without cutting a glyph.
                                let mut job = (*text.job).clone();
                                job.wrap.max_width = (right - origin.x).max(1.);
                                job.wrap.max_rows = 1;
                                job.wrap.break_anywhere = true;
                                job.wrap.overflow_character = Some('…');
                                let fitted = p.fonts(|f| f.layout_job(job));
                                p.galley(origin, fitted, c);
                            }
                        };
                        let cfg = &r.e.config;
                        let dx = if small { 0. } else { 43. };
                        if !small {
                            os_icon(p, pos(0) + vec2(15., 0.), &cfg.os)
                        }
                        label(0, dx, -10., &g.name, INK);
                        label(0, dx, 11., &g.subtitle, SUB);
                        label(1, 0., -10., &g.product, INK);
                        let state_color = match r.status.as_str() {
                            "运行中" | "探针在线" => GREEN,
                            "同步异常" | "未上报" => RED,
                            "已关机" => AMBER,
                            _ => SUB,
                        };
                        p.circle_filled(pos(1) + vec2(3.5, 11.), 3., state_color);
                        label(1, 13., 11., &g.state, state_color);
                        for j in 0..3 {
                            let m = r.values[j];
                            let c = color(m);
                            let percent = m.filter(|m| !m.quantity);
                            label(
                                j + 2,
                                0.,
                                if percent.is_some() { -6. } else { 0. },
                                &g.labels[j],
                                if percent.is_some() { INK } else { c },
                            );
                            if let Some(m) = percent {
                                let width = ((x[j + 3] - x[j + 2]) * w * 0.74).min(82.);
                                let mut bar =
                                    Rect::from_min_size(pos(j + 2) + vec2(0., 9.), vec2(width, 4.));
                                p.rect_filled(bar, 2, Color32::from_rgb(230, 236, 246));
                                if m.value > 0. {
                                    bar.max.x =
                                        bar.left() + (width * m.value as f32 / 100.).max(2.);
                                    p.rect_filled(bar, 2, if m.cloud { BLUE } else { TEAL });
                                }
                            }
                        }
                        for j in 3..5 {
                            let y = if j == 3 { -10. } else { 11. };
                            let c = color(r.values[j]);
                            label(5, 0., y, &g.arrows[j - 3], c);
                            label(
                                5,
                                15.,
                                y,
                                &g.labels[j],
                                if r.values[j].is_some() { INK } else { SUB },
                            );
                        }
                        let (c, fill) = match r.days {
                            Some(d) if d <= 0 => (RED, Color32::from_rgb(255, 233, 232)),
                            Some(d) if d <= 30 => (AMBER, Color32::from_rgb(255, 242, 217)),
                            Some(_) => (GREEN, Color32::from_rgb(226, 247, 241)),
                            None => (SUB, FAINT),
                        };
                        let badge = g.badge.clone();
                        let bpos = pos(6) + vec2(0., if r.days.is_some() { -10. } else { 0. });
                        let pill = Rect::from_min_size(
                            bpos - vec2(0., 10.),
                            vec2(badge.size().x + 14., 20.),
                        );
                        p.rect_filled(pill, 5, fill);
                        p.galley(bpos + vec2(7., -badge.size().y / 2.), badge, c);
                        if r.days.is_some() {
                            label(6, 0., 12., &g.date, SUB);
                        }
                        if !small {
                            let a = rect.right_center() - vec2(22., 0.);
                            p.add(Shape::line(
                                vec![a - vec2(4., 5.), a, a + vec2(-4., 5.)],
                                Stroke::new(1.5_f32, if res.hovered() { BLUE } else { SUB }),
                            ));
                        }
                        p.line_segment(
                            [
                                rect.left_bottom() + vec2(16., -0.5),
                                rect.right_bottom() - vec2(16., 0.5),
                            ],
                            Stroke::new(1.0_f32, LINE),
                        );
                        if res
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_ui(|ui| {
                                ui.label(r.tooltip());
                            })
                            .clicked()
                        {
                            clicked = Some(r.e.clone());
                        }
                    }
                });
        }
        let foot = Rect::from_min_max(
            pos2(body.left() + 16., body.bottom() - 36.),
            body.right_bottom() - vec2(17., 1.),
        );
        let p = ui.painter();
        p.text(
            foot.left_center(),
            Align2::LEFT_CENTER,
            format!("显示 {} / {} 台", rows.len(), v.rows.len()),
            FontId::proportional(13.),
            SUB,
        );
        for (n, s, c) in [(0., "云端", BLUE), (1., "探针", GREEN)] {
            let o = foot.left_center() + vec2(126. + 68. * n, 0.);
            p.circle_filled(o, 3.5, c);
            p.text(
                o + vec2(10., 0.),
                Align2::LEFT_CENTER,
                s,
                FontId::proportional(13.),
                SUB,
            );
        }
        p.text(
            foot.right_center(),
            Align2::RIGHT_CENTER,
            if small {
                "点击行查看详情"
            } else {
                "悬停查看来源与采样时间   ·   点击行查看详情"
            },
            FontId::proportional(13.),
            SUB,
        );
        if let Some(row) = clicked {
            self.edit = row;
            self.go(Page::Edit)
        }
    }
}
