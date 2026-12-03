//! ticket_refusal_test.go.

use crate::ticket::refusal;

/// A refused call says OpenProject's reason, every rule it broke, not the status alone; a body
/// with no message keeps the status.
#[test]
fn refusal_says_open_projects_reason() {
    for (body, want) in [
        (
            r#"{"_type":"Error","message":"Multiple field constraints have been violated.","_embedded":{"errors":[{"message":"Related work package has already been taken."},{"message":"This relation would create a circular dependency."}]}}"#,
            "OpenProject: 422 Unprocessable Entity: Related work package has already been taken. This relation would create a circular dependency.",
        ),
        (
            r#"{"_type":"Error","message":"Subject can't be blank."}"#,
            "OpenProject: 422 Unprocessable Entity: Subject can't be blank.",
        ),
        (
            "<html>bad gateway</html>",
            "OpenProject: 422 Unprocessable Entity",
        ),
    ] {
        assert_eq!(
            refusal("422 Unprocessable Entity", body.as_bytes()).0,
            want,
            "{body}"
        );
    }
}
