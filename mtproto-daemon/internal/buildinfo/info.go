package buildinfo

import (
	"os"
	"regexp"
	"strconv"
)

// Injected via -ldflags="-X maumaugram/mtproto/internal/buildinfo.Version=..."
var (
	Version        = "1.0.0"
	Commit         = "dev"
	EmbeddedAPIID  = ""
	EmbeddedHash   = ""
)

var (
	rxAPIID   = regexp.MustCompile(`^\d+$`)
	rxAPIHash = regexp.MustCompile(`^[a-fA-F0-9]{32}$`)
)

// ResolveAPICredentials resolves Telegram App credentials strictly validating format:
// 1. Explicit runtime parameters (from OS Vault), 2. Env overrides, 3. CI build-time injection.
func ResolveAPICredentials(vaultID int, vaultHash string) (int, string, bool) {
	if vaultID > 0 && rxAPIHash.MatchString(vaultHash) {
		return vaultID, vaultHash, true
	}
	if envID := os.Getenv("TELEDISCO_API_ID"); envID != "" {
		if envHash := os.Getenv("TELEDISCO_API_HASH"); envHash != "" {
			if rxAPIID.MatchString(envID) && rxAPIHash.MatchString(envHash) {
				if parsed, err := strconv.Atoi(envID); err == nil && parsed > 0 {
					return parsed, envHash, true
				}
			}
		}
	}
	if rxAPIID.MatchString(EmbeddedAPIID) && rxAPIHash.MatchString(EmbeddedHash) {
		if parsed, err := strconv.Atoi(EmbeddedAPIID); err == nil && parsed > 0 {
			return parsed, EmbeddedHash, true
		}
	}
	return 0, "", false
}
