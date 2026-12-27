use super::*;

impl Dictionary {
    pub(super) fn modal(&mut self, app: &mut App, ctx: &egui::Context) {
        let Some(sheet) = self.sheet.take() else {
            return;
        };
        let mut close = false;
        let title = match &sheet {
            Sheet::Add => "添加词条".into(),
            Sheet::Edit(_) => "编辑词条".into(),
            Sheet::Correct(_) => "修改后添加".into(),
            Sheet::Merge(_) => "并入已有词条".into(),
            Sheet::Move(s) => format!("移动 {} 个词条", s.len()),
            Sheet::Delete(s) => format!("删除 {} 个词条？", s.len()),
            Sheet::Accept(s) => format!("采纳 {} 个候选词？", s.len()),
            Sheet::Ignore(s) => format!("忽略全部 {} 个候选词？", s.len()),
            Sheet::EffectiveTerms => "生效词表".into(),
            Sheet::Projects => "全部词典".into(),
            Sheet::NewProject => "新建项目".into(),
            Sheet::Voice(_) if self.draft.editing_storage => "录音上传设置".into(),
            Sheet::Voice(v) => v.title().to_string(),
        };
        let modal = egui::Modal::new(Id::new("dict-sheet"))
            .frame(card().shadow(egui::epaint::Shadow {
                offset: [0, 9],
                blur: 38,
                spread: 1,
                color: Color32::from_black_alpha(26),
            }))
            .backdrop_color(Color32::from_rgba_unmultiplied(24, 36, 58, 46))
            .show(ctx, |ui| {
                ui.set_width(436.);
                ui.spacing_mut().item_spacing.y = 12.;
                ui.horizontal(|ui| {
                    ui.label(label(&title, 19., true, INK));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(28., 28.), egui::Sense::hover());
                        if self.draft.extracting.is_none()
                            && tool(ui, r, "close-sheet", "xmark", "关闭", MUTED)
                        {
                            close = true;
                        }
                    });
                });
                match self.sheet_body(app, ui, &sheet) {
                    Ok(done) => close |= done,
                    Err(e) => self.draft.error = e.to_string(),
                }
                if !self.draft.error.is_empty() {
                    ui.add(egui::Label::new(label(&self.draft.error, 13., false, RED)).wrap());
                }
            });
        if (close || modal.should_close()) && self.draft.extracting.is_none() {
            self.draft = Draft::default();
        } else {
            self.sheet = Some(sheet);
        }
    }
    fn sheet_body(&mut self, app: &mut App, ui: &mut Ui, sheet: &Sheet) -> Result<bool> {
        let mut enter = false;
        let mut enabled = true;
        let mut again = false;
        let submit;
        let mut cancel = "取消";
        let mut incoming = Vec::new();
        let index = self.index.clone();
        let rows = index
            .rows
            .get(&self.scope)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let d = &mut self.draft;
        match sheet {
            Sheet::Voice(op) => return self.voice_sheet(app, ui, op),
            Sheet::Add | Sheet::Edit(_) | Sheet::Correct(_) => {
                let (scope, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 22.), egui::Sense::hover());
                icon(
                    ui,
                    scope.left_center() + vec2(8., 0.),
                    if self.scope.is_empty() {
                        "globe"
                    } else {
                        "folder"
                    },
                    14.,
                    ACCENT,
                );
                clipped(
                    ui,
                    box_at(scope.left() + 22., scope.top(), scope.width() - 24., 22.),
                    scope_name(&self.scope),
                    13.,
                    true,
                    ACCENT,
                );
                if matches!(sheet, Sheet::Add) {
                    let (r, _) = ui
                        .allocate_exact_size(vec2(ui.available_width(), 34.), egui::Sense::hover());
                    let old = d.batch;
                    segments(
                        ui,
                        r,
                        "entry-style",
                        &["单个添加", "批量添加"],
                        &mut d.batch,
                    );
                    if d.batch != old {
                        d.error.clear();
                        d.focus = true;
                        if d.batch == 1 && d.pasted == self.query.trim() {
                            d.pasted = Entry::new(&d.name, &d.aliases).line();
                        }
                    }
                }
                if let Sheet::Correct(s) = sheet {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(label("识别写法", 13., false, MUTED));
                        for form in std::iter::once(&s.text)
                            .chain(s.forms.iter().filter(|v| *v != &s.text))
                            .take(5)
                        {
                            let short = form.chars().take(16).collect::<String>();
                            if ui
                                .selectable_label(d.name == *form, short)
                                .on_hover_text(form)
                                .clicked()
                            {
                                d.name = form.clone();
                                d.error.clear();
                            }
                        }
                    });
                }
                if d.batch == 1 {
                    let edit = egui::ScrollArea::vertical()
                        .max_height(175.)
                        .id_salt("paste")
                        .show(ui, |ui| {
                            ui.add(
                                TextEdit::multiline(&mut d.pasted)
                                    .id(Id::new("batch-words"))
                                    .margin(11.)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(8)
                                    .hint_text(
                                        "每行一个词条，例如\n产品体验=产品试用\n林夏=小夏、林老师",
                                    ),
                            )
                        })
                        .inner;
                    if d.focus {
                        edit.request_focus();
                        d.focus = false;
                    }
                    if edit.changed() {
                        d.error.clear();
                    }
                    submit = "批量添加";
                    match vocab::batch(&d.pasted) {
                        Ok(batch) => {
                            incoming = batch;
                            let mut preview = rows.to_vec();
                            match vocab::add(&mut preview, incoming.clone(), true) {
                                Ok(count) => {
                                    enabled = count > 0;
                                    ui.label(label(
                                        &format!(
                                            "将添加 {count} 个词条，跳过 {} 个重复项",
                                            incoming.len() - count
                                        ),
                                        13.,
                                        false,
                                        MUTED,
                                    ));
                                }
                                Err(e) => {
                                    enabled = false;
                                    d.error = e.to_string();
                                }
                            }
                        }
                        Err(e) => {
                            enabled = false;
                            d.error = e.to_string();
                        }
                    }
                } else {
                    ui.label(label("标准写法", 14., true, INK));
                    let name = edit(ui, &mut d.name, "词条名称，例如林夏", "word-name");
                    if d.focus {
                        name.request_focus();
                        d.focus = false;
                    }
                    ui.label(label("别名", 14., true, INK));
                    let aliases = edit(ui, &mut d.aliases, "可选，用顿号或逗号隔开", "aliases");
                    if name.changed() || aliases.changed() {
                        d.error.clear();
                        d.last_added.clear();
                    }
                    enter = submitted(ui, &name) || submitted(ui, &aliases);
                    enabled = !d.name.trim().is_empty();
                    submit = if matches!(sheet, Sheet::Edit(_)) {
                        "保存"
                    } else if matches!(sheet, Sheet::Correct(_))
                        && rows
                            .iter()
                            .any(|e| e.forms().any(|f| f.eq_ignore_ascii_case(d.name.trim())))
                    {
                        "确认已收录"
                    } else {
                        "添加"
                    };
                    incoming.push(Entry::new(&d.name, &d.aliases));
                    if !d.last_added.is_empty() {
                        ui.label(label(
                            &format!("已添加「{}」", d.last_added),
                            13.,
                            false,
                            ACCENT,
                        ));
                    } else if !matches!(sheet, Sheet::Correct(_)) {
                        ui.label(label(
                            "纪要使用标准写法，转写同时识别别名。",
                            13.,
                            false,
                            MUTED,
                        ));
                    }
                }
            }
            Sheet::NewProject => {
                let response = edit(ui, &mut d.name, "项目名称", "new-project");
                if d.focus {
                    response.request_focus();
                    d.focus = false;
                }
                if response.changed() {
                    d.error.clear();
                }
                enter = submitted(ui, &response);
                enabled = !d.name.trim().is_empty();
                submit = "创建项目";
            }
            Sheet::Delete(v) => {
                let names = v
                    .iter()
                    .filter_map(|i| rows.get(*i))
                    .map(|e| e.name.clone())
                    .collect::<Vec<_>>()
                    .join("、");
                ui.add(
                    egui::Label::new(label(
                        &format!("将从「{}」移除以下词条和别名", scope_name(&self.scope)),
                        14.,
                        false,
                        MUTED,
                    ))
                    .wrap(),
                );
                ui.add(egui::Label::new(label(&names, 14., true, INK)).truncate())
                    .on_hover_text(names);
                submit = "删除";
            }
            Sheet::Accept(items) | Sheet::Ignore(items) => {
                ui.add(
                    egui::Label::new(label(
                        &items
                            .iter()
                            .map(|s| s.text.as_str())
                            .collect::<Vec<_>>()
                            .join("、"),
                        14.,
                        true,
                        INK,
                    ))
                    .truncate(),
                );
                if matches!(sheet, Sheet::Ignore(_)) {
                    ui.label(label("可以从「已忽略」中恢复。", 13., false, MUTED));
                    submit = "全部忽略";
                } else {
                    submit = "采纳所选";
                }
            }
            Sheet::Projects | Sheet::EffectiveTerms | Sheet::Move(_) | Sheet::Merge(_) => {
                let scope = scope_name(&self.scope);
                let preview = matches!(sheet, Sheet::EffectiveTerms);
                let merge = matches!(sheet, Sheet::Merge(_));
                if let Sheet::Merge(s) = sheet {
                    ui.add(
                        egui::Label::new(label(
                            &format!("把「{}」收为下列词条的别名", s.text),
                            13.,
                            false,
                            MUTED,
                        ))
                        .truncate(),
                    );
                } else if preview {
                    ui.add(
                        egui::Label::new(label(
                            &format!(
                                "{}   ·   {} 个词条、{} 个别名",
                                scope,
                                index.vocabulary.rows.len(),
                                index.vocabulary.alias_count
                            ),
                            13.5,
                            true,
                            ACCENT,
                        ))
                        .truncate(),
                    );
                    if index.vocabulary.omitted > 0 {
                        ui.label(format!("另有 {} 个词超出上限", index.vocabulary.omitted));
                    }
                }
                let response = edit(
                    ui,
                    &mut d.name,
                    if preview || merge {
                        "搜索词条或别名"
                    } else {
                        "搜索项目"
                    },
                    "dict-filter",
                );
                if d.focus {
                    response.request_focus();
                    d.focus = false;
                }
                if response.changed() {
                    d.error.clear();
                    d.selected = None;
                }
                let query = d.name.trim().to_lowercase();
                let mut choices = Vec::new();
                if preview {
                    for row in &index.vocabulary.rows {
                        let entry = &row.entry;
                        if !entry.matches(&query) {
                            continue;
                        }
                        let area = if row.project { "项目" } else { "通用" };
                        let detail = if entry.aliases.is_empty() {
                            area.into()
                        } else {
                            format!("{area}  ·  别名 {}", entry.aliases.join("、"))
                        };
                        choices.push((entry.name.clone(), detail));
                    }
                } else if merge {
                    for e in rows.iter().filter(|v| v.matches(&query)) {
                        choices.push((e.name.clone(), e.aliases.join("、")));
                    }
                } else {
                    for p in std::iter::once(String::new()).chain(app.projects()) {
                        if !scope_name(&p).to_lowercase().contains(&query) {
                            continue;
                        }
                        let info = if p == self.scope {
                            "当前".into()
                        } else {
                            format!("{} 个词条", index.rows.get(&p).map_or(0, Vec::len))
                        };
                        choices.push((p, info));
                    }
                }
                let browse = matches!(sheet, Sheet::Projects);
                let mut change = None;
                ui.spacing_mut().item_spacing.y = 0.;
                egui::ScrollArea::vertical()
                    .id_salt(("choices", preview, merge, &query))
                    .auto_shrink([false, false])
                    .max_height(249.)
                    .show_rows(ui, 41., choices.len(), |ui, range| {
                        if choices.is_empty() {
                            ui.label(if preview && query.is_empty() {
                                "还没有生效的词条"
                            } else {
                                "没有找到匹配项"
                            });
                        }
                        for i in range {
                            let (key, info) = &choices[i];
                            let (r, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 41.),
                                egui::Sense::hover(),
                            );
                            let active = if browse {
                                key == &self.scope
                            } else {
                                d.selected.as_ref() == Some(key)
                            };
                            let selectable = !preview && (browse || merge || key != &self.scope);
                            if active || (selectable && ui.rect_contains_pointer(r)) {
                                tile(ui, r.shrink(1.), 8, PALE, CLEAR);
                            }
                            clipped(
                                ui,
                                box_at(r.left() + 11., r.top(), r.width() * 0.51 - 12., 41.),
                                scope_name(key),
                                13.5,
                                true,
                                if active { ACCENT } else { INK },
                            );
                            clipped(
                                ui,
                                box_at(
                                    r.left() + r.width() * 0.51,
                                    r.top(),
                                    r.width() * 0.49 - 10.,
                                    41.,
                                ),
                                info,
                                12.5,
                                false,
                                MUTED,
                            );
                            if preview {
                                ui.interact(
                                    r,
                                    ui.id().with(("effective", i)),
                                    egui::Sense::hover(),
                                )
                                .on_hover_text(format!("{key}  ·  {info}"));
                            }
                            if selectable && target(ui, r, ("choice", i)).clicked() {
                                if browse {
                                    change = Some(key.clone());
                                } else {
                                    d.selected = Some(key.clone());
                                    d.error.clear();
                                }
                            }
                        }
                    });
                ui.spacing_mut().item_spacing.y = 12.;
                if let Some(p) = change {
                    self.switch(p);
                    return Ok(true);
                }
                if preview || browse {
                    submit = "";
                    cancel = "完成";
                } else {
                    submit = if merge { "并入" } else { "移动" };
                    enabled = d.selected.is_some();
                }
            }
        }
        ui.add_space(3.);
        let mut close = false;
        let mut confirm = false;
        ui.horizontal(|ui| {
            if matches!(sheet, Sheet::Add)
                && d.batch == 0
                && ui.add_enabled(enabled, Button::new("添加并继续")).clicked()
            {
                again = true;
                confirm = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !submit.is_empty() {
                    let color = if matches!(sheet, Sheet::Delete(_)) {
                        RED
                    } else {
                        ACCENT
                    };
                    confirm |= ui
                        .add_enabled(
                            enabled,
                            Button::new(label(submit, 14., true, WHITE))
                                .fill(color)
                                .min_size(vec2(87., 34.)),
                        )
                        .clicked();
                }
                if ui.button(cancel).clicked() {
                    close = true;
                }
            });
        });
        if close || !enabled || !(confirm || enter) {
            return Ok(close);
        }
        let name = d.name.trim().to_owned();
        let selected = d.selected.clone().unwrap_or_default();
        match sheet {
            Sheet::NewProject => {
                ensure!(
                    name != "通用词典"
                        && !app
                            .projects()
                            .iter()
                            .any(|p| p.to_lowercase() == name.to_lowercase()),
                    "项目名称已存在"
                );
                self.update(app, |c, _| {
                    c.projects.push(name.clone());
                    Ok(())
                })?;
                self.switch(name);
            }
            Sheet::Move(set) => {
                self.update(app, |c, s| vocab::move_to(c, s, &selected, set))?;
                self.switch(selected);
            }
            Sheet::Delete(set) => {
                self.update(app, |c, scope| {
                    let mut rows = vocab::entries(c, scope);
                    for &i in set.iter().rev() {
                        rows.remove(i);
                    }
                    vocab::store(c, scope, &rows);
                    Ok(())
                })?;
            }
            Sheet::Ignore(items) => self.update(app, |c, scope| {
                let ignored = c.ignored.entry(scope.into()).or_default();
                for s in items {
                    ignored.extend(s.spellings.clone());
                }
                Ok(())
            })?,
            Sheet::Projects | Sheet::EffectiveTerms | Sheet::Voice(_) => {}
            _ => {
                let batch = d.batch == 1;
                if let Sheet::Accept(items) = sheet {
                    incoming = items.iter().map(|s| Entry::new(&s.text, "")).collect();
                }
                let mut first = String::new();
                self.update(app, |c, scope| {
                    let mut rows = vocab::entries(c, scope);
                    let existing = match sheet {
                        Sheet::Edit(i) => Some(*i),
                        Sheet::Merge(s) => {
                            let i = rows
                                .iter()
                                .position(|r| r.name == selected)
                                .ok_or_else(|| anyhow::anyhow!("没有找到词条"))?;
                            let mut entry = rows[i].clone();
                            entry.aliases.push(s.text.clone());
                            incoming.push(entry);
                            Some(i)
                        }
                        _ => None,
                    };
                    if let Some(i) = existing {
                        rows.remove(i);
                    }
                    let original = rows.len();
                    let known = matches!(sheet, Sheet::Correct(_))
                        && rows
                            .iter()
                            .any(|e| e.forms().any(|f| f.eq_ignore_ascii_case(&name)));
                    if !known {
                        vocab::add(&mut rows, incoming, batch)?;
                        first = rows[original].name.clone();
                        if let Some(i) = existing {
                            let last = rows.pop().unwrap();
                            rows.insert(i, last);
                        }
                        vocab::store(c, scope, &rows);
                    }
                    if let Sheet::Correct(s) = sheet {
                        if name.to_lowercase() != s.key() {
                            c.ignored
                                .entry(scope.into())
                                .or_default()
                                .extend(s.spellings.clone());
                        }
                    }
                    Ok(())
                })?;
                self.highlight(&first);
                if again {
                    self.draft = Draft {
                        focus: true,
                        last_added: first,
                        ..Default::default()
                    };
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}
pub(super) fn edit(ui: &mut Ui, text: &mut String, hint: &str, key: &str) -> egui::Response {
    ui.add(
        TextEdit::singleline(text)
            .id(Id::new(key))
            .hint_text(hint)
            .margin(Margin::symmetric(11, 9))
            .desired_width(f32::INFINITY),
    )
}
pub(super) fn submitted(ui: &Ui, edit: &egui::Response) -> bool {
    edit.lost_focus()
        && ui.input(|i| {
            i.key_pressed(egui::Key::Enter)
                && !i.events.iter().any(|e| matches!(e, egui::Event::Ime(_)))
        })
}
