//go:build windows

package main

import (
	"fmt"
	"testing"
	"time"

	"golang.org/x/sys/windows"
)

func TestSingleInstanceSupportsNewAndLegacyOwners(t *testing.T) {
	data := fmt.Sprintf("C:\\NekoControlCenter-Test\\%d", time.Now().UnixNano())
	if !acquireSingleInstance(data) {
		t.Fatal("first owner must acquire the guard")
	}
	if acquireSingleInstance(data) {
		t.Fatal("a second new owner must be rejected")
	}
	releaseSingleInstance()
	if !acquireSingleInstance(data) {
		t.Fatal("the guard must be reusable after release")
	}
	releaseSingleInstance()

	key := sanitizeMutexKey(data)
	legacy, err := windows.UTF16PtrFromString("Local.DotIsle.Center." + key)
	if err != nil {
		t.Fatal(err)
	}
	h, err := windows.CreateMutex(nil, false, legacy)
	if err != nil && err != windows.ERROR_ALREADY_EXISTS {
		t.Fatal(err)
	}
	defer windows.CloseHandle(h)
	if acquireSingleInstance(data) {
		t.Fatal("a legacy center must still block a duplicate new center")
	}
}
