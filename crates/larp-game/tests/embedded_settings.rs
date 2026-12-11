//! The launcher embeds this registry by path inside its own settings module.
//! Compile and exercise that layout so registry tests cannot depend on the
//! runtime crate's root-module names.
#[path = "../src/settings.rs"]
mod title;

#[test]
fn embedded_registry_retains_runtime_bindings_and_dependency_validation() {
    let texture = title::SETTINGS
        .iter()
        .find(|s| s.key == "texture_detail")
        .unwrap();
    assert_eq!(texture.target, title::Target::TextureDetail);
    let bounds: title::Bounds = texture.bounds();
    let category: title::Category = texture.category();
    let hardware: title::Hardware = texture.hardware();
    assert_eq!(bounds.maximum, 2.0);
    assert_eq!(category, title::Category::Textures);
    assert_eq!(hardware, title::Hardware::Any);
    for key in title::UNAVAILABLE_SETTINGS {
        let definition = title::SETTINGS.iter().find(|d| d.key == *key).unwrap();
        assert!(definition.unavailable_reason().is_some(), "{key}");
    }
    for setting in title::SETTINGS {
        assert_eq!(
            setting.target.in_block(),
            matches!(
                setting.target,
                title::Target::Field { .. } | title::Target::OutputSize { .. }
            )
        );
        assert_eq!(
            setting.target.layer_default().is_none(),
            setting.target.in_block()
        );
        assert!(setting.env.is_none_or(|name| name.starts_with("LARP_")));
        if let title::When::Start(reason) = setting.when {
            assert!(!reason.is_empty());
        }
        if matches!(setting.target, title::Target::OutputSize { .. }) {
            for choice in setting.choices {
                let (width, height) = title::size_of(choice.value);
                assert_eq!(title::size(width, height), choice.value);
            }
        }
    }
    assert!(
        title::validate_combination(|key| match key {
            "upscaler" => Some(0.0),
            "frame_generation" => Some(1.0),
            _ => None,
        })
        .is_err()
    );
}
