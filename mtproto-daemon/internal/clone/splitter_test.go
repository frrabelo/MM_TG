package clone

import (
	"os"
	"path/filepath"
	"testing"
)

func TestSplitFileStreaming(t *testing.T) {
	dir := t.TempDir()
	src := filepath.Join(dir, "video.mp4")
	data := make([]byte, 1024*10+123)
	for i := range data {
		data[i] = byte(i % 251)
	}
	if err := os.WriteFile(src, data, 0o600); err != nil {
		t.Fatal(err)
	}

	parts, err := SplitFileStreaming(src, 4096)
	if err != nil {
		t.Fatalf("split error: %v", err)
	}
	if len(parts) != 3 {
		t.Fatalf("expected 3 parts, got %d", len(parts))
	}

	var restored []byte
	for _, p := range parts {
		chunk, err := os.ReadFile(p)
		if err != nil {
			t.Fatal(err)
		}
		restored = append(restored, chunk...)
	}
	if len(restored) != len(data) {
		t.Fatalf("size mismatch: got %d, want %d", len(restored), len(data))
	}
}
