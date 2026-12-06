package ui

import (
	"reflect"
	"testing"
)

func TestIslandStringSliceReadsNativeArraysAndLegacyString(t *testing.T) {
	tests := []struct {
		name  string
		value any
		want  []string
	}{
		{name: "native JSON array", value: []any{"Netease", 42, " qqmusic ", "NETEASE"}, want: []string{"Netease", "qqmusic"}},
		{name: "string slice", value: []string{"Netease", "QQMusic"}, want: []string{"Netease", "QQMusic"}},
		{name: "legacy semicolon string", value: " Netease ;QQMusic;; ", want: []string{"Netease", "QQMusic"}},
		{name: "missing", value: nil, want: nil},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			a := &App{State: map[string]any{"settings": map[string]any{"SelectedSources": test.value}}}
			if got := a.islandStringSlice("SelectedSources"); !reflect.DeepEqual(got, test.want) {
				t.Fatalf("islandStringSlice() = %#v, want %#v", got, test.want)
			}
		})
	}
}

func TestSelectedPlayerMatchUsesExactFoldedID(t *testing.T) {
	selected := []string{"Netease", "QQMusic"}
	if !containsStringFold(selected, "qqmusic") {
		t.Fatal("case-insensitive exact player id did not match")
	}
	for _, id := range []string{"Music", "QQ", "NeteaseMusic", "CloudMusic"} {
		if containsStringFold(selected, id) {
			t.Fatalf("partial player id %q unexpectedly matched", id)
		}
	}
}

func TestTogglePlayerPreservesNativeArraySelections(t *testing.T) {
	a := &App{State: map[string]any{"settings": map[string]any{"SelectedSources": []any{"Netease", "QQMusic"}}}}
	var commands []map[string]any
	a.onCommand = func(name string, value any) {
		if name == "update" {
			commands = append(commands, value.(map[string]any))
		}
	}
	toggle := func(id string, want []string) {
		t.Helper()
		a.togglePlayer(id)
		last := commands[len(commands)-1]
		if last["key"] != "SelectedSources" || !reflect.DeepEqual(last["value"], want) {
			t.Fatalf("togglePlayer(%q) wrote %#v, want %#v", id, last, want)
		}
		if got := a.islandStringSlice("SelectedSources"); !reflect.DeepEqual(got, want) {
			t.Fatalf("togglePlayer(%q) optimistic state = %#v, want %#v", id, got, want)
		}
	}
	toggle("Kugou", []string{"Netease", "QQMusic", "Kugou"})
	toggle("qqmusic", []string{"Netease", "Kugou"})
	toggle("netease", []string{"Kugou"})
}
