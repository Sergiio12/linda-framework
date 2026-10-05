pub(super) fn has_authority_userinfo(url: &str) -> bool {
    let Some((_, authority_and_path)) = url.split_once("://") else {
        return false;
    };
    let authority_end = authority_and_path
        .find(|character| matches!(character, '/' | '?' | '#'))
        .unwrap_or(authority_and_path.len());
    authority_and_path[..authority_end].contains('@')
}

#[cfg(test)]
mod tests {
    use super::has_authority_userinfo;

    #[test]
    fn detects_empty_and_nonempty_userinfo_only_in_authority() {
        assert!(has_authority_userinfo("https://@example.test/path"));
        assert!(has_authority_userinfo("https://user:password@example.test"));
        assert!(!has_authority_userinfo("https://example.test/@user"));
        assert!(!has_authority_userinfo(
            "https://example.test/?user=@example.test"
        ));
        assert!(!has_authority_userinfo(
            "https://example.test/#user@example.test"
        ));
    }
}
