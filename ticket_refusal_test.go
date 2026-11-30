package strip

import (
	"io"
	"net/http"
	"strings"
	"testing"
)

// A refused call says OpenProject's reason, every rule it broke, not the status
// alone; a body with no message keeps the status.
func TestRefusalSaysOpenProjectsReason(t *testing.T) {
	for _, c := range []struct{ body, want string }{
		{`{"_type":"Error","message":"Multiple field constraints have been violated.","_embedded":{"errors":[{"message":"Related work package has already been taken."},{"message":"This relation would create a circular dependency."}]}}`,
			"OpenProject: 422 Unprocessable Entity: Related work package has already been taken. This relation would create a circular dependency."},
		{`{"_type":"Error","message":"Subject can't be blank."}`, "OpenProject: 422 Unprocessable Entity: Subject can't be blank."},
		{`<html>bad gateway</html>`, "OpenProject: 422 Unprocessable Entity"},
	} {
		res := &http.Response{Status: "422 Unprocessable Entity", StatusCode: 422, Body: io.NopCloser(strings.NewReader(c.body))}
		if got := refusal(res).Error(); got != c.want {
			t.Errorf("refusal(%s) = %q, want %q", c.body, got, c.want)
		}
	}
}
