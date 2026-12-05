package tg

import (
	"encoding/binary"
	"testing"
)

func TestParsePEResourceRegion_PE32Plus(t *testing.T) {
	buf := make([]byte, 512)
	binary.LittleEndian.PutUint16(buf[0:2], 0x5a4d)
	binary.LittleEndian.PutUint32(buf[0x3c:0x40], 0x80)
	pe := 0x80
	binary.LittleEndian.PutUint32(buf[pe:pe+4], 0x00004550)
	binary.LittleEndian.PutUint16(buf[pe+6:pe+8], 1)     // nSec
	binary.LittleEndian.PutUint16(buf[pe+20:pe+22], 240) // optSize
	opt := pe + 24
	binary.LittleEndian.PutUint16(buf[opt:opt+2], 0x20b) // PE32+
	dirs := opt + 112
	binary.LittleEndian.PutUint32(buf[dirs+16:dirs+20], 0x3000) // rsrc RVA
	binary.LittleEndian.PutUint32(buf[dirs+20:dirs+24], 4096)   // rsrc Size
	sec := opt + 240
	binary.LittleEndian.PutUint32(buf[sec+8:sec+12], 0x2000)  // vSize
	binary.LittleEndian.PutUint32(buf[sec+12:sec+16], 0x2000) // vAddr
	binary.LittleEndian.PutUint32(buf[sec+16:sec+20], 0x2000) // rawSize
	binary.LittleEndian.PutUint32(buf[sec+20:sec+24], 0x400)  // rawPtr

	reg := ParsePEResourceRegion(buf)
	if reg == nil {
		t.Fatal("expected parsed region")
	}
	// (0x3000 - 0x2000) + 0x400 = 0x1400 (5120)
	if reg.Offset != 0x1400 || reg.Size != 4096 {
		t.Fatalf("unexpected region: %+v", reg)
	}
}
