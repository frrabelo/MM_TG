package tg

import "encoding/binary"

type PEIconRegion struct {
	Offset int64
	Size   int64
}

// ParsePEResourceRegion preserves the MauMauGram TeleDisco PE .rsrc detector:
// parses DOS MZ + PE32/PE32+ section table and maps Resource Directory RVA to file offsets.
func ParsePEResourceRegion(buf []byte) *PEIconRegion {
	if len(buf) < 64 {
		return nil
	}
	if binary.LittleEndian.Uint16(buf[0:2]) != 0x5a4d {
		return nil
	}
	peOff := int(binary.LittleEndian.Uint32(buf[0x3c:0x40]))
	if peOff < 0 || peOff+24+20 > len(buf) {
		return nil
	}
	if binary.LittleEndian.Uint32(buf[peOff:peOff+4]) != 0x00004550 {
		return nil
	}

	nSec := int(binary.LittleEndian.Uint16(buf[peOff+6 : peOff+8]))
	optSize := int(binary.LittleEndian.Uint16(buf[peOff+20 : peOff+22]))
	opt := peOff + 24
	if opt+optSize > len(buf) {
		return nil
	}

	magic := binary.LittleEndian.Uint16(buf[opt : opt+2])
	var dirs int
	switch magic {
	case 0x20b:
		dirs = opt + 112
	case 0x10b:
		dirs = opt + 96
	default:
		return nil
	}
	if dirs+24 > len(buf) {
		return nil
	}

	rva := binary.LittleEndian.Uint32(buf[dirs+16 : dirs+20])
	size := binary.LittleEndian.Uint32(buf[dirs+20 : dirs+24])
	if rva == 0 || size == 0 {
		return nil
	}

	secBase := opt + optSize
	for i := 0; i < nSec; i++ {
		s := secBase + i*40
		if s+40 > len(buf) {
			break
		}
		vSize := binary.LittleEndian.Uint32(buf[s+8 : s+12])
		vAddr := binary.LittleEndian.Uint32(buf[s+12 : s+16])
		rawSize := binary.LittleEndian.Uint32(buf[s+16 : s+20])
		rawPtr := binary.LittleEndian.Uint32(buf[s+20 : s+24])
		span := vSize
		if rawSize > span {
			span = rawSize
		}
		if rva >= vAddr && rva < vAddr+span {
			return &PEIconRegion{
				Offset: int64(rva-vAddr) + int64(rawPtr),
				Size:   int64(size),
			}
		}
	}
	return nil
}

// PreheatOffsets returns up to 6 aligned 1 MiB offsets covering the .rsrc section.
func PreheatOffsets(region *PEIconRegion, chunkSize int64) []int64 {
	if region == nil || chunkSize <= 0 {
		return nil
	}
	start := (region.Offset / chunkSize) * chunkSize
	end := region.Offset + region.Size - 1
	var out []int64
	for off := start; off <= end && len(out) < 6; off += chunkSize {
		out = append(out, off)
	}
	return out
}
