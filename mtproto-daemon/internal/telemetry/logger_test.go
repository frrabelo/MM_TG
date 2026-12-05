package telemetry

import (
	"strings"
	"testing"
)

func TestRedactString(t *testing.T) {
	raw := "Authorization: Bearer tokSecret1234567890 api_hash=0123456789abcdef0123456789abcdef tel=+5511998877665"
	clean := RedactString(raw)
	if strings.Contains(clean, "tokSecret1234567890") {
		t.Fatalf("bearer token leaked: %s", clean)
	}
	if strings.Contains(clean, "0123456789abcdef0123456789abcdef") {
		t.Fatalf("api hash leaked: %s", clean)
	}
	if strings.Contains(clean, "998877") {
		t.Fatalf("phone middle digits leaked: %s", clean)
	}
	if !strings.Contains(clean, "+55******65") {
		t.Fatalf("expected +55******65 mask format, got: %s", clean)
	}
}
