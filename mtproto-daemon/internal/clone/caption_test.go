package clone

import (
	"strings"
	"testing"
	"unicode/utf8"
)

func TestBuildCaption_CallbackSafetyAndTruncation(t *testing.T) {
	buttons := []InlineButtonLink{
		{Text: "Ver Menu", URL: ""},
		{Text: "Site Oficial", URL: "https://example.org"},
	}
	out := BuildCaption("Conteudo base", buttons, []string{"https://docs.example.org"}, CaptionOptions{
		Truncate1024:       true,
		ExtractInlineLinks: true,
		ExtractTextLinks:   true,
		CustomCaption:      "[Cabecalho]",
	})
	if strings.Contains(out, "Ver Menu") {
		t.Fatalf("expected non-URL button to be skipped safely: %s", out)
	}
	if !strings.Contains(out, "Site Oficial (https://example.org)") {
		t.Fatalf("missing button link: %s", out)
	}
	if !strings.Contains(out, "https://docs.example.org") {
		t.Fatalf("missing text_link: %s", out)
	}

	long := strings.Repeat("a", 1200)
	trunc := BuildCaption(long, nil, nil, CaptionOptions{Truncate1024: true})
	if utf8.RuneCountInString(trunc) != 1024 || !strings.HasSuffix(trunc, "...") {
		t.Fatalf("unexpected truncation len=%d", utf8.RuneCountInString(trunc))
	}
}
