package tg

import "testing"

func TestParseTelegramLink(t *testing.T) {
	p1, err := ParseTelegramLink("https://t.me/c/1791125813/42/999")
	if err != nil {
		t.Fatal(err)
	}
	if !p1.IsPrivateID || p1.ChannelID != 1791125813 || p1.TopicID != 42 || p1.MessageID != 999 {
		t.Fatalf("unexpected parsed private link: %+v", p1)
	}

	p2, err := ParseTelegramLink("https://t.me/meu_forum/15")
	if err != nil {
		t.Fatal(err)
	}
	if p2.IsPrivateID || p2.Username != "meu_forum" || p2.TopicID != 15 {
		t.Fatalf("unexpected parsed public link: %+v", p2)
	}
}
