// Exercise the rendered controls, including dialogs and the real back button.
use super::tests::{click_button, frame, press};
use super::*;
use egui::{Context, Event as Input, Key, Modifiers, PointerButton, RawInput};

fn fixture(ctx: &Context) -> App {
    let mut app = App::new(ctx);
    let mut meeting = Note::new("发布评审", "海岸");
    meeting.active = false;
    meeting.lines.push(Line {
        words: Default::default(),
        id: "time50".into(),
        start: 50.,
        end: 57.,
        text: "蓝莓试点定在周五上午十点".into(),
        speaker: "1".into(),
    });
    meeting.tasks.push(Todo {
        id: "invite".into(),
        text: "发送邀请".into(),
        done: false,
        owner: None,
        deadline: None,
        provisional: false,
    });
    app.notes = vec![meeting];
    app.config = Config::default();
    app.status.clear();
    app
}

fn locate(ctx: &Context, app: &mut App, title: &str) -> egui::Pos2 {
    frame(ctx, app, vec![]);
    let out = ctx.run(
        RawInput {
            screen_rect: Some(box_at(0., 0., 1240., 800.)),
            ..Default::default()
        },
        |ctx| app.desktop(ctx),
    );
    out.shapes
        .iter()
        .find_map(|s| {
            if let egui::epaint::Shape::Text(t) = &s.shape {
                let pt = t.visual_bounding_rect().center();
                if t.galley.job.text == title && s.clip_rect.contains(pt) {
                    return Some(pt);
                }
            }
            None
        })
        .unwrap_or_else(|| panic!("Missing {title}"))
}

fn hit(ctx: &Context, app: &mut App, title: &str) {
    let pos = locate(ctx, app, title);
    click_button(ctx, app, pos, PointerButton::Primary);
    frame(ctx, app, vec![]);
}

#[test]
fn search_and_return_to_previous_results() {
    let ctx = Context::default();
    let mut app = fixture(&ctx);
    app.go(Page::Library);
    app.ui_state.project_filter = "海岸".into();
    app.query = "蓝莓试点".into();
    hit(&ctx, &mut app, "查看原话");
    assert!(app.page == Page::Meeting && app.tab == 1);
    assert_eq!(app.ui_state.search_result.as_deref(), Some("time50"));
    hit(&ctx, &mut app, "问助手");
    app.question = "保留我的问题".into();
    hit(&ctx, &mut app, "配置模型");
    assert!(app.ui_state.meeting_settings);
    hit(&ctx, &mut app, "返回会议");
    assert!(!app.ui_state.meeting_settings && app.ui_state.assistant);
    assert_eq!(app.question, "保留我的问题");
    assert_eq!(app.ui_state.search_result.as_deref(), Some("time50"));
    hit(&ctx, &mut app, "会议库");
    assert!(app.page == Page::Library);
    assert_eq!(app.query, "蓝莓试点");
    assert_eq!(app.ui_state.project_filter, "海岸");
    app.query = "无人提及".into();
    hit(&ctx, &mut app, "清空搜索");
    assert!(app.query.is_empty());
}
#[test]
fn undo_completion_targets_the_original_task() {
    let ctx = Context::default();
    let mut app = fixture(&ctx);
    app.go(Page::Tasks);
    hit(&ctx, &mut app, "发送邀请");
    assert!(app.notes[0].tasks[0].done);
    let mut other = Note::new("另一场会议", "");
    other.tasks = app.notes[0].tasks.clone();
    app.notes.insert(0, other);
    hit(&ctx, &mut app, "撤销");
    assert!(app.notes[0].tasks[0].done);
    assert!(!app.notes[1].tasks[0].done);
    assert!(app.ui_state.task_undo.is_none());
}

#[test]
fn import_checks_active_engine_before_opening_the_picker() {
    let ctx = Context::default();
    let mut app = fixture(&ctx);
    app.config.file_asr.streaming = false;
    hit(&ctx, &mut app, "导入录音");
    assert!(!app.busy && matches!(app.ui_state.dialog, Some(Dialog::ImportSetup)));
    hit(&ctx, &mut app, "配置录音导入");
    assert!(app.page == Page::Settings && app.ui_state.services.pane == settings::Pane::Files);
    app.config.file_key = "file-only".into();
    assert!(app.config.can_import());
    app.config.file_asr.streaming = true;
    assert!(!app.config.can_import());
    app.go(Page::Library);
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(box_at(0., 0., 1240., 800.)),
            dropped_files: vec![egui::DroppedFile {
                path: Some("some.M4A".into()),
                ..Default::default()
            }],
            ..Default::default()
        },
        |ctx| app.desktop(ctx),
    );
    assert!(matches!(app.ui_state.dialog, Some(Dialog::ImportSetup)) && !app.busy);
    hit(&ctx, &mut app, "配置录音导入");
    assert!(app.ui_state.services.pane == settings::Pane::Live);
}

#[test]
fn assistant_suggestion_is_an_editable_draft() {
    let ctx = Context::default();
    let mut app = fixture(&ctx);
    app.config.model = "offline".into();
    app.config.base = "http://127.0.0.1:1/v1".into();
    app.config.key = "test".into();
    app.open(0);
    app.ui_state.assistant = true;
    hit(&ctx, &mut app, "这场会敲定了什么？");
    assert_eq!(app.question, "这场会敲定了什么？");
    assert!(app.ui_state.replies.is_empty());
    assert!(app.notes[0].chat.is_empty());
    frame(&ctx, &mut app, vec![press(Key::End, Modifiers::NONE)]);
    frame(&ctx, &mut app, vec![Input::Text("请简答".into())]);
    assert_eq!(app.question, "这场会敲定了什么？请简答");
}

fn notice_rect(ctx: &Context, app: &mut App) -> Rect {
    for _ in 0..3 {
        frame(ctx, app, vec![]);
    }
    ctx.memory(|m| m.area_rect(Id::new("activity-notice")))
        .expect("notice panel")
}

fn close_notice(ctx: &Context, app: &mut App) {
    let rect = notice_rect(ctx, app);
    click_button(
        ctx,
        app,
        rect.right_top() + vec2(-24., 22.),
        PointerButton::Primary,
    );
}

#[test]
fn warning_dismissal_scopes_and_details() {
    let ctx = Context::default();
    let mut app = fixture(&ctx);
    app.open(0);
    let reason = "连接超时，正在重连并补传。原录音已保留。";
    for mic in [true, false] {
        app.speech_notice(mic, reason.into());
    }
    hit(&ctx, &mut app, "查看详情");
    assert!(matches!(app.ui_state.dialog, Some(Dialog::Notice)));
    assert!(app.ui_state.input.contains("电脑声音和麦克风"));
    hit(&ctx, &mut app, "关闭");
    assert!(app.ui_state.dialog.is_none());
    close_notice(&ctx, &mut app);
    app.speech_notice(false, reason.into());
    assert!(app.ui_state.incidents.current().is_none());
    app.speech_notice(true, "转写已恢复".into());
    app.speech_notice(false, "转写已恢复".into());
    app.speech_notice(true, reason.into());
    assert!(app.ui_state.incidents.current().is_some());
    app.live_minutes_result(minutes::Lane::Fast, Some("网络超时".into()));
    app.live_minutes_result(minutes::Lane::Slow, Some("网络超时".into()));
    close_notice(&ctx, &mut app);
    app.live_minutes_result(minutes::Lane::Fast, Some("网络超时".into()));
    assert!(app
        .ui_state
        .incidents
        .current()
        .unwrap()
        .1
        .contains("麦克风"));
    app.speech_notice(true, "请检查语音 API Key".into());
    hit(&ctx, &mut app, "检查转写设置");
    assert!(app.ui_state.meeting_settings && app.ui_state.services.pane == settings::Pane::Live);
    hit(&ctx, &mut app, "返回会议");
    assert!(app.ui_state.incidents.current().is_none());
    app.live_minutes_result(minutes::Lane::Slow, Some("额度不足".into()));
    assert!(app
        .ui_state
        .incidents
        .current()
        .unwrap()
        .1
        .contains("额度不足"));
    app.go(Page::Home);
    assert!(app.ui_state.incidents.current().is_none());
}

#[test]
fn header_shortcuts_return_with_context() {
    let ctx = Context::default();
    let mut app = fixture(&ctx);
    app.title = "下一场评审".into();
    app.speech_notice(false, "额度不足".into());
    close_notice(&ctx, &mut app);
    hit(&ctx, &mut app, "开启实时转写");
    assert!(app.page == Page::Settings && app.ui_state.services.pane == settings::Pane::Live);
    hit(&ctx, &mut app, "返回首页");
    assert!(app.page == Page::Home);
    assert_eq!(app.title, "下一场评审");
    app.speech_notice(false, "额度不足".into());
    assert!(app.ui_state.incidents.current().is_none());
    app.open(0);
    app.status = "请在纪要朗读设置中填写豆包语音 API Key".into();
    hit(&ctx, &mut app, "设置朗读");
    assert!(app.ui_state.meeting_settings && app.ui_state.services.pane == settings::Pane::Voice);
    assert!(app.status.is_empty());
    hit(&ctx, &mut app, "返回会议");
    assert!(!app.ui_state.meeting_settings);
    app.status = "设备断开".into();
    close_notice(&ctx, &mut app);
    assert!(app.status.is_empty());
}

#[test]
fn same_quote_hits_name_and_event_only_once() {
    let ctx = Context::default();
    let mut app = fixture(&ctx);
    app.open(0);
    let input = "下课时提醒我";
    let turn = app.watches.turn(input, 1.);
    let args = serde_json::json!({"action":"create","kind":"event","request":input,"condition":"下课","keywords":["下课"]});
    app.watches
        .response(&turn, Some(&args.to_string()), "", "", true)
        .unwrap();
    let mut line = app.notes[0].lines[0].clone();
    line.text = "现在下课。".into();
    app.watches.receive(&line, "");
    assert_eq!(app.watches.hits.len(), 1);
    app.alert = line.text.clone();
    hit(&ctx, &mut app, "误报，继续提醒");
    assert!(app.watches.hits.is_empty() && app.alert.is_empty());
    assert_eq!(app.watches.pending.len(), 1);
}

#[test]
fn recording_toolbar_and_tabs_do_not_jump_or_duplicate_on_failure() {
    for (w, h) in [(820., 600.), (1240., 800.)] {
        let ctx = Context::default();
        let mut app = fixture(&ctx);
        app.notes[0].active = true;
        app.open(0);
        app.stop = Some(Default::default());
        app.ui_state.assistant = true;
        app.config.speech = "fixture".into();
        let draw = |app: &mut App| {
            ctx.run(
                RawInput {
                    screen_rect: Some(box_at(0., 0., w, h)),
                    ..Default::default()
                },
                |ctx| app.desktop(ctx),
            )
            .shapes
            .into_iter()
            .filter_map(|s| {
                if let egui::epaint::Shape::Text(t) = s.shape {
                    Some((t.galley.job.text.clone(), t.visual_bounding_rect()))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
        };
        draw(&mut app);
        let before = draw(&mut app);
        app.speech_notice(true, "网络中断，正在重连并补传。原录音已保留。".into());
        draw(&mut app);
        let after = draw(&mut app);
        for key in [
            "会议纪要",
            "完整转写",
            "会议画面",
            "选择窗口",
            "添加材料",
            "暂停",
            "结束会议",
            "问助手",
        ] {
            let positions = |items: &Vec<(String, Rect)>| {
                items
                    .iter()
                    .filter(|(k, _)| k == key)
                    .map(|(_, r)| *r)
                    .collect::<Vec<_>>()
            };
            let v = positions(&before);
            assert_eq!(v.len(), 1, "{key}");
            assert_eq!(v, positions(&after));
            assert!(v[0].right() <= w && v[0].bottom() <= h);
        }
        assert!(!after.iter().any(|(name, _)| matches!(
            name.as_str(),
            "纪要" | "转写" | "截图" | "新对话" | "对话记录"
        )));
        app.stop = None;
    }
}

#[test]
fn project_badge_and_row_have_distinct_targets() {
    let ctx = Context::default();
    let mut app = fixture(&ctx);
    hit(&ctx, &mut app, "海岸");
    assert!(matches!(
        app.ui_state.dialog,
        Some(Dialog::Project(Some(0)))
    ));
    assert!(app.page == Page::Home);
    frame(&ctx, &mut app, vec![press(Key::Escape, Modifiers::NONE)]);
    hit(&ctx, &mut app, "待纪要");
    assert!(app.page == Page::Meeting && app.tab == 1);
    hit(&ctx, &mut app, "返回");
    assert!(app.page == Page::Home);
}

#[test]
fn missing_assistant_can_be_dismissed_without_losing_draft() {
    let ctx = Context::default();
    let mut app = fixture(&ctx);
    app.open(0);
    app.ui_state.assistant = true;
    app.question = "这场会确定时间了吗".into();
    assert!(!app.ask_meeting(app.question.clone(), None));
    let warning = locate(&ctx, &mut app, "选好模型就可以发出这条问题");
    click_button(
        &ctx,
        &mut app,
        pos2(1240. - 19. - 11. - 12., warning.y),
        PointerButton::Primary,
    );
    assert!(app.ui_state.chat.error.is_none());
    assert_eq!(app.question, "这场会确定时间了吗");
    assert!(app.notes[0].chat.is_empty());
    hit(&ctx, &mut app, "配置模型");
    assert!(app.ui_state.meeting_settings);
    hit(&ctx, &mut app, "返回会议");
    assert_eq!(app.question, "这场会确定时间了吗");
}

#[test]
fn setup_from_transcript_returns_to_transcript() {
    let ctx = Context::default();
    let mut app = fixture(&ctx);
    app.open(0);
    app.tab = 1;
    hit(&ctx, &mut app, "配置纪要");
    assert!(
        app.ui_state.meeting_settings && app.ui_state.services.pane == settings::Pane::Providers
    );
    hit(&ctx, &mut app, "返回会议");
    assert_eq!(app.tab, 1);
    assert!(!app.ui_state.meeting_settings && app.status.is_empty());
}
