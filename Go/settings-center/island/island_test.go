//go:build windows

package island

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"golang.org/x/sys/windows"
)

// Regression: the alive check used to treat WAIT_OBJECT_0 (process exited) as
// alive, so the pump worker quit after its first snapshot and the UI froze.
func TestProcessAliveSelfAndDeadChild(t *testing.T) {
	if !processAlive(uint32(os.Getpid())) {
		t.Fatal("current process must be reported alive")
	}
	cmd := exec.Command("cmd", "/c", "exit 0")
	if err := cmd.Run(); err != nil {
		t.Fatal(err)
	}
	if processAlive(uint32(cmd.ProcessState.Pid())) {
		t.Fatal("exited child must be reported dead")
	}
}

func testPipeName(t *testing.T) string {
	t.Helper()
	name := fmt.Sprintf("LyricIsland.Native.Settings.test.islandgo-%d-%d", os.Getpid(), time.Now().UnixNano())
	t.Setenv("LYRICISLAND_TEST_PIPE", name)
	return `\\.\pipe\` + name
}

func createTestPipe(t *testing.T, name string) windows.Handle {
	t.Helper()
	p, err := windows.UTF16PtrFromString(name)
	if err != nil {
		t.Fatal(err)
	}
	h, err := windows.CreateNamedPipe(p, windows.PIPE_ACCESS_DUPLEX,
		windows.PIPE_TYPE_BYTE|windows.PIPE_READMODE_BYTE|windows.PIPE_WAIT, 1, 4096, 4096, 0, nil)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { windows.CloseHandle(h) })
	return h
}

// Regression: a non-overlapped pipe handle ignores SetReadDeadline on Windows, so a
// server that accepts but never replies used to block the pump forever.
func TestSilentPipeServerReadTimesOut(t *testing.T) {
	name := testPipeName(t)
	h := createTestPipe(t, name)
	go func() {
		_ = windows.ConnectNamedPipe(h, nil)
		time.Sleep(2 * time.Second)
	}()
	old := pipeReadTimeout
	pipeReadTimeout = 300 * time.Millisecond
	defer func() { pipeReadTimeout = old }()
	start := time.Now()
	_, delivered, err := tryPipe("state", nil)
	if err == nil {
		t.Fatal("expected a timeout error from the silent server")
	}
	if !delivered {
		t.Fatal("the request line should have been delivered")
	}
	if time.Since(start) > 3*time.Second {
		t.Fatal("read blocked past the deadline")
	}
}

func TestEchoPipeRoundTripOverlapped(t *testing.T) {
	name := testPipeName(t)
	h := createTestPipe(t, name)
	go func() {
		if err := windows.ConnectNamedPipe(h, nil); err != nil && err != windows.ERROR_PIPE_CONNECTED {
			return
		}
		buf := make([]byte, 4096)
		var n uint32
		if windows.ReadFile(h, buf, &n, nil) != nil {
			return
		}
		resp := []byte("{\"success\":true,\"echo\":1}\n")
		var written uint32
		if windows.WriteFile(h, resp, &written, nil) != nil {
			return
		}
		_ = windows.FlushFileBuffers(h)
		_ = windows.DisconnectNamedPipe(h)
	}()
	out, delivered, err := tryPipe("state", nil)
	if err != nil || !delivered {
		t.Fatalf("round trip failed: delivered=%v err=%v", delivered, err)
	}
	if out["success"] != true {
		t.Fatalf("unexpected reply: %v", out)
	}
}

func TestEachPipeCandidateGetsItsOwnConnectTimeout(t *testing.T) {
	first := fmt.Sprintf("LyricIsland.Native.Settings.test.missing-%d", time.Now().UnixNano())
	second := fmt.Sprintf("LyricIsland.Native.Settings.test.delayed-%d", time.Now().UnixNano())
	h := createTestPipe(t, `\\.\pipe\`+second)
	old := pipeConnectTimeout
	pipeConnectTimeout = 120 * time.Millisecond
	t.Cleanup(func() { pipeConnectTimeout = old; setActivePipe("") })
	delay := 2 * pipeConnectTimeout
	time.AfterFunc(delay, func() {
		if err := windows.ConnectNamedPipe(h, nil); err != nil && err != windows.ERROR_PIPE_CONNECTED {
			return
		}
		buf := make([]byte, 4096)
		var read uint32
		if windows.ReadFile(h, buf, &read, nil) != nil {
			return
		}
		response := []byte("{\"success\":true}\n")
		var written uint32
		_ = windows.WriteFile(h, response, &written, nil)
	})
	out, delivered, err := tryPipeCandidates("state", nil, []string{first, second})
	if err != nil || !delivered {
		t.Fatalf("second candidate lost its independent timeout: delivered=%v err=%v", delivered, err)
	}
	if out["success"] != true {
		t.Fatalf("unexpected reply: %v", out)
	}
}

// The same deadline must cover writes: a connected server which stops reading
// can otherwise block before the client ever reaches its bounded reply read.
func TestSilentPipeServerWriteTimesOut(t *testing.T) {
	name := testPipeName(t)
	h := createTestPipe(t, name)
	go func() {
		_ = windows.ConnectNamedPipe(h, nil)
		time.Sleep(2 * time.Second)
	}()
	old := pipeReadTimeout
	pipeReadTimeout = 300 * time.Millisecond
	defer func() { pipeReadTimeout = old }()
	start := time.Now()
	_, _, err := tryPipe("update", map[string]any{"payload": strings.Repeat("x", 8<<20)})
	if !os.IsTimeout(err) {
		t.Fatalf("expected a write timeout, got %v", err)
	}
	if time.Since(start) > 3*time.Second {
		t.Fatal("write blocked past its deadline")
	}
}

// Portable runtimes share the default pipe; a center must only follow the island
// that owns its data directory or every leftover center opens a window.
func TestSameDataDirNormalizesPortablePaths(t *testing.T) {
	for _, pair := range [][2]string{
		{`C:\Users\A\DotIsle\Data\`, `c:/users/a/dotisle/data`},
		{`D:\Apps\DotIsle\Data`, `D:\Apps\DotIsle\Data\`},
	} {
		if !SameDataDir(pair[0], pair[1]) {
			t.Fatalf("same directory rejected: %q vs %q", pair[0], pair[1])
		}
	}
	for _, pair := range [][2]string{
		{`C:\Users\A\DotIsle\Data`, `C:\Users\A\DotIsle\Data2`},
		{`C:\Users\A\Data`, `D:\Users\A\Data`},
	} {
		if SameDataDir(pair[0], pair[1]) {
			t.Fatalf("different directories accepted: %q vs %q", pair[0], pair[1])
		}
	}
}

func TestDefaultDataDirNeverAdoptsLegacyProfile(t *testing.T) {
	root := t.TempDir()
	oldPath := root + `\DotIsle\V3`
	newPath := root + `\NekoControlCenter\V3`
	if got := defaultDataDir(root); got != newPath {
		t.Fatalf("missing profiles must use the isolated new path: %q", got)
	}
	if err := os.MkdirAll(oldPath, 0o700); err != nil {
		t.Fatal(err)
	}
	if got := defaultDataDir(root); got != newPath {
		t.Fatalf("legacy profile must map to the isolated new path: %q", got)
	}
	if got := defaultDataDir(root); got != newPath {
		t.Fatalf("legacy profile must not redirect the new identity: %q", got)
	}
	if err := os.MkdirAll(newPath, 0o700); err != nil {
		t.Fatal(err)
	}
	if got := defaultDataDir(root); got != newPath {
		t.Fatalf("existing new profile must win: %q", got)
	}
}

func TestTransportIdentityCompatibility(t *testing.T) {
	t.Setenv("LYRICISLAND_TEST_PIPE", "")
	setActivePipe("")
	t.Cleanup(func() { setActivePipe("") })
	if got := pipeName(); got != "NekoControlCenter.Native.Settings.v1" {
		t.Fatalf("unexpected default pipe: %q", got)
	}
	if got := wakeName(); got != `Local\NekoControlCenter.SettingsWake.NekoControlCenter.Native.Settings.v1` {
		t.Fatalf("unexpected default wake event: %q", got)
	}
	setActivePipe("LyricIsland.Native.Settings.v1")
	if got := wakeName(); got != `Local\DotIsle.SettingsWake.LyricIsland.Native.Settings.v1` {
		t.Fatalf("legacy island must keep its wake event: %q", got)
	}
}

func TestDataDirFlagAndEnvironmentStillWin(t *testing.T) {
	root := t.TempDir()
	t.Setenv("LYRICISLAND_NATIVE_DATA", filepath.Join(root, "env"))
	if got := DataDir(filepath.Join(root, "flag")); got != filepath.Join(root, "flag") {
		t.Fatalf("flag must win: %q", got)
	}
	if got := DataDir(""); got != filepath.Join(root, "env") {
		t.Fatalf("environment must win: %q", got)
	}
}
