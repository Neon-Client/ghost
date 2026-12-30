use crate::{
    config,
    feature::{Entry, Listed},
    menu::{
        CaptureTarget,
        context::{
            GuiContext, PopupId, Row, TooltipRequest, fuzzy_match, hovering, split_lines,
            truncate_text,
        },
        property::PropertyItem,
        start_capture, style,
    },
    ui::{
        animation::{self, Animator, Ease},
        canvas::{Align, Canvas, Fill, Text},
        color::{Rgba, rgba},
        font::FontFace,
        icons,
        input::{Button, KeyEvent, MouseEvent, MouseState},
    },
};

struct GroupState {
    name: &'static str,
    items: Vec<PropertyItem>,
    expand: Animator,
    vis: Animator,
    hover: Animator,
    expanded: bool,
    auto_expanded: bool,
    search_matched: bool,
    hovered: bool,
    content_height: f32,
}

pub struct FeatureItem {
    pub entry_index: usize,
    category_index: usize,
    feature_index: usize,
    ungrouped: Vec<PropertyItem>,
    groups: Vec<GroupState>,
    expanded: bool,
    hovered: bool,
    hover_anim: Animator,
    enabled_anim: Animator,
    hover_start: Option<u64>,
    tooltip: Animator,
    search_matched: bool,
    auto_expanded: bool,
    search_anim: Animator,
    expand_anim: Animator,
    last_height: f32,
}

impl GroupState {
    fn is_open(&self) -> bool {
        self.expanded || self.auto_expanded
    }
}

impl FeatureItem {
    pub fn new(
        entry_index: usize,
        category_index: usize,
        feature_index: usize,
        entry: &Entry,
    ) -> Self {
        let feature = entry.lock();
        let listed = feature.settings();
        let mut ungrouped = Vec::new();
        let mut groups: Vec<GroupState> = Vec::new();

        for item in &listed {
            let prop = PropertyItem::from_setting(item.setting);

            if let Some(group_name) = item.group {
                if let Some(group) = groups.iter_mut().find(|group| group.name == group_name) {
                    group.items.push(prop);
                } else {
                    groups.push(GroupState {
                        name: group_name,
                        items: vec![prop],
                        expand: Animator::new(180.0, Ease::CubicOut),
                        vis: Animator::new(160.0, Ease::QuadOut),
                        hover: Animator::new(100.0, Ease::QuadOut),
                        expanded: false,
                        auto_expanded: false,
                        search_matched: true,
                        hovered: false,
                        content_height: 0.0,
                    });
                }
            } else {
                ungrouped.push(prop);
            }
        }

        ungrouped.sort_by_key(PropertyItem::sort_order);

        for group in &mut groups {
            group.items.sort_by_key(PropertyItem::sort_order);
        }

        Self {
            entry_index,
            category_index,
            feature_index,
            ungrouped,
            groups,
            expanded: false,
            hovered: false,
            hover_anim: Animator::new(110.0, Ease::QuadOut),
            enabled_anim: Animator::new(140.0, Ease::QuadOut).with_value(if entry.is_enabled() {
                1.0
            } else {
                0.0
            }),
            hover_start: None,
            tooltip: Animator::new(180.0, Ease::CircOut),
            search_matched: true,
            auto_expanded: false,
            search_anim: Animator::new(200.0, Ease::CircOut).with_value(1.0),
            expand_anim: Animator::new(220.0, Ease::CubicOut),
            last_height: 18.5,
        }
    }

    pub fn last_height(&self) -> f32 {
        self.last_height
    }

    pub fn is_focused(&self) -> bool {
        self.ungrouped.iter().any(PropertyItem::is_focused)
            || self
                .groups
                .iter()
                .any(|group| group.items.iter().any(PropertyItem::is_focused))
    }

    pub fn can_skip_offscreen(&self) -> bool {
        !self.is_open()
            && self.expand_anim.is_done()
            && self.expand_anim.target_value() == 0.0
            && self.search_anim.is_done()
            && self.search_anim.target_value() == if self.search_matched { 1.0 } else { 0.0 }
            && self.tooltip.is_done()
            && self.tooltip.target_value() == 0.0
    }

    pub fn appeared(&mut self, entry: &Entry) {
        let feature = entry.lock();
        let listed = feature.settings();

        for item in &mut self.ungrouped {
            if let Some(setting) = find_setting(&listed, None, item.name) {
                item.appeared(setting.setting);
            }
        }

        for group in &mut self.groups {
            for item in &mut group.items {
                if let Some(setting) = find_setting(&listed, Some(group.name), item.name) {
                    item.appeared(setting.setting);
                }
            }
        }
    }

    pub fn apply_search(&mut self, query: &str, entry: &Entry) {
        let lower = query.trim().to_lowercase();

        if lower.is_empty() {
            self.search_matched = true;
            self.auto_expanded = false;

            for item in &mut self.ungrouped {
                item.search_hidden = false;
            }

            for group in &mut self.groups {
                group.search_matched = true;
                group.auto_expanded = false;

                for item in &mut group.items {
                    item.search_hidden = false;
                }
            }

            return;
        }

        let name_match = fuzzy_match(&lower, entry.metadata().name);

        if lower.len() < 3 {
            self.search_matched = name_match;
            self.auto_expanded = false;

            for item in &mut self.ungrouped {
                item.search_hidden = false;
            }

            for group in &mut self.groups {
                group.search_matched = true;
                group.auto_expanded = false;

                for item in &mut group.items {
                    item.search_hidden = false;
                }
            }

            return;
        }

        let feature = entry.lock();
        let listed = feature.settings();
        let mut prop_match = false;

        for item in &mut self.ungrouped {
            let visible = find_setting(&listed, None, item.name).is_some_and(|s| s.visible);
            let matched = name_match || (visible && item.name.to_lowercase().contains(&lower));

            item.search_hidden = !matched;
            prop_match |= !name_match && matched;
        }

        for group in &mut self.groups {
            let group_name_match = group.name.to_lowercase().contains(&lower);
            let group_match = name_match || group_name_match;
            let mut child_match = false;

            for item in &mut group.items {
                let visible =
                    find_setting(&listed, Some(group.name), item.name).is_some_and(|s| s.visible);
                let matched = group_match || (visible && item.name.to_lowercase().contains(&lower));

                item.search_hidden = !matched;
                child_match |= !group_match && matched;
            }

            group.search_matched = group_match || child_match;
            group.auto_expanded = !name_match && (group_name_match || child_match);
            prop_match |= !name_match && (group_match || child_match);
        }

        self.search_matched = name_match || prop_match;
        self.auto_expanded = !name_match && prop_match;
    }

    pub fn render(
        &mut self,
        canvas: &mut Canvas,
        ctx: &mut GuiContext,
        entry: &Entry,
        row: Row,
        row_height: f32,
        within_bounds: bool,
    ) -> f32 {
        let Row {
            mouse,
            alpha,
            x,
            y,
            width,
            ..
        } = row;
        let search_anim = self.search_anim.set(self.search_matched).update().get();

        if search_anim <= 0.0 {
            self.last_height = 0.0;

            return 0.0;
        }

        const ROW_INSET: f32 = 3.5;

        let total_alpha = alpha * search_anim;
        let card_x = x + ROW_INSET;
        let card_w = width - ROW_INSET * 2.0;
        let card_h = row_height * search_anim;

        self.hovered = within_bounds
            && !ctx.is_popup_blocking(mouse[0], mouse[1])
            && hovering(mouse[0], mouse[1], card_x, y, card_w, card_h);

        if self.hovered {
            let now = animation::millis();

            match self.hover_start {
                None => self.hover_start = Some(now),

                Some(start) if now.saturating_sub(start) > 500 => {
                    self.tooltip.set(true);
                }

                _ => {}
            }
        } else {
            self.hover_start = None;
            self.tooltip.set(false);
        }

        let tooltip_anim = self.tooltip.update().get();

        if tooltip_anim > 0.0 {
            let desc = entry.metadata().description;

            if !desc.is_empty() {
                ctx.request_tooltip(TooltipRequest {
                    lines: split_lines(desc, 34),
                    anchor_x: mouse[0] + 10.0,
                    anchor_y: mouse[1] + 10.0,
                    centered: false,
                    above: false,
                    alpha: tooltip_anim,
                });
            }
        }

        let feature = entry.lock();
        let listed = feature.settings();
        let has_children = listed.iter().any(|setting| setting.visible);

        if !has_children {
            self.expanded = false;
            self.auto_expanded = false;
        }

        let hover_t = self.hover_anim.set(self.hovered).update().get();
        let enabled = entry.is_enabled();
        let enabled_t = self.enabled_anim.set(enabled).update().get();
        let expand_anim = self.expand_anim.set(self.is_open()).update().get();
        let accent = ctx.accent;

        let collapsed_bg = rgba(
            255,
            255,
            255,
            style::scale_alpha(18.0 * hover_t, total_alpha),
        );
        let expanded_bg = style::surface_elevated(total_alpha * 0.72)
            .mix(style::surface_hover(total_alpha * 0.88), hover_t);

        let base_bg = collapsed_bg.mix(expanded_bg, expand_anim);
        let active_bg = accent.with_alpha(style::scale_alpha(44.0 + 16.0 * hover_t, total_alpha));

        let row_bg = base_bg.mix(active_bg, enabled_t);
        let top_r = style::CONTROL_RADIUS;
        let bottom_r = style::CONTROL_RADIUS * (1.0 - expand_anim);

        canvas.fill(
            Fill::rect(card_x, y, card_w, card_h)
                .radii(top_r, top_r, bottom_r, bottom_r)
                .color(row_bg),
        );

        let mut right_edge = card_x + card_w - 4.5;

        if has_children {
            let pivot_x = right_edge - 3.5;
            let pivot_y = y + card_h * 0.5;

            canvas.text(
                Text::icon(
                    icons::CHEVRON_DOWN,
                    pivot_x - 3.25,
                    y + 5.0 * search_anim,
                    6.75 * search_anim,
                )
                .color(style::text_muted(total_alpha).mix(
                    accent.with_alpha(style::scale_alpha(255.0, total_alpha)),
                    expand_anim * 0.85,
                ))
                .rotate((180.0 * expand_anim).to_radians(), pivot_x, pivot_y),
            );

            right_edge -= 10.0;
        }

        if let Some(bind) = entry.bind() {
            let bind_label = bind.label();
            let bw = (canvas.text_width(bind_label, FontFace::Medium, 5.75) + 6.0).min(28.0);
            let bh = 9.0 * search_anim;
            let bx = right_edge - bw;
            let by = y + (card_h - bh) * 0.5;

            canvas.fill(
                Fill::rect(bx, by, bw, bh)
                    .radius(2.5)
                    .color(style::surface_elevated(total_alpha * 0.85)),
            );

            let truncated_bind =
                truncate_text(canvas, bind_label, FontFace::Medium, 5.75, bw - 4.0);

            canvas.text(
                Text::new(
                    &truncated_bind,
                    bx + bw * 0.5,
                    by + 1.75 * search_anim,
                    5.75 * search_anim,
                )
                .face(FontFace::Medium)
                .align(Align::Center)
                .color(style::text_muted(total_alpha)),
            );

            right_edge = bx - 3.5;
        }

        let text_x = card_x + 5.5;
        let text_max_w = (right_edge - text_x).max(0.0);
        let text_color = style::text_secondary(total_alpha).mix(
            style::text_primary(total_alpha),
            enabled_t.max(hover_t * 0.65),
        );
        let name = truncate_text(
            canvas,
            entry.metadata().name,
            if enabled {
                FontFace::Semibold
            } else {
                FontFace::Medium
            },
            7.5 * search_anim,
            text_max_w,
        );

        canvas.text(
            Text::new(&name, text_x, y + 5.75 * search_anim, 7.5 * search_anim)
                .face(if enabled {
                    FontFace::Semibold
                } else {
                    FontFace::Medium
                })
                .color(text_color),
        );

        const ROW_GAP: f32 = 1.5;

        if !has_children || expand_anim <= 0.001 {
            self.last_height = (row_height + ROW_GAP) * search_anim;

            return self.last_height;
        }

        let mut props_height = 0.0f32;
        let mut visible_count = 0usize;

        const PROP_GAP: f32 = 1.5;

        for item in &mut self.ungrouped {
            let visible = !item.search_hidden
                && find_setting(&listed, None, item.name).is_some_and(|s| s.visible);
            let vis = item.vis.set(visible).update().get();

            if vis > 0.0 {
                if visible_count > 0 {
                    props_height += PROP_GAP * vis;
                }

                props_height += item.height() * vis;
                visible_count += 1;
            }
        }

        const GROUP_HEADER_HEIGHT: f32 = 14.5;

        for group in &mut self.groups {
            let any_visible = group.items.iter().any(|item| {
                !item.search_hidden
                    && find_setting(&listed, Some(group.name), item.name).is_some_and(|s| s.visible)
            });
            let vis = group
                .vis
                .set(group.search_matched && any_visible)
                .update()
                .get();

            if vis > 0.0 {
                if visible_count > 0 {
                    props_height += PROP_GAP * vis;
                }

                let mut cat_h = GROUP_HEADER_HEIGHT;
                let cat_exp = group.expand.set(group.is_open()).update().get();

                if cat_exp > 0.0 {
                    let mut child_count = 0usize;

                    for item in &mut group.items {
                        let visible = !item.search_hidden
                            && find_setting(&listed, Some(group.name), item.name)
                                .is_some_and(|s| s.visible);
                        let child_vis = item.vis.set(visible).update().get();

                        if child_vis > 0.0 {
                            if child_count > 0 {
                                cat_h += PROP_GAP * child_vis * cat_exp;
                            }

                            cat_h += item.height() * child_vis * cat_exp;
                            child_count += 1;
                        }
                    }

                    if child_count > 0 {
                        cat_h += 4.0 * cat_exp;
                    }
                }

                group.content_height = cat_h - GROUP_HEADER_HEIGHT;
                props_height += cat_h * vis;
                visible_count += 1;
            }
        }

        const DRAWER_PAD_Y: f32 = 3.5;

        let drawer_full_h = if props_height > 0.0 {
            props_height + DRAWER_PAD_Y * 2.0
        } else {
            0.0
        };
        let drawer_h = drawer_full_h * expand_anim * search_anim;
        let drawer_y = y + card_h;

        if drawer_h > 0.5 {
            canvas.scissor(card_x, drawer_y, card_w, drawer_h, |canvas| {
                canvas.fill(
                    Fill::rect(card_x, drawer_y, card_w, drawer_h)
                        .radii(0.0, 0.0, style::CONTROL_RADIUS, style::CONTROL_RADIUS)
                        .color(style::drawer_bg(total_alpha * expand_anim)),
                );
                canvas.fill(
                    Fill::rect(card_x, drawer_y, card_w, 0.5)
                        .color(style::divider(total_alpha * expand_anim)),
                );

                const DRAWER_PAD_X: f32 = 5.0;

                let inner_x = card_x + DRAWER_PAD_X;
                let inner_w = card_w - DRAWER_PAD_X * 2.0;
                let mut cursor_y = drawer_y + DRAWER_PAD_Y * expand_anim * search_anim;
                let mut rendered_any = false;

                for index in 0..self.ungrouped.len() {
                    let vis = self.ungrouped[index].vis.get();

                    if vis <= 0.0 {
                        continue;
                    }

                    if rendered_any {
                        cursor_y += PROP_GAP * vis * expand_anim * search_anim;
                    }

                    let calc_h = self.ungrouped[index].height();

                    if let Some(setting) = find_setting(&listed, None, self.ungrouped[index].name) {
                        let id = PopupId::Property {
                            category: self.category_index,
                            feature: self.feature_index,
                            group: None,
                            property: index,
                        };

                        self.ungrouped[index].render(
                            canvas,
                            ctx,
                            id,
                            setting.setting,
                            Row {
                                mouse,
                                alpha: total_alpha * expand_anim * vis,
                                x: inner_x,
                                y: cursor_y,
                                width: inner_w,
                                label_reserve: 0.0,
                            },
                        );
                    }

                    cursor_y += calc_h * vis * expand_anim * search_anim;
                    rendered_any = true;
                }

                for (group_index, group) in self.groups.iter_mut().enumerate() {
                    let cat_vis = group.vis.get();

                    if cat_vis <= 0.0 {
                        group.hovered = false;
                        group.hover.set(false).update();

                        continue;
                    }

                    if rendered_any {
                        cursor_y += PROP_GAP * cat_vis * expand_anim * search_anim;
                    }

                    let cat_alpha = total_alpha * expand_anim * cat_vis;
                    let header_h = GROUP_HEADER_HEIGHT * expand_anim * cat_vis * search_anim;

                    group.hovered = within_bounds
                        && !ctx.is_popup_blocking(mouse[0], mouse[1])
                        && hovering(mouse[0], mouse[1], inner_x, cursor_y, inner_w, header_h);

                    let g_hover = group.hover.set(group.hovered).update().get();
                    let cat_exp = group.expand.get();

                    canvas.fill(
                        Fill::rect(inner_x, cursor_y, inner_w, header_h)
                            .radius(style::PILL_RADIUS)
                            .color(
                                style::surface_elevated(cat_alpha * 0.65)
                                    .mix(style::surface_hover(cat_alpha * 0.9), g_hover),
                            ),
                    );

                    canvas.text(
                        Text::new(
                            group.name,
                            inner_x + 4.5,
                            cursor_y + 4.75 * search_anim,
                            6.75 * search_anim,
                        )
                        .face(FontFace::Semibold)
                        .color(style::text_primary(cat_alpha * (0.85 + 0.15 * g_hover))),
                    );

                    let arrow_cx = inner_x + inner_w - 7.0;
                    let arrow_cy = cursor_y + header_h * 0.5;

                    canvas.text(
                        Text::icon(
                            icons::CHEVRON_RIGHT,
                            arrow_cx - 3.0,
                            cursor_y + 3.75 * search_anim,
                            6.5 * search_anim,
                        )
                        .color(style::text_muted(cat_alpha).mix(
                            accent.with_alpha(style::scale_alpha(255.0, cat_alpha)),
                            cat_exp * 0.8,
                        ))
                        .rotate(
                            (90.0 * cat_exp).to_radians(),
                            arrow_cx,
                            arrow_cy,
                        ),
                    );

                    cursor_y += header_h;

                    let content_h = group.content_height * expand_anim * cat_vis * search_anim;

                    if content_h > 1.0 && cat_exp > 0.001 {
                        canvas.fill(
                            Fill::rect(
                                inner_x + 2.0,
                                cursor_y + 2.0,
                                1.25,
                                (content_h - 4.0).max(0.0),
                            )
                            .radius(0.75)
                            .color(
                                accent.with_alpha(style::scale_alpha(150.0 * cat_exp, cat_alpha)),
                            ),
                        );

                        let mut child_y = cursor_y + 2.0 * cat_exp * expand_anim * search_anim;
                        let mut first_child = true;

                        for child_index in 0..group.items.len() {
                            let child_vis = group.items[child_index].vis.get();

                            if child_vis <= 0.0 {
                                continue;
                            }

                            if !first_child {
                                child_y +=
                                    PROP_GAP * child_vis * cat_exp * expand_anim * search_anim;
                            }

                            let calc_h = group.items[child_index].height();
                            let child_alpha = cat_alpha * cat_exp * child_vis;

                            if let Some(setting) = find_setting(
                                &listed,
                                Some(group.name),
                                group.items[child_index].name,
                            ) {
                                let id = PopupId::Property {
                                    category: self.category_index,
                                    feature: self.feature_index,
                                    group: Some(group_index),
                                    property: child_index,
                                };

                                group.items[child_index].render(
                                    canvas,
                                    ctx,
                                    id,
                                    setting.setting,
                                    Row {
                                        mouse,
                                        alpha: child_alpha,
                                        x: inner_x + 6.0,
                                        y: child_y,
                                        width: inner_w - 6.0,
                                        label_reserve: 0.0,
                                    },
                                );
                            }

                            child_y += calc_h * child_vis * cat_exp * expand_anim * search_anim;
                            first_child = false;
                        }

                        cursor_y += content_h;
                    }

                    rendered_any = true;
                }
            });
        }

        self.last_height = (row_height + ROW_GAP) * search_anim
            + if drawer_full_h > 0.0 {
                (drawer_full_h + 2.5) * expand_anim * search_anim
            } else {
                0.0
            };
        self.last_height
    }

    pub fn on_mouse(&mut self, event: &MouseEvent, ctx: &mut GuiContext, entry: &Entry) -> bool {
        if self.search_anim.get() < 0.5 {
            return false;
        }

        if event.state == MouseState::Click && self.hovered {
            match event.button {
                Some(Button::Left) => {
                    entry.set_enabled(!entry.is_enabled());
                    config::save();
                }

                Some(Button::Right)
                    if entry
                        .lock()
                        .settings()
                        .iter()
                        .any(|setting| setting.visible) =>
                {
                    self.expanded = !self.is_open();
                    self.auto_expanded = false;
                }

                Some(Button::Middle) => {
                    start_capture(CaptureTarget::Bind(entry.metadata().name));
                }

                _ => {}
            }

            return true;
        }

        if !self.is_open() {
            return false;
        }

        let feature = entry.lock();
        let listed = feature.settings();

        for (index, item) in self.ungrouped.iter_mut().enumerate() {
            if item.vis.get() <= 0.0 {
                continue;
            }

            if let Some(setting) = find_setting(&listed, None, item.name) {
                let id = PopupId::Property {
                    category: self.category_index,
                    feature: self.feature_index,
                    group: None,
                    property: index,
                };

                if item.on_mouse(event, ctx, id, setting.setting) {
                    return true;
                }
            }
        }

        for (group_index, group) in self.groups.iter_mut().enumerate() {
            if group.vis.get() <= 0.0 {
                continue;
            }

            if (event.clicked(Button::Left) || event.clicked(Button::Right)) && group.hovered {
                group.expanded = !group.is_open();
                group.auto_expanded = false;

                return true;
            }

            if !group.is_open() {
                continue;
            }

            for (child_index, item) in group.items.iter_mut().enumerate() {
                if item.vis.get() <= 0.0 {
                    continue;
                }

                if let Some(setting) = find_setting(&listed, Some(group.name), item.name) {
                    let id = PopupId::Property {
                        category: self.category_index,
                        feature: self.feature_index,
                        group: Some(group_index),
                        property: child_index,
                    };

                    if item.on_mouse(event, ctx, id, setting.setting) {
                        return true;
                    }
                }
            }
        }

        false
    }

    pub fn on_stateless_mouse(&mut self, event: &MouseEvent) {
        if self.search_anim.get() < 0.5 || !self.is_open() {
            return;
        }

        for item in &mut self.ungrouped {
            item.on_stateless_mouse(event);
        }

        for group in &mut self.groups {
            for item in &mut group.items {
                item.on_stateless_mouse(event);
            }
        }
    }

    pub fn on_key(&mut self, event: &KeyEvent, entry: &Entry) {
        if self.search_anim.get() < 0.5 {
            return;
        }

        let feature = entry.lock();
        let listed = feature.settings();

        for item in &mut self.ungrouped {
            if let Some(setting) = find_setting(&listed, None, item.name) {
                item.on_key(event, setting.setting);
            }
        }

        for group in &mut self.groups {
            for item in &mut group.items {
                if let Some(setting) = find_setting(&listed, Some(group.name), item.name) {
                    item.on_key(event, setting.setting);
                }
            }
        }
    }

    pub fn on_popup_mouse(
        &mut self,
        id: PopupId,
        event: &MouseEvent,
        ctx: &mut GuiContext,
        entry: &Entry,
    ) -> bool {
        let PopupId::Property {
            group, property, ..
        } = id
        else {
            return false;
        };
        let feature = entry.lock();
        let listed = feature.settings();

        match group {
            None => self.ungrouped.get_mut(property).is_some_and(|item| {
                find_setting(&listed, None, item.name)
                    .is_some_and(|s| item.on_popup_mouse(event, ctx, s.setting))
            }),
            Some(group_index) => self.groups.get_mut(group_index).is_some_and(|group| {
                let name = group.name;

                group.items.get_mut(property).is_some_and(|item| {
                    find_setting(&listed, Some(name), item.name)
                        .is_some_and(|s| item.on_popup_mouse(event, ctx, s.setting))
                })
            }),
        }
    }

    pub fn on_popup_key(&mut self, id: PopupId, event: &KeyEvent, entry: &Entry) -> bool {
        let PopupId::Property {
            group, property, ..
        } = id
        else {
            return false;
        };
        let feature = entry.lock();
        let listed = feature.settings();

        match group {
            None => self.ungrouped.get_mut(property).is_some_and(|item| {
                find_setting(&listed, None, item.name)
                    .is_some_and(|s| item.on_popup_key(event, s.setting))
            }),
            Some(group_index) => self.groups.get_mut(group_index).is_some_and(|group| {
                let name = group.name;

                group.items.get_mut(property).is_some_and(|item| {
                    find_setting(&listed, Some(name), item.name)
                        .is_some_and(|s| item.on_popup_key(event, s.setting))
                })
            }),
        }
    }

    pub fn close_popups(&mut self) {
        for item in &mut self.ungrouped {
            item.close_popup();
        }

        for group in &mut self.groups {
            for item in &mut group.items {
                item.close_popup();
            }
        }
    }

    fn is_open(&self) -> bool {
        self.expanded || self.auto_expanded
    }
}

fn find_setting<'a>(
    listed: &'a [Listed<'a>],
    group: Option<&'static str>,
    name: &'static str,
) -> Option<&'a Listed<'a>> {
    listed
        .iter()
        .find(|item| item.group == group && item.setting.name() == name)
}
