package tg

import (
	"errors"
	"strings"
)

// NormalizePhone enforces the phone formatting contract preserved for MauMauGram TeleDisco:
// automatic +55 Brazil handling for 10/11 digits, removal of trunk '0' after +55, and >= 8 total digits.
func NormalizePhone(raw string) (string, error) {
	trimmed := strings.TrimSpace(raw)
	hasIntl := strings.HasPrefix(trimmed, "+") || strings.HasPrefix(trimmed, "00")

	var b strings.Builder
	for _, r := range trimmed {
		if r >= '0' && r <= '9' {
			b.WriteRune(r)
		}
	}
	d := b.String()
	if strings.HasPrefix(trimmed, "00") && len(d) >= 2 {
		d = d[2:]
	}
	if !hasIntl {
		d = strings.TrimLeft(d, "0")
		if len(d) == 10 || len(d) == 11 {
			d = "55" + d
		}
	}
	if strings.HasPrefix(d, "55") {
		rest := strings.TrimPrefix(d, "55")
		if strings.HasPrefix(rest, "0") {
			rest = strings.TrimPrefix(rest, "0")
		}
		if len(rest) != 10 && len(rest) != 11 {
			return "", errors.New("Número incompleto. Digite DDD + número, ex.: +55 11 90000-0000")
		}
		d = "55" + rest
	}
	if len(d) < 8 {
		return "", errors.New("Número de telefone muito curto.")
	}
	return "+" + d, nil
}
