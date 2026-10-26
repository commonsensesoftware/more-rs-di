#[cfg(feature = "alias")]
use serde::Deserialize;

// the keys are documented in kebab-case, which is idiomatic for cargo manifests. snake_case was the only form that was
// previously recognized so it is still accepted for backward compatibility
#[derive(Default)]
#[cfg_attr(feature = "alias", derive(Deserialize))]
#[cfg_attr(feature = "alias", serde(rename_all = "kebab-case"))]
pub(crate) struct Aliases {
    pub r#ref: Option<String>,

    #[cfg_attr(feature = "alias", serde(alias = "ref_mut"))]
    pub ref_mut: Option<String>,

    #[cfg_attr(feature = "alias", serde(alias = "keyed_ref"))]
    pub keyed_ref: Option<String>,

    #[cfg_attr(feature = "alias", serde(alias = "keyed_ref_mut"))]
    pub keyed_ref_mut: Option<String>,

    pub keyed: Option<String>,
}

#[cfg(not(feature = "alias"))]
pub(crate) fn try_get_aliases() -> Option<Aliases> {
    None
}

#[cfg(feature = "alias")]
pub(crate) fn try_get_aliases() -> Option<Aliases> {
    use std::env::var;
    use std::fs::read_to_string;
    use std::path::PathBuf;

    let path = PathBuf::from(var("CARGO_MANIFEST_DIR").ok()?).join("Cargo.toml");
    let manifest = read_to_string(path).ok()?;

    parse_aliases(&manifest)
}

// the aliases are configured in [package.metadata.more-di.aliases], which cargo reserves for tools. for backward
// compatibility, an aliases table can also be applied to either the more-di or more-di-macros dependency, in that order
// of precedence, but cargo warns about the unused manifest key. the dependency may be renamed
// (e.g. di = { package = "more-di" }). a dependency that is not a table, such as more-di = "3.0", cannot define
// aliases, but must not prevent the other dependency from being considered
#[cfg(feature = "alias")]
fn parse_aliases(manifest: &str) -> Option<Aliases> {
    use toml::{Table, Value};

    let manifest = manifest.parse::<Table>().ok()?;
    let to_aliases = |aliases: &Value| aliases.clone().try_into::<Aliases>().ok();
    let metadata = manifest
        .get("package")
        .and_then(|package| package.get("metadata"))
        .and_then(|metadata| metadata.get("more-di"))
        .and_then(|di| di.get("aliases"))
        .and_then(to_aliases);

    if metadata.is_some() {
        return metadata;
    }

    let dependencies = manifest.get("dependencies")?.as_table()?;
    let aliases_of = |package: &str, names: &[&str]| {
        dependencies
            .iter()
            .filter_map(|(name, dependency)| Some((name, dependency.as_table()?)))
            .find(
                |(name, dependency)| match dependency.get("package").and_then(Value::as_str) {
                    Some(value) => value == package,
                    None => names.contains(&name.as_str()),
                },
            )
            .and_then(|(_, dependency)| dependency.get("aliases"))
            .and_then(to_aliases)
    };

    aliases_of("more-di", &["more-di", "di"]).or_else(|| aliases_of("more-di-macros", &["more-di-macros", "di_macros"]))
}

#[cfg(all(test, feature = "alias"))]
mod test {
    use super::*;

    #[test]
    fn parse_aliases_should_read_kebab_case_keys() {
        // arrange
        let manifest = r#"
            [package.metadata.more-di.aliases]
            ref = "Svc"
            ref-mut = "SvcMut"
            keyed-ref = "KeyedSvc"
            keyed-ref-mut = "KeyedSvcMut"
            keyed = "KeyedSvcBorrow"
        "#;

        // act
        let aliases = parse_aliases(manifest).unwrap();

        // assert
        assert_eq!(aliases.r#ref.as_deref(), Some("Svc"));
        assert_eq!(aliases.ref_mut.as_deref(), Some("SvcMut"));
        assert_eq!(aliases.keyed_ref.as_deref(), Some("KeyedSvc"));
        assert_eq!(aliases.keyed_ref_mut.as_deref(), Some("KeyedSvcMut"));
        assert_eq!(aliases.keyed.as_deref(), Some("KeyedSvcBorrow"));
    }

    #[test]
    fn parse_aliases_should_read_snake_case_keys() {
        // arrange
        let manifest = r#"
            [dependencies]
            more-di = { version = "3.3", aliases = { ref_mut = "SvcMut", keyed_ref = "KeyedSvc", keyed_ref_mut = "KeyedSvcMut" } }
        "#;

        // act
        let aliases = parse_aliases(manifest).unwrap();

        // assert
        assert_eq!(aliases.ref_mut.as_deref(), Some("SvcMut"));
        assert_eq!(aliases.keyed_ref.as_deref(), Some("KeyedSvc"));
        assert_eq!(aliases.keyed_ref_mut.as_deref(), Some("KeyedSvcMut"));
    }

    #[test]
    fn parse_aliases_should_prefer_package_metadata() {
        // arrange
        let manifest = r#"
            [package.metadata.more-di.aliases]
            ref = "Svc"

            [dependencies]
            more-di = { version = "3.3", aliases = { ref = "Sr" } }
        "#;

        // act
        let aliases = parse_aliases(manifest).unwrap();

        // assert
        assert_eq!(aliases.r#ref.as_deref(), Some("Svc"));
    }

    #[test]
    fn parse_aliases_should_read_dependency_without_package_metadata() {
        // arrange
        let manifest = r#"
            [package]
            name = "app"

            [package.metadata.other]
            value = 1

            [dependencies.more-di.aliases]
            ref = "Sr"
        "#;

        // act
        let aliases = parse_aliases(manifest).unwrap();

        // assert
        assert_eq!(aliases.r#ref.as_deref(), Some("Sr"));
    }

    #[test]
    fn parse_aliases_should_fall_back_to_macros_dependency() {
        // arrange
        let manifest = r#"
            [dependencies]
            more-di = { version = "3.3", features = ["alias"] }
            more-di-macros = { version = "3.3", aliases = { ref = "Sr" } }
        "#;

        // act
        let aliases = parse_aliases(manifest).unwrap();

        // assert
        assert_eq!(aliases.r#ref.as_deref(), Some("Sr"));
    }

    #[test]
    fn parse_aliases_should_ignore_dependency_without_table() {
        // arrange
        let manifest = r#"
            [dependencies]
            more-di = "3.3"
            more-di-macros = { version = "3.3", aliases = { ref = "Sr" } }
        "#;

        // act
        let aliases = parse_aliases(manifest).unwrap();

        // assert
        assert_eq!(aliases.r#ref.as_deref(), Some("Sr"));
    }

    #[test]
    fn parse_aliases_should_prefer_main_dependency() {
        // arrange
        let manifest = r#"
            [dependencies]
            more-di = { version = "3.3", aliases = { ref = "Svc" } }
            more-di-macros = { version = "3.3", aliases = { ref = "Sr" } }
        "#;

        // act
        let aliases = parse_aliases(manifest).unwrap();

        // assert
        assert_eq!(aliases.r#ref.as_deref(), Some("Svc"));
    }

    #[test]
    fn parse_aliases_should_read_renamed_dependency() {
        // arrange
        let manifest = r#"
            [dependencies]
            ioc = { package = "more-di", version = "3.3", aliases = { ref = "Svc" } }
        "#;

        // act
        let aliases = parse_aliases(manifest).unwrap();

        // assert
        assert_eq!(aliases.r#ref.as_deref(), Some("Svc"));
    }

    #[test]
    fn parse_aliases_should_return_none_without_aliases() {
        // arrange
        let manifest = r#"
            [dependencies]
            more-di = { version = "3.3", features = ["alias"] }
        "#;

        // act
        let aliases = parse_aliases(manifest);

        // assert
        assert!(aliases.is_none());
    }
}
