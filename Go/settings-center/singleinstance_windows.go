//go:build windows

// Single-instance guard for the control center window: a named mutex keyed by the
// data directory. A second launch simply exits; the island re-opens the running
// window through pendingPage.
package main

import (
	"golang.org/x/sys/windows"
)

var singleInstanceHandles []windows.Handle

func acquireSingleInstance(data string) bool {
	key := sanitizeMutexKey(data)
	for _, name := range []string{
		`Local\NekoControlCenter.Center.` + key,
		"Local.DotIsle.Center." + key,
	} {
		p, err := windows.UTF16PtrFromString(name)
		if err != nil {
			releaseSingleInstance()
			return true // unusable name: run without the guard rather than not at all
		}
		h, err := windows.CreateMutex(nil, false, p)
		if err == nil {
			singleInstanceHandles = append(singleInstanceHandles, h)
			continue
		}
		if err == windows.ERROR_ALREADY_EXISTS {
			windows.CloseHandle(h)
		}
		releaseSingleInstance()
		return false
	}
	return true
}

func releaseSingleInstance() {
	for _, h := range singleInstanceHandles {
		windows.CloseHandle(h)
	}
	singleInstanceHandles = nil
}

func sanitizeMutexKey(data string) string {
	out := make([]rune, 0, len(data))
	for _, r := range data {
		switch {
		case r >= 'A' && r <= 'Z':
			out = append(out, r+'a'-'A')
		case (r >= 'a' && r <= 'z') || (r >= '0' && r <= '9'):
			out = append(out, r)
		default:
			out = append(out, '-')
		}
	}
	return string(out)
}

// centerShowEvent is signalled by a second launch so the running center raises its
// existing window instead of the process silently disappearing.
func centerShowEvent(data string) string {
	return "Local.DotIsle.Center.Show." + sanitizeMutexKey(data)
}

func centerShowEvents(data string) []string {
	key := sanitizeMutexKey(data)
	return []string{
		`Local\NekoControlCenter.Center.Show.` + key,
		"Local.DotIsle.Center.Show." + key,
	}
}

func signalCenterShow(data string) {
	for _, name := range centerShowEvents(data) {
		p, err := windows.UTF16PtrFromString(name)
		if err != nil {
			continue
		}
		h, err := windows.CreateEvent(nil, 0, 0, p)
		// ERROR_ALREADY_EXISTS is the normal case: the resident center created the
		// event first, and CreateEvent still returns a usable handle to it.
		if err != nil && err != windows.ERROR_ALREADY_EXISTS {
			continue
		}
		_ = windows.SetEvent(h)
		windows.CloseHandle(h)
	}
}

// watchCenterShow raises the window whenever another launch targets this data dir.
func watchCenterShow(data string, show func()) {
	for _, name := range centerShowEvents(data) {
		p, err := windows.UTF16PtrFromString(name)
		if err != nil {
			continue
		}
		h, err := windows.CreateEvent(nil, 0, 0, p)
		if err != nil && err != windows.ERROR_ALREADY_EXISTS {
			continue
		}
		go func(handle windows.Handle) {
			defer windows.CloseHandle(handle)
			for {
				event, err := windows.WaitForSingleObject(handle, windows.INFINITE)
				if err != nil || event != uint32(windows.WAIT_OBJECT_0) {
					return
				}
				show()
			}
		}(h)
	}
}
