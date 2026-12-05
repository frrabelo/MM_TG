package ipc

import (
	"encoding/binary"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"sync"
)

const (
	FrameControlReq  byte = 1
	FrameControlResp byte = 2
	FrameChunkData   byte = 3
	FrameTelemetry   byte = 4
)

type Request struct {
	ID      string          `json:"id"`
	Token   string          `json:"token"`
	Method  string          `json:"method"`
	Payload json.RawMessage `json:"payload,omitempty"`
}

type Response struct {
	ID      string `json:"id"`
	OK      bool   `json:"ok"`
	Error   string `json:"error,omitempty"`
	Code    string `json:"code,omitempty"`
	Payload any    `json:"payload,omitempty"`
	// Binary payload optional for ReadRange chunks (sent out-of-band as FrameChunkData or inline base64-free stream)
}

type FramedConn struct {
	conn net.Conn
	wmu  sync.Mutex
}

func NewFramedConn(c net.Conn) *FramedConn {
	return &FramedConn{conn: c}
}

func (f *FramedConn) Close() error {
	return f.conn.Close()
}

func (f *FramedConn) ReadFrame() (byte, []byte, error) {
	var header [5]byte
	if _, err := io.ReadFull(f.conn, header[:]); err != nil {
		return 0, nil, err
	}
	n := binary.BigEndian.Uint32(header[:4])
	if n > 32*1024*1024 {
		return 0, nil, fmt.Errorf("frame too large: %d bytes", n)
	}
	kind := header[4]
	buf := make([]byte, n)
	if n > 0 {
		if _, err := io.ReadFull(f.conn, buf); err != nil {
			return 0, nil, err
		}
	}
	return kind, buf, nil
}

func (f *FramedConn) WriteFrame(kind byte, data []byte) error {
	f.wmu.Lock()
	defer f.wmu.Unlock()

	var header [5]byte
	binary.BigEndian.PutUint32(header[:4], uint32(len(data)))
	header[4] = kind
	if _, err := f.conn.Write(header[:]); err != nil {
		return err
	}
	if len(data) > 0 {
		_, err := f.conn.Write(data)
		return err
	}
	return nil
}

func (f *FramedConn) WriteJSON(kind byte, v any) error {
	b, err := json.Marshal(v)
	if err != nil {
		return err
	}
	return f.WriteFrame(kind, b)
}
