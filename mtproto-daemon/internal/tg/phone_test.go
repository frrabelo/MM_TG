package tg

import "testing"

func TestNormalizePhone(t *testing.T) {
	cases := []struct {
		in   string
		want string
		ok   bool
	}{
		{"(11) 98765-4321", "+5511987654321", true},
		{"+55 0 92 98123-4567", "+5592981234567", true},
		{"0014155550199", "+14155550199", true},
		{"11987654", "+11987654", true},
		{"1198765", "", false},
		{"+5511999", "", false},
	}
	for _, tc := range cases {
		got, err := NormalizePhone(tc.in)
		if tc.ok {
			if err != nil || got != tc.want {
				t.Fatalf("NormalizePhone(%q) = (%q, %v), want %q", tc.in, got, err, tc.want)
			}
		} else if err == nil {
			t.Fatalf("NormalizePhone(%q) expected error, got %q", tc.in, got)
		}
	}
}
