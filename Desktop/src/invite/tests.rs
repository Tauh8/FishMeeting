use super::*;
use crate::model::id;
fn publisher() -> Config {
    let mut c = Config {
        key: "test-llm".into(),
        speech: "test-asr".into(),
        names: "private name".into(),
        images: true,
        ..Config::default()
    };
    c.words.insert("project".into(), "secret term".into());

    {
        c.file_key = "test-file".into();
        c.tts.key = "test-tts".into();
        c.template = "personal instructions".into();
        c.routes.insert(
            "chat".into(),
            crate::providers::Route {
                base: "https://example.org/v1".into(),
                model: "test-qa".into(),
                key: "test-route".into(),
            },
        );
    }
    c
}
fn sandbox() -> std::path::PathBuf {
    std::env::temp_dir()
        .join(format!("fm-invite-{}", id()))
        .join("session.json")
}
#[test]
fn authenticated_and_scoped() -> Result<()> {
    let c = publisher();
    let (envelope, code) = seal::generate(&c)?;
    let (other, different) = seal::generate(&c)?;
    assert!(envelope != other && code != different);
    for item in [code.as_str(), &c.speech, &c.key, &c.model] {
        assert!(!envelope.contains(item))
    }
    let profile = unlock(&envelope, &format!("  {}\n", code.as_str()))?;
    let raw = serde_json::to_string(&profile)?;
    for item in [
        "private name",
        "secret term",
        "personal instructions",
        "project",
        "images",
        "names",
        "words",
    ] {
        assert!(!raw.contains(item));
    }
    let mut edited = envelope.as_bytes().to_vec();
    edited[34] = if edited[34] == b'x' { b'y' } else { b'x' };
    assert!(unlock(&String::from_utf8(edited)?, &code).is_err());
    assert!(unlock(&envelope, &different).is_err());
    assert!(unlock(&other, &code).is_err());
    for s in ["", "FM1-", "FM2-123", "short", "invitation", "123456"] {
        assert!(unlock(&envelope, s).is_err())
    }
    for s in ["FM1.a", "FM1.", "??", ""] {
        assert!(unlock(s, &code).is_err())
    }
    Ok(())
}
#[test]
fn no_overwrite_or_credential_leak_when_saving_preferences() -> Result<()> {
    let (bundle, code) = seal::generate(&publisher())?;
    let path = sandbox();
    let mut c = Config {
        key: "private".into(),
        speech: "personal".into(),
        names: "me".into(),
        images: false,
        ..Config::default()
    };
    let mut invite = Invitation::default();
    invite.input.push_str(&code);
    invite.redeem(&mut c, &bundle, &path)?;
    assert!(invite.active() && !path.exists() && invite.input.is_empty());
    assert!(
        c.key == "test-llm"
            && c.speech == "test-asr"
            && c.names == "me"
            && !c.images
            && c.words.is_empty()
    );

    assert!(
        c.for_lane("chat").model == "test-qa"
            && c.tts.key == "test-tts"
            && c.file_key == "test-file"
            && c.template.is_empty()
    );
    c.words.insert("x".into(), "personal edit".into());
    let local = invite.personal_config(&c);
    assert!(!serde_json::to_string(&*local)?.contains("test-"));
    assert!(local.words["x"] == "personal edit" && local.key == "private");
    invite.leave(&mut c, &path)?;
    assert!(
        !invite.active()
            && c.key == "private"
            && c.speech == "personal"
            && c.words["x"] == "personal edit"
    );
    Ok(())
}
#[test]
fn remember_reopen_clear_and_refuse_mismatched_bundle() -> Result<()> {
    let (bundle, code) = seal::generate(&publisher())?;
    let (wrong, _) = seal::generate(&publisher())?;
    let path = sandbox();
    let mut c = Config::default();
    let mut invite = Invitation::default();
    invite.input.push_str(&code);
    invite.remember = true;
    assert!(invite.redeem(&mut c, &wrong, &path).is_err());
    assert!(!invite.active() && !path.exists() && c.key.is_empty());
    assert!(invite.input.is_empty());
    invite.input.push_str(&code);
    invite.redeem(&mut c, &bundle, &path)?;
    let cache = fs::read_to_string(&path)?;
    assert!(
        !cache.contains("test-") && !cache.contains(code.as_str()) && !cache.contains(&code[4..])
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600)
    }
    let mut reopened = Invitation::default();
    let mut c = Config::default();
    assert!(reopened.restore(&mut c, &wrong, &path).is_err());
    assert!(!reopened.active() && c.key.is_empty());
    reopened.restore(&mut c, &bundle, &path)?;
    assert!(reopened.active() && c.key == "test-llm");
    reopened.leave(&mut c, &path)?;
    assert!(!path.exists() && c.key.is_empty());
    fs::remove_dir_all(path.parent().unwrap())?;
    Ok(())
}
#[test]
fn reject_unsafe_endpoints_and_incomplete_models() {
    for bad in [
        "http://example.org",
        "https://a:b@example.org/api",
        "https://example.org/?access_token=test",
        "",
    ] {
        let mut c = publisher();
        c.base = bad.into();
        assert!(seal::generate(&c).is_err());
    }
    assert!(seal::generate(&Config::default()).is_err());
}
#[test]
fn renders_invite_at_compact_and_regular_widths() {
    for width in [365., 650.] {
        let mut state = Invitation::default();
        let mut c = Config::default();
        let ctx = eframe::egui::Context::default();
        let out = ctx.run(
            eframe::egui::RawInput {
                screen_rect: Some(eframe::egui::Rect::from_min_size(
                    eframe::egui::Pos2::ZERO,
                    eframe::egui::vec2(width, 400.),
                )),
                ..Default::default()
            },
            |ctx| {
                eframe::egui::CentralPanel::default().show(ctx, |ui| {
                    state.panel(ui, &mut c, false);
                    assert!(ui.min_rect().width() <= width);
                });
            },
        );
        assert!(!out.shapes.is_empty());
    }
}

#[test]
fn independent_package_keys_and_version_checks() -> Result<()> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    let plain = Zeroizing::new(serde_json::to_vec(&Profile::from_config(&publisher()))?);
    let master = Zeroizing::new([7u8; 32]);
    let token = format!("FM2-{}", URL_SAFE_NO_PAD.encode(master.as_ref()));
    let a = Envelope::seal(&plain, &master)?;
    let b = Envelope::seal(&plain, &master)?;
    let (_, key_a) = Envelope::parse(&a)?.open(&token)?;
    let other = Envelope::parse(&b)?;
    let (_, key_b) = other.open(&token)?;
    assert!(key_a != key_b && key_a != master && other.resume(&key_a).is_err());
    assert!(unlock(&a, &token.replacen("FM2-", "FM1-", 1)).is_err());
    assert!(unlock(&a.replacen("FM2.", "FM1.", 1), &token).is_err());
    let binary = URL_SAFE_NO_PAD.decode(a.trim().strip_prefix("FM2.").unwrap())?;
    // Fail closed for every part of the envelope, including shortened inputs.
    for i in [0, 32, 44, binary.len() - 1] {
        let mut changed = binary.clone();
        changed[i] ^= 1;
        assert!(unlock(&format!("FM2.{}", URL_SAFE_NO_PAD.encode(changed)), &token).is_err());
        assert!(unlock(
            &format!("FM2.{}", URL_SAFE_NO_PAD.encode(&binary[..i])),
            &token
        )
        .is_err());
    }
    assert!(unlock(&"X".repeat(128 * 1024 + 1), &token).is_err());
    Ok(())
}

#[test]
fn legacy_and_corrupt_caches_do_not_activate_or_overwrite() -> Result<()> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    let (bundle, code) = seal::generate(&publisher())?;
    let path = sandbox();
    let v1 = path.with_file_name("model-invite-v1.json");
    crate::model::write(&v1, &"FM1-old")?;
    let mut c = Config {
        key: "personal".into(),
        ..Config::default()
    };
    let mut state = Invitation::default();
    assert!(state.restore(&mut c, &bundle, &path).is_err());
    assert!(v1.exists() && !state.active() && c.key == "personal");
    state.remember = true;
    state.input.push_str(&code);
    state.redeem(&mut c, &bundle, &path)?;
    assert!(!v1.exists());
    let data = fs::read(&path)?;
    let mut blob = URL_SAFE_NO_PAD.decode(serde_json::from_slice::<String>(&data)?)?;
    let (_, key) = Envelope::parse(&bundle)?.open(&code)?;
    assert!(!blob.windows(32).any(|w| w == key.as_ref()));
    blob[0] ^= 1;
    crate::model::write(&path, &URL_SAFE_NO_PAD.encode(blob))?;
    let mut fresh = Invitation::default();
    let mut local = Config::default();
    assert!(fresh.restore(&mut local, &bundle, &path).is_err());
    assert!(!fresh.active() && local.key.is_empty());
    state.leave(&mut c, &path)?;
    assert!(c.key == "personal" && !cache::recorded(&path));
    fs::remove_dir_all(path.parent().unwrap())?;
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn mac_cache_requires_separate_private_key_and_secure_permissions() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let path = sandbox();
    let (bundle, code) = seal::generate(&publisher())?;
    let (_, key) = Envelope::parse(&bundle)?.open(&code)?;
    cache::save(&path, &key)?;
    let local = path.with_file_name("local-access").join("invite-v2.key");
    assert_eq!(fs::metadata(&local)?.permissions().mode() & 0o777, 0o600);
    fs::set_permissions(&local, fs::Permissions::from_mode(0o644))?;
    assert!(cache::load(&path).is_err());
    fs::set_permissions(&local, fs::Permissions::from_mode(0o600))?;
    assert!(cache::load(&path)?.is_some());
    fs::remove_file(&local)?;
    assert!(cache::load(&path).is_err() && !local.exists());
    cache::save(&path, &key)?;
    cache::forget(&path)?;
    assert!(!path.exists() && !local.exists());
    fs::remove_dir_all(path.parent().unwrap())?;
    Ok(())
}

#[test]
fn import_private_envelope_without_bundling_it() -> Result<()> {
    let file = sandbox();
    fs::create_dir_all(file.parent().unwrap())?;
    let (bundle, code) = seal::generate(&publisher())?;
    fs::write(&file, &bundle)?;
    let parsed = Invitation::read_bundle(&file)?;
    assert!(unlock(&parsed, &code).is_ok());
    let mut state = Invitation::default();
    state.selected = Some(parsed);
    state.input = "FM2-invalid".into();
    state.remember = true;
    let mut c = Config {
        key: "mine".into(),
        ..Config::default()
    };
    assert!(state.submit(&mut c).is_err());
    assert!(!state.active() && c.key == "mine");
    fs::write(&file, "not a profile")?;
    assert!(Invitation::read_bundle(&file).is_err());
    fs::write(&file, vec![1; 128 * 1024 + 1])?;
    assert!(Invitation::read_bundle(&file).is_err());
    fs::remove_dir_all(file.parent().unwrap())?;
    Ok(())
}

#[test]
fn invitation_input_retries_then_activates_without_changing_personal_models() -> Result<()> {
    use eframe::egui::{self, Context, Event, Key, Modifiers, RawInput};
    let ctx = Context::default();
    let (envelope, code) = seal::generate(&publisher())?;
    let mut state = Invitation::default();
    state.selected = Some(envelope);
    state.focus();
    let mut c = Config {
        key: "personal".into(),
        ..Config::default()
    };
    let frame = |state: &mut Invitation, c: &mut Config, events| {
        let _ = ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| state.panel(ui, c, false));
            },
        );
    };
    let enter = || {
        [true, false]
            .map(|pressed| Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .to_vec()
    };
    frame(&mut state, &mut c, vec![]);
    frame(&mut state, &mut c, vec![Event::Text("invalid".into())]);
    frame(&mut state, &mut c, enter());
    assert!(state.has_error() && !state.active() && c.key == "personal");
    frame(&mut state, &mut c, vec![]);
    frame(&mut state, &mut c, vec![Event::Text(code.as_str().into())]);
    frame(&mut state, &mut c, enter());
    assert!(state.active() && state.input.is_empty() && c.key == "test-llm");
    assert!(state.personal_config(&c).key == "personal");
    state.leave(&mut c, &Invitation::file())?;
    assert_eq!(c.key, "personal");
    Ok(())
}
