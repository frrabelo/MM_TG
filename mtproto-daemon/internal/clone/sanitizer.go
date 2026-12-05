package clone

import (
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strings"
)

var (
	rxUnsafeChars = regexp.MustCompile(`[<>:"/\\|?*\x00-\x1f]+`)
	rxMultiSpace  = regexp.MustCompile(`\s+`)
	rxReservedWin = regexp.MustCompile(`(?i)^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$`)
)

// SafeName implements the cross-platform Windows+Linux filename sanitizer preserved from Xerife TeleDisco:
// eliminates forbidden characters, Windows reserved device names, and trims safely to 150 runes preserving extension.
func SafeName(raw string, fallback string) string {
	if strings.TrimSpace(fallback) == "" {
		fallback = "sem_nome"
	}
	clean := rxUnsafeChars.ReplaceAllString(raw, "_")
	clean = rxMultiSpace.ReplaceAllString(clean, " ")
	clean = strings.TrimSpace(clean)
	clean = strings.TrimRight(clean, ". ")
	if clean == "" {
		clean = fallback
	}

	ext := filepath.Ext(clean)
	if len([]rune(ext)) > 12 {
		ext = ""
	}
	stem := strings.TrimSuffix(clean, ext)
	if rxReservedWin.MatchString(stem) {
		stem = "_" + stem
	}

	maxStem := 150 - len([]rune(ext))
	if maxStem < 1 {
		maxStem = 1
	}
	stemRunes := []rune(stem)
	if len(stemRunes) > maxStem {
		stem = strings.TrimRight(string(stemRunes[:maxStem]), ". ")
	}
	if stem == "" {
		stem = fallback
	}
	return stem + ext
}

// RenameSequential renames downloaded files ordered by modification time as 001_<name>, 002_<name>...
func RenameSequential(dir string) (int, error) {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return 0, err
	}
	type item struct {
		name string
		ts   int64
	}
	var list []item
	for _, e := range entries {
		if e.IsDir() {
			continue
		}
		info, err := e.Info()
		if err != nil {
			continue
		}
		list = append(list, item{name: e.Name(), ts: info.ModTime().UnixNano()})
	}
	sort.Slice(list, func(i, j int) bool {
		if list[i].ts == list[j].ts {
			return list[i].name < list[j].name
		}
		return list[i].ts < list[j].ts
	})

	count := 0
	for idx, it := range list {
		normalized := strings.ReplaceAll(it.name, "_", " ")
		newName := fmt.Sprintf("%03d_%s", idx+1, normalized)
		oldP := filepath.Join(dir, it.name)
		newP := filepath.Join(dir, newName)
		if oldP != newP {
			if err := os.Rename(oldP, newP); err == nil {
				count++
			}
		}
	}
	return count, nil
}
