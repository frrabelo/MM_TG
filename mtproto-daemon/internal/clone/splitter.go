package clone

import (
	"fmt"
	"io"
	"os"
)

const DefaultStreamCopyBuffer = 4 * 1024 * 1024 // <= 4 MiB fixed RAM window (fixes Vini1 2000 MiB RAM spike)

// SplitFileStreaming splits srcPath into sequential .part000, .part001 files using constant <= 4 MiB RAM.
func SplitFileStreaming(srcPath string, splitBytes int64) ([]string, error) {
	if splitBytes <= 0 {
		return nil, fmt.Errorf("invalid splitBytes: %d", splitBytes)
	}
	info, err := os.Stat(srcPath)
	if err != nil {
		return nil, err
	}
	if info.Size() <= splitBytes {
		return []string{srcPath}, nil
	}

	in, err := os.Open(srcPath)
	if err != nil {
		return nil, err
	}
	defer in.Close()

	buf := make([]byte, DefaultStreamCopyBuffer)
	var parts []string
	idx := 0
	remaining := info.Size()

	cleanupOnErr := func() {
		for _, p := range parts {
			_ = os.Remove(p)
		}
	}

	for remaining > 0 {
		partPath := fmt.Sprintf("%s.part%03d", srcPath, idx)
		out, err := os.Create(partPath)
		if err != nil {
			cleanupOnErr()
			return nil, err
		}
		parts = append(parts, partPath)

		target := splitBytes
		if remaining < target {
			target = remaining
		}

		copied, copyErr := io.CopyBuffer(out, io.LimitReader(in, target), buf)
		closeErr := out.Close()
		if copyErr != nil {
			cleanupOnErr()
			return nil, copyErr
		}
		if closeErr != nil {
			cleanupOnErr()
			return nil, closeErr
		}
		if copied == 0 {
			break
		}
		remaining -= copied
		idx++
	}
	return parts, nil
}
