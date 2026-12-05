package clone

import (
	"strings"
	"testing"
)

func TestSafeName(t *testing.T) {
	if got := SafeName("CON.txt", ""); !strings.HasPrefix(got, "_CON") {
		t.Fatalf("expected _CON prefix, got %q", got)
	}
	if got := SafeName(`a<b>c:d/e\f|g?h*i.mp4`, ""); strings.ContainsAny(got, `<>:"/\|?*`) {
		t.Fatalf("forbidden chars remained: %q", got)
	}
	long := strings.Repeat("x", 220) + ".mkv"
	if got := SafeName(long, ""); len([]rune(got)) > 150 || !strings.HasSuffix(got, ".mkv") {
		t.Fatalf("bad truncation: len=%d val=%q", len([]rune(got)), got)
	}
}
