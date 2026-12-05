package clone

import (
	"context"
	"os/exec"
	"strconv"
	"strings"
	"time"
)

type VideoMetadata struct {
	ThumbnailPath string
	DurationSec   int
	UsedFallback  bool
}

// ExtractVideoMetadata invokes ffmpeg (-ss 00:00:01 -vframes 1) and ffprobe directly
// without any Python wrapper. Degrades gracefully if tools are absent in PATH/vendor.
func ExtractVideoMetadata(ctx context.Context, videoPath string) VideoMetadata {
	meta := VideoMetadata{}
	cctx, cancel := context.WithTimeout(ctx, 45*time.Second)
	defer cancel()

	ffprobePath, errProbe := exec.LookPath("ffprobe")
	if errProbe == nil {
		out, err := exec.CommandContext(cctx, ffprobePath,
			"-v", "error",
			"-show_entries", "format=duration",
			"-of", "default=noprint_wrappers=1:nokey=1",
			videoPath,
		).Output()
		if err == nil {
			if f, perr := strconv.ParseFloat(strings.TrimSpace(string(out)), 64); perr == nil && f > 0 {
				meta.DurationSec = int(f)
			}
		}
	} else {
		meta.UsedFallback = true
	}

	ffmpegPath, errFfmpeg := exec.LookPath("ffmpeg")
	if errFfmpeg == nil {
		thumbOut := videoPath + ".jpg"
		cmd := exec.CommandContext(cctx, ffmpegPath,
			"-v", "quiet",
			"-y",
			"-i", videoPath,
			"-ss", "00:00:01",
			"-vframes", "1",
			thumbOut,
		)
		if err := cmd.Run(); err == nil {
			meta.ThumbnailPath = thumbOut
		}
	} else {
		meta.UsedFallback = true
	}
	return meta
}
