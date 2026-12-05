//go:build windows

package ipc

import (
	"net"

	"github.com/Microsoft/go-winio"
)

func ListenEndpoint(endpoint string) (net.Listener, error) {
	cfg := &winio.PipeConfig{
		SecurityDescriptor: "",
		MessageMode:        false,
		InputBufferSize:    1024 * 1024,
		OutputBufferSize:   1024 * 1024,
	}
	return winio.ListenPipe(endpoint, cfg)
}
