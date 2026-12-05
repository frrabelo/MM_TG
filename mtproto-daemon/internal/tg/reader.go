package tg

import (
	"context"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"github.com/gotd/td/telegram/uploader"
	"github.com/gotd/td/tg"
	"github.com/gotd/td/tgerr"
)

const ChunkSizeBytes = 1024 * 1024 // 1 MiB aligned MTProto chunk size

type UploadedMedia struct {
	MsgID int   `json:"msg_id"`
	Size  int64 `json:"size"`
}

func (s *Service) getFreshMessage(ctx context.Context, ref PeerRef, msgID int, forceFresh bool) (*tg.Message, error) {
	cacheKey := fmt.Sprintf("%s:%d:%d", ref.Type, ref.ID, msgID)
	if !forceFresh {
		s.msgCacheMu.RLock()
		c, ok := s.msgCache[cacheKey]
		s.msgCacheMu.RUnlock()
		if ok && time.Now().Before(c.expiresAt) {
			return c.msg, nil
		}
	}

	var msgs []tg.MessageClass
	if ref.Type == "channel" || ref.Type == "forum" || ref.Type == "supergroup" {
		res, err := s.API().ChannelsGetMessages(ctx, &tg.ChannelsGetMessagesRequest{
			Channel: &tg.InputChannel{ChannelID: ref.ID, AccessHash: ref.AccessHash},
			ID:      []tg.InputMessageClass{&tg.InputMessageID{ID: msgID}},
		})
		if err != nil {
			return nil, err
		}
		switch r := res.(type) {
		case *tg.MessagesChannelMessages:
			msgs = r.Messages
		case *tg.MessagesMessages:
			msgs = r.Messages
		case *tg.MessagesMessagesSlice:
			msgs = r.Messages
		}
	} else {
		res, err := s.API().MessagesGetMessages(ctx, []tg.InputMessageClass{&tg.InputMessageID{ID: msgID}})
		if err != nil {
			return nil, err
		}
		switch r := res.(type) {
		case *tg.MessagesMessages:
			msgs = r.Messages
		case *tg.MessagesMessagesSlice:
			msgs = r.Messages
		case *tg.MessagesChannelMessages:
			msgs = r.Messages
		}
	}

	for _, mc := range msgs {
		if m, ok := mc.(*tg.Message); ok && m.Media != nil {
			s.msgCacheMu.Lock()
			s.msgCache[cacheKey] = cachedMessage{msg: m, expiresAt: time.Now().Add(30 * time.Minute)}
			s.msgCacheMu.Unlock()
			return m, nil
		}
	}
	return nil, os.ErrNotExist
}

func ExtractMediaLocation(msg *tg.Message) (tg.InputFileLocationClass, int64, error) {
	if msg == nil || msg.Media == nil {
		return nil, 0, os.ErrNotExist
	}
	switch md := msg.Media.(type) {
	case *tg.MessageMediaDocument:
		doc, ok := md.Document.(*tg.Document)
		if !ok {
			return nil, 0, os.ErrNotExist
		}
		return &tg.InputDocumentFileLocation{
			ID:            doc.ID,
			AccessHash:    doc.AccessHash,
			FileReference: doc.FileReference,
		}, doc.Size, nil
	case *tg.MessageMediaPhoto:
		ph, ok := md.Photo.(*tg.Photo)
		if !ok {
			return nil, 0, os.ErrNotExist
		}
		var bestSize string
		var bestBytes int
		for _, sz := range ph.Sizes {
			switch p := sz.(type) {
			case *tg.PhotoSize:
				if p.Size > bestBytes {
					bestBytes = p.Size
					bestSize = p.Type
				}
			case *tg.PhotoSizeProgressive:
				if len(p.Sizes) > 0 && p.Sizes[len(p.Sizes)-1] > bestBytes {
					bestBytes = p.Sizes[len(p.Sizes)-1]
					bestSize = p.Type
				}
			}
		}
		if bestSize == "" {
			bestSize = "x"
		}
		return &tg.InputPhotoFileLocation{
			ID:            ph.ID,
			AccessHash:    ph.AccessHash,
			FileReference: ph.FileReference,
			ThumbSize:     bestSize,
		}, int64(bestBytes), nil
	default:
		return nil, 0, os.ErrNotExist
	}
}

func (s *Service) getChunkResilient(ctx context.Context, ref PeerRef, msgID int, offset int64, limit int) ([]byte, error) {
	var forceFresh bool
	var targetDC int
	for attempt := 0; attempt < 5; attempt++ {
		msg, err := s.getFreshMessage(ctx, ref, msgID, forceFresh)
		forceFresh = false
		if err != nil {
			if errors.Is(err, os.ErrNotExist) {
				return nil, err
			}
			time.Sleep(time.Duration(500*(attempt+1)) * time.Millisecond)
			continue
		}

		loc, _, err := ExtractMediaLocation(msg)
		if err != nil {
			return nil, err
		}

		rawClient := s.API()
		if targetDC > 0 {
			if dcInvoker, dcErr := s.Client().DC(ctx, targetDC, 1); dcErr == nil {
				defer dcInvoker.Close()
				rawClient = tg.NewClient(dcInvoker)
			}
		}
		fileRes, err := rawClient.UploadGetFile(ctx, &tg.UploadGetFileRequest{
			Location: loc,
			Offset:   offset,
			Limit:    limit,
		})
		if err == nil {
			if f, ok := fileRes.(*tg.UploadFile); ok {
				return f.Bytes, nil
			}
			return nil, fmt.Errorf("resposta inesperada de UploadGetFile (%T)", fileRes)
		}

		if d, ok := tgerr.AsFloodWait(err); ok {
			wait := d
			if wait > 30*time.Second {
				wait = 30 * time.Second
			}
			select {
			case <-ctx.Done():
				return nil, ctx.Err()
			case <-time.After(wait):
			}
			continue
		}
		if strings.Contains(err.Error(), "FILE_REFERENCE") {
			forceFresh = true
			continue
		}
		var rpcErr *tgerr.Error
		if errors.As(err, &rpcErr) && strings.HasPrefix(rpcErr.Message, "FILE_MIGRATE_") {
			var dc int
			_, _ = fmt.Sscanf(rpcErr.Message, "FILE_MIGRATE_%d", &dc)
			if dc > 0 {
				targetDC = dc
				continue
			}
		}
		time.Sleep(time.Duration(500*(attempt+1)) * time.Millisecond)
	}
	return nil, fmt.Errorf("falha apos 5 tentativas ao ler chunk msg=%d off=%d", msgID, offset)
}

// ReadRange streams exact byte range [start, end] using MauMauGram adaptive concurrency:
// 1 chunk for initial header probe, expanding to 4 parallel 1 MiB requests on sequential reads.
func (s *Service) ReadRange(ctx context.Context, ref PeerRef, msgID int, start, end int64, writeChunk func([]byte) error) error {
	if end < start {
		return nil
	}
	alignedStart := (start / ChunkSizeBytes) * ChunkSizeBytes
	alignedEnd := (end / ChunkSizeBytes) * ChunkSizeBytes

	var offsets []int64
	for off := alignedStart; off <= alignedEnd; off += ChunkSizeBytes {
		offsets = append(offsets, off)
	}

	idx := 0
	chunksRead := 0
	for idx < len(offsets) {
		parallel := 1
		if chunksRead >= 2 {
			parallel = 4
		}
		if idx+parallel > len(offsets) {
			parallel = len(offsets) - idx
		}

		results := make([][]byte, parallel)
		errs := make([]error, parallel)
		var wg sync.WaitGroup
		for p := 0; p < parallel; p++ {
			wg.Add(1)
			go func(slot int, off int64) {
				defer wg.Done()
				results[slot], errs[slot] = s.getChunkResilient(ctx, ref, msgID, off, ChunkSizeBytes)
			}(p, offsets[idx+p])
		}
		wg.Wait()

		for p := 0; p < parallel; p++ {
			if errs[p] != nil {
				return errs[p]
			}
			buf := results[p]
			off := offsets[idx+p]
			sOff := int64(0)
			if start > off {
				sOff = start - off
			}
			eOff := int64(len(buf))
			if off+eOff > end+1 {
				eOff = end + 1 - off
			}
			if sOff < eOff && int(eOff) <= len(buf) {
				if err := writeChunk(buf[sOff:eOff]); err != nil {
					return err
				}
			}
			chunksRead++
			if len(buf) < ChunkSizeBytes {
				return nil
			}
		}
		idx += parallel
	}
	return nil
}

func (s *Service) UploadDocument(ctx context.Context, ref PeerRef, localPath, displayName, caption string, topicID int, mimeType string) (UploadedMedia, error) {
	info, err := os.Stat(localPath)
	if err != nil {
		return UploadedMedia{}, err
	}
	if displayName == "" {
		displayName = filepath.Base(localPath)
	}
	if mimeType == "" {
		mimeType = "application/octet-stream"
	}

	f, err := os.Open(localPath)
	if err != nil {
		return UploadedMedia{}, err
	}
	defer f.Close()

	u := uploader.NewUploader(s.API()).WithPartSize(512 * 1024).WithThreads(4)
	inputFile, err := u.FromReader(ctx, displayName, io.LimitReader(f, info.Size()))
	if err != nil {
		return UploadedMedia{}, err
	}

	runes := []rune(caption)
	if len(runes) > 1024 {
		caption = string(runes[:1021]) + "..."
	}

	req := &tg.MessagesSendMediaRequest{
		Peer: ref.ToInputPeer(),
		Media: &tg.InputMediaUploadedDocument{
			File:     inputFile,
			MimeType: mimeType,
			Attributes: []tg.DocumentAttributeClass{
				&tg.DocumentAttributeFilename{FileName: displayName},
			},
		},
		Message:  caption,
		RandomID: s.RandInt64(),
	}
	if topicID > 0 {
		req.SetReplyTo(&tg.InputReplyToMessage{TopMsgID: topicID})
	}

	upd, err := s.API().MessagesSendMedia(ctx, req)
	if err != nil {
		return UploadedMedia{}, err
	}
	msgID := extractSentMessageID(upd)
	return UploadedMedia{MsgID: msgID, Size: info.Size()}, nil
}

func extractSentMessageID(upd tg.UpdatesClass) int {
	switch u := upd.(type) {
	case *tg.UpdateShortSentMessage:
		return u.ID
	case *tg.Updates:
		for _, up := range u.Updates {
			switch m := up.(type) {
			case *tg.UpdateMessageID:
				return m.ID
			case *tg.UpdateNewMessage:
				if msg, ok := m.Message.(*tg.Message); ok {
					return msg.ID
				}
			case *tg.UpdateNewChannelMessage:
				if msg, ok := m.Message.(*tg.Message); ok {
					return msg.ID
				}
			}
		}
	}
	return 0
}
