use dailypaper_browser::{
    AutomatedAccess, BrowserAccessConfig, BrowserError, PublisherId, RobotsMode,
    all_publisher_policies, publisher_for_url, publisher_policy, validate_public_http_url,
    validate_publisher_url,
};
use url::Url;

#[test]
fn all_publishers_have_distinct_policies() {
    let policies = all_publisher_policies();
    assert_eq!(policies.len(), 5);
    let mut seen = Vec::new();
    for policy in policies {
        assert!(!policy.allowed_hosts.is_empty());
        assert!(policy.min_interval.as_secs() >= 2);
        assert!(policy.jitter <= policy.min_interval);
        assert!(!seen.contains(&policy.id));
        seen.push(policy.id);
    }
    assert_eq!(publisher_policy(PublisherId::Mdpi).id, PublisherId::Mdpi);
}

#[test]
fn publisher_ids_parse_aliases() {
    assert_eq!(
        PublisherId::parse("frontiers").unwrap(),
        PublisherId::Frontiers
    );
    assert_eq!(
        PublisherId::parse("Frontiers In").unwrap_err().to_string(),
        "不支持的发布商：Frontiers In"
    );
    assert_eq!(PublisherId::parse("MDPI").unwrap(), PublisherId::Mdpi);
    assert_eq!(
        PublisherId::parse("springer-nature").unwrap(),
        PublisherId::SpringerNature
    );
    assert_eq!(
        PublisherId::parse("ScienceDirect").unwrap(),
        PublisherId::Elsevier
    );
    assert_eq!(PublisherId::parse("wiley").unwrap(), PublisherId::Wiley);
    assert!(matches!(
        PublisherId::parse("unknown"),
        Err(BrowserError::UnknownPublisher(_))
    ));
}

#[test]
fn publisher_lookup_matches_known_hosts_only() {
    let lookup = |url: &str| publisher_for_url(&Url::parse(url).unwrap());
    assert_eq!(lookup("https://www.mdpi.com/"), Some(PublisherId::Mdpi));
    assert_eq!(lookup("https://WWW.MDPI.COM./"), Some(PublisherId::Mdpi));
    assert_eq!(
        lookup("https://www.nature.com/articles/example"),
        Some(PublisherId::SpringerNature)
    );
    assert_eq!(
        lookup("https://link.springer.com/article/example"),
        Some(PublisherId::SpringerNature)
    );
    assert_eq!(
        lookup("https://www.sciencedirect.com/science/article/pii/example"),
        Some(PublisherId::Elsevier)
    );
    assert_eq!(
        lookup("https://onlinelibrary.wiley.com/doi/example"),
        Some(PublisherId::Wiley)
    );
    assert_eq!(
        lookup("https://www.frontiersin.org/journals"),
        Some(PublisherId::Frontiers)
    );
    assert_eq!(lookup("https://example.org/article"), None);
    assert_eq!(lookup("https://www.mdpi.com.evil.example/"), None);
}

#[test]
fn public_url_validation_rejects_non_http_credentials_and_custom_ports() {
    assert!(validate_public_http_url(&Url::parse("https://example.org/").unwrap()).is_ok());
    assert!(validate_public_http_url(&Url::parse("http://example.org:80/").unwrap()).is_ok());
    assert!(validate_public_http_url(&Url::parse("https://example.org:443/").unwrap()).is_ok());
    assert!(matches!(
        validate_public_http_url(&Url::parse("ftp://example.org/").unwrap()),
        Err(BrowserError::UnsupportedScheme(_))
    ));
    assert!(matches!(
        validate_public_http_url(&Url::parse("https://user:pass@example.org/").unwrap()),
        Err(BrowserError::InvalidUrl(_))
    ));
    assert!(matches!(
        validate_public_http_url(&Url::parse("https://example.org:8443/").unwrap()),
        Err(BrowserError::InvalidUrl(_))
    ));
}

#[test]
fn url_validation_enforces_scheme_host_and_credentials() {
    let policy = publisher_policy(PublisherId::Mdpi);
    assert!(
        validate_publisher_url(
            policy,
            &Url::parse("https://www.mdpi.com/journal/genes").unwrap()
        )
        .is_ok()
    );
    assert!(validate_publisher_url(policy, &Url::parse("http://mdpi.com:80/").unwrap()).is_ok());
    assert!(
        validate_publisher_url(policy, &Url::parse("https://www.mdpi.com:443/").unwrap()).is_ok()
    );

    assert!(matches!(
        validate_publisher_url(
            policy,
            &Url::parse("https://www.mdpi.com.evil.example/").unwrap()
        ),
        Err(BrowserError::HostNotAllowed { .. })
    ));
    assert!(matches!(
        validate_publisher_url(
            policy,
            &Url::parse("https://evil.example/www.mdpi.com").unwrap()
        ),
        Err(BrowserError::HostNotAllowed { .. })
    ));
    assert!(matches!(
        validate_publisher_url(policy, &Url::parse("file:///etc/passwd").unwrap()),
        Err(BrowserError::UnsupportedScheme(_))
    ));
    assert!(matches!(
        validate_publisher_url(
            policy,
            &Url::parse("https://user:pass@www.mdpi.com/").unwrap()
        ),
        Err(BrowserError::InvalidUrl(_))
    ));
    assert!(matches!(
        validate_publisher_url(policy, &Url::parse("https://www.mdpi.com:8443/").unwrap()),
        Err(BrowserError::InvalidUrl(_))
    ));
}

#[test]
fn sciencedirect_is_policy_denied() {
    let policy = publisher_policy(PublisherId::Elsevier);
    assert!(matches!(
        policy.access,
        AutomatedAccess::PolicyDenied { .. }
    ));
    let error = policy.ensure_automated_access().unwrap_err();
    assert!(
        matches!(error, BrowserError::PolicyDenied { publisher, .. } if publisher.contains("ScienceDirect"))
    );
    assert!(error.to_string().contains("API/TDM"));
}

#[test]
fn allowed_publishers_pass_policy_gate() {
    for id in [
        PublisherId::Frontiers,
        PublisherId::Mdpi,
        PublisherId::SpringerNature,
        PublisherId::Wiley,
    ] {
        assert!(publisher_policy(id).ensure_automated_access().is_ok());
    }
}

#[test]
fn robots_mode_defaults_to_enforce_and_rejects_invalid_values() {
    assert_eq!(
        BrowserAccessConfig::default().robots_mode(),
        RobotsMode::Enforce
    );
    assert_eq!(RobotsMode::parse(" enforce ").unwrap(), RobotsMode::Enforce);
    assert_eq!(RobotsMode::parse("OFF").unwrap(), RobotsMode::Off);
    assert!(matches!(
        RobotsMode::parse("disabled"),
        Err(BrowserError::InvalidConfig(_))
    ));
    assert!(matches!(
        BrowserAccessConfig::from_values(Some("disabled"), Some("www.sciencedirect.com")),
        Err(BrowserError::InvalidConfig(_))
    ));
    assert_eq!(
        BrowserAccessConfig::from_values(None, None)
            .unwrap()
            .robots_mode(),
        RobotsMode::Enforce
    );
    assert_eq!(
        BrowserAccessConfig::from_values(Some("   "), Some(""))
            .unwrap()
            .robots_mode(),
        RobotsMode::Enforce
    );
}

#[test]
fn authorized_hosts_are_exact_normalized_hostnames() {
    let config = BrowserAccessConfig::from_values(
        Some("off"),
        Some(" WWW.ScienceDirect.com. , sciencedirect.com "),
    )
    .unwrap();
    assert!(config.is_host_authorized("www.sciencedirect.com"));
    assert!(config.is_host_authorized("WWW.SCIENCEDIRECT.COM."));
    assert!(!config.is_host_authorized("sciencedirect.com.evil.example"));
    assert!(!config.is_host_authorized("sub.www.sciencedirect.com"));

    let from_parts =
        BrowserAccessConfig::from_parts(RobotsMode::Off, ["WWW.SCIENCEDIRECT.COM"]).unwrap();
    assert!(from_parts.allows_override_for_host("www.sciencedirect.com"));

    for invalid in [
        "*",
        "*.sciencedirect.com",
        "https://www.sciencedirect.com",
        "www.sciencedirect.com:443",
        "www.sciencedirect.com/science",
        "www..sciencedirect.com",
        "www.sciencedirect.com..",
        "www.sciencedirect.com evil",
    ] {
        assert!(
            matches!(
                BrowserAccessConfig::from_values(Some("off"), Some(invalid)),
                Err(BrowserError::InvalidConfig(_))
            ),
            "expected invalid host to be rejected: {invalid}"
        );
    }
}

#[test]
fn robots_override_requires_off_mode_and_exact_whitelist_match() {
    let policy = publisher_policy(PublisherId::Elsevier);
    let url =
        Url::parse("https://www.sciencedirect.com/science/article/pii/S0000000000000001").unwrap();
    let sibling =
        Url::parse("https://sciencedirect.com/science/article/pii/S0000000000000001").unwrap();

    let enforced = BrowserAccessConfig::from_values(None, Some("www.sciencedirect.com")).unwrap();
    assert!(matches!(
        enforced.ensure_url_access(policy, &url),
        Err(BrowserError::PolicyDenied { .. })
    ));

    let off = BrowserAccessConfig::from_values(Some("off"), Some("www.sciencedirect.com")).unwrap();
    assert!(off.ensure_url_access(policy, &url).is_ok());
    assert!(matches!(
        off.ensure_url_access(policy, &sibling),
        Err(BrowserError::PolicyDenied { .. })
    ));

    let evil = Url::parse("https://evil.example/science/article/pii/S0000000000000001").unwrap();
    let with_evil = BrowserAccessConfig::from_values(Some("off"), Some("evil.example")).unwrap();
    assert!(matches!(
        with_evil.ensure_url_access(policy, &evil),
        Err(BrowserError::HostNotAllowed { .. })
    ));

    let mdpi = Url::parse("https://www.mdpi.com/2073-4425/18/1/48").unwrap();
    let no_hosts = BrowserAccessConfig::from_values(Some("off"), None).unwrap();
    assert!(
        no_hosts
            .ensure_url_access(publisher_policy(PublisherId::Mdpi), &mdpi)
            .is_ok()
    );
}
