package ui

import (
	_ "embed"
	"os"
	"path/filepath"
)

// fallbackAppIcon keeps previews and older packages working before the new asset
// is deployed beside the executable.
//
//go:embed assets/app-icon.png
var fallbackAppIcon []byte

// AppIcon prefers the N.E.K.O asset shipped beside the executable. The embedded
// image is only a compatibility fallback for development previews/old packages.
func AppIcon() []byte {
	var candidates []string
	if exe, err := os.Executable(); err == nil {
		dir := filepath.Dir(exe)
		candidates = append(candidates,
			filepath.Join(dir, "NekoControlCenter.png"),
			filepath.Join(dir, "app-icon.png"),
			filepath.Join(dir, "..", "..", "Assets", "NekoControlCenter.png"),
		)
	}
	if wd, err := os.Getwd(); err == nil {
		candidates = append(candidates,
			filepath.Join(wd, "NekoControlCenter.png"),
			filepath.Join(wd, "Assets", "NekoControlCenter.png"),
		)
	}
	for _, path := range candidates {
		if b, err := os.ReadFile(path); err == nil && len(b) > 0 {
			return b
		}
	}
	return fallbackAppIcon
}
