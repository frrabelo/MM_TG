package clone

import (
	"fmt"
	"strings"
	"unicode/utf8"
)

type InlineButtonLink struct {
	Text string
	URL  string
}

// BuildCaption consolidates Picasso truncation (1024 chars) and Vini1/Vini3 link enrichment
// while gracefully skipping buttons without URLs (fixing forward_module.py callback_data crash).
func BuildCaption(baseText string, buttons []InlineButtonLink, textLinks []string, opts CaptionOptions) string {
	var parts []string
	if custom := strings.TrimSpace(opts.CustomCaption); custom != "" {
		parts = append(parts, custom)
	}
	if base := strings.TrimSpace(baseText); base != "" {
		parts = append(parts, base)
	}
	if opts.ExtractInlineLinks {
		var btnLines []string
		for _, b := range buttons {
			if strings.TrimSpace(b.URL) == "" {
				continue // Fix BUG-V1-03: ignore callback_data / non-URL inline buttons cleanly
			}
			label := strings.TrimSpace(b.Text)
			if label == "" {
				label = "Link"
			}
			btnLines = append(btnLines, fmt.Sprintf("%s (%s)", label, strings.TrimSpace(b.URL)))
		}
		if len(btnLines) > 0 {
			parts = append(parts, strings.Join(btnLines, "\n"))
		}
	}
	if opts.ExtractTextLinks && len(textLinks) > 0 {
		var cleanLinks []string
		for _, l := range textLinks {
			if t := strings.TrimSpace(l); t != "" {
				cleanLinks = append(cleanLinks, t)
			}
		}
		if len(cleanLinks) > 0 {
			parts = append(parts, strings.Join(cleanLinks, "\n"))
		}
	}

	joined := strings.Join(parts, "\n\n")
	if opts.Truncate1024 && utf8.RuneCountInString(joined) > 1024 {
		runes := []rune(joined)
		return string(runes[:1021]) + "..."
	}
	return joined
}
