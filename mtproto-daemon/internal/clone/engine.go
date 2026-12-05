package clone

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"github.com/gotd/td/telegram/downloader"
	"github.com/gotd/td/telegram/uploader"
	"github.com/gotd/td/tg"
	"github.com/gotd/td/tgerr"

	"maumaugram/mtproto/internal/telemetry"
	tgsvc "maumaugram/mtproto/internal/tg"
)

type ItemResult struct {
	JobID       string `json:"job_id"`
	SourceMsgID int64  `json:"source_msg_id"`
	DestMsgID   int64  `json:"dest_msg_id"`
	MediaKind   string `json:"media_kind"`
	State       string `json:"state"` // done | skipped | failed_perm | downloaded
	ErrorCode   string `json:"error_code,omitempty"`
	ErrorDetail string `json:"error_detail,omitempty"`
	LocalPath   string `json:"local_path,omitempty"`
	FileSize    int64  `json:"file_size,omitempty"`
	Caption     string `json:"caption,omitempty"`
}

type JobProgressCallback func(ItemResult)

type DumpEntry struct {
	ID       int    `json:"id"`
	Date     int    `json:"date"`
	Kind     string `json:"kind"`
	FileName string `json:"file_name,omitempty"`
	Caption  string `json:"caption,omitempty"`
	Text     string `json:"text,omitempty"`
	Buttons  string `json:"buttons,omitempty"`
}

type Engine struct {
	svc    *tgsvc.Service
	hub    *telemetry.Hub
	mu     sync.Mutex
	active map[string]context.CancelFunc
}

func NewEngine(svc *tgsvc.Service, hub *telemetry.Hub) *Engine {
	return &Engine{
		svc:    svc,
		hub:    hub,
		active: make(map[string]context.CancelFunc),
	}
}

func (e *Engine) CancelJob(jobID string) bool {
	e.mu.Lock()
	cancel, ok := e.active[jobID]
	e.mu.Unlock()
	if ok && cancel != nil {
		cancel()
		return true
	}
	return false
}

func (e *Engine) StartJob(ctx context.Context, spec CloneJobSpec, startAfterID int64, stagingDir string, onItem JobProgressCallback) error {
	jobCtx, cancel := context.WithCancel(ctx)
	e.mu.Lock()
	e.active[spec.JobID] = cancel
	e.mu.Unlock()

	defer func() {
		cancel()
		e.mu.Lock()
		delete(e.active, spec.JobID)
		e.mu.Unlock()
		if r := recover(); r != nil {
			e.hub.RecoverAndEmit("go-cloner", spec.JobID, r)
		}
	}()

	return e.runJob(jobCtx, spec, startAfterID, stagingDir, onItem)
}

func (e *Engine) runJob(ctx context.Context, spec CloneJobSpec, startAfterID int64, stagingDir string, onItem JobProgressCallback) error {
	api := e.svc.API()
	if api == nil {
		return errors.New("cliente MTProto nao conectado")
	}
	if err := os.MkdirAll(stagingDir, 0o700); err != nil {
		return err
	}

	e.hub.Emit(telemetry.DebugEvent{
		Level:   "INFO",
		Origin:  "go-cloner",
		JobID:   spec.JobID,
		ChatID:  spec.SourceChatID,
		TopicID: spec.SourceTopicID,
		Message: fmt.Sprintf("Iniciando CloneJob mode=%s apos msg_id=%d", spec.Mode, startAfterID),
	})

	srcPeer := tgsvc.PeerRef{
		Type:       "channel",
		ID:         spec.SourceChatID,
		AccessHash: spec.SourceAccessHash,
	}
	if spec.SourceChatID == 0 {
		srcPeer.Type = "self"
	}

	dstPeer := tgsvc.PeerRef{
		Type:       "channel",
		ID:         spec.DestChatID,
		AccessHash: spec.DestAccessHash,
	}
	if spec.DestChatID == 0 {
		dstPeer.Type = "self"
	}

	// Collect history chronologically > startAfterID in batches of 100
	msgs, err := e.fetchChronological(ctx, srcPeer, spec, startAfterID)
	if err != nil {
		return err
	}

	if spec.DumpJSONPath != "" {
		_ = writeDumpJSON(spec.DumpJSONPath, msgs)
	}

	allowed := makeFilterSet(spec.MediaTypes)
	splitBytes := spec.SplitSizeMiB
	if splitBytes <= 0 {
		splitBytes = 1900
	}
	splitBytes = splitBytes * 1024 * 1024

	transferred := 0
	for _, msg := range msgs {
		if ctx.Err() != nil {
			return ctx.Err()
		}

		if spec.Mode == ModeForumTopic && spec.SourceTopicID > 0 {
			if msgTopicID(msg) != int(spec.SourceTopicID) {
				continue
			}
		}

		kind := ClassifyMessage(msg)
		if !allowed[kind] {
			if onItem != nil {
				onItem(ItemResult{
					JobID:       spec.JobID,
					SourceMsgID: int64(msg.ID),
					MediaKind:   kindName(kind),
					State:       "skipped",
				})
			}
			if spec.Mode != ModeOfflineDownload && spec.Cadence.SkipDelaySeconds > 0 {
				if err := sleepCtx(ctx, time.Duration(spec.Cadence.SkipDelaySeconds)*time.Second); err != nil {
					return err
				}
			}
			continue
		}

		res, err := e.processMessageWithRetry(ctx, spec, srcPeer, dstPeer, msg, kind, stagingDir, splitBytes)
		if err != nil {
			errCode, errMsg := tgsvc.TranslateError(err)
			isGlobalPerm := errCode == "MTPROTO_CHAT_ADMIN_REQUIRED" || errCode == "MTPROTO_CHAT_WRITE_FORBIDDEN"
			e.hub.Emit(telemetry.DebugEvent{
				Level:     "ERROR",
				Origin:    "go-cloner",
				JobID:     spec.JobID,
				ChatID:    spec.DestChatID,
				MsgID:     int64(msg.ID),
				ErrorCode: errCode,
				Message:   errMsg,
				Context:   map[string]any{"permanent": isGlobalPerm, "policy": spec.PermPolicy},
			})
			if onItem != nil {
				onItem(ItemResult{
					JobID:       spec.JobID,
					SourceMsgID: int64(msg.ID),
					MediaKind:   kindName(kind),
					State:       "failed_perm",
					ErrorCode:   errCode,
					ErrorDetail: errMsg,
				})
			}
			if isGlobalPerm || spec.PermPolicy != PolicySkipOnPermError {
				return fmt.Errorf("%s: %s", errCode, errMsg)
			}
			continue
		}

		if onItem != nil {
			onItem(res)
		}
		transferred++

		delay := spec.Cadence.UserDelaySeconds
		if spec.AuthRole == RoleBot {
			delay = spec.Cadence.BotDelaySeconds
		}
		if spec.Mode == ModeOfflineDownload {
			delay = 0 // Do not stall offline disk downloads needlessly
		}
		if delay > 0 {
			if err := sleepCtx(ctx, time.Duration(delay)*time.Second); err != nil {
				return err
			}
		}
		if spec.Cadence.BatchPauseEveryN > 0 && transferred%spec.Cadence.BatchPauseEveryN == 0 && spec.Cadence.BatchPauseSeconds > 0 {
			e.hub.Info("go-cloner", fmt.Sprintf("Pausa anti-ban em lote apos %d envios (%ds)", transferred, spec.Cadence.BatchPauseSeconds), map[string]any{"job_id": spec.JobID})
			if err := sleepCtx(ctx, time.Duration(spec.Cadence.BatchPauseSeconds)*time.Second); err != nil {
				return err
			}
		}
	}

	if spec.Mode == ModeOfflineDownload && spec.SequentialRename && spec.DestLocalDir != "" {
		renamed, _ := RenameSequential(spec.DestLocalDir)
		e.hub.Info("go-cloner", fmt.Sprintf("Renomeacao sequencial aplicada em %d arquivos", renamed), map[string]any{"job_id": spec.JobID})
	}
	return nil
}

func (e *Engine) fetchChronological(ctx context.Context, src tgsvc.PeerRef, spec CloneJobSpec, afterID int64) ([]*tg.Message, error) {
	var collected []*tg.Message
	offsetID := 0
	for {
		if ctx.Err() != nil {
			return nil, ctx.Err()
		}
		hist, err := e.svc.API().MessagesGetHistory(ctx, &tg.MessagesGetHistoryRequest{
			Peer:     src.ToInputPeer(),
			OffsetID: offsetID,
			Limit:    100,
		})
		if err != nil {
			return nil, err
		}
		var batch []tg.MessageClass
		switch h := hist.(type) {
		case *tg.MessagesMessages:
			batch = h.Messages
		case *tg.MessagesMessagesSlice:
			batch = h.Messages
		case *tg.MessagesChannelMessages:
			batch = h.Messages
		}
		if len(batch) == 0 {
			break
		}

		reachedCutoff := false
		minBatchID := 0
		for _, mc := range batch {
			m, ok := mc.(*tg.Message)
			if !ok {
				continue
			}
			if minBatchID == 0 || m.ID < minBatchID {
				minBatchID = m.ID
			}
			if int64(m.ID) <= afterID || (spec.MinMsgID > 0 && int64(m.ID) < spec.MinMsgID) {
				reachedCutoff = true
				continue
			}
			if spec.MaxMsgID > 0 && int64(m.ID) > spec.MaxMsgID {
				continue
			}
			collected = append(collected, m)
		}
		if reachedCutoff || minBatchID <= 1 {
			break
		}
		offsetID = minBatchID
	}

	// Reverse descending MTProto order to chronological ascending order
	for i, j := 0, len(collected)-1; i < j; i, j = i+1, j-1 {
		collected[i], collected[j] = collected[j], collected[i]
	}
	return collected, nil
}

func (e *Engine) processMessageWithRetry(
	ctx context.Context,
	spec CloneJobSpec,
	src, dst tgsvc.PeerRef,
	msg *tg.Message,
	kind int,
	stagingDir string,
	splitBytes int64,
) (ItemResult, error) {
	timeoutMin := spec.Cadence.AutoRestartMin
	if timeoutMin <= 0 {
		timeoutMin = 60
	}
	backoff := 4 * time.Second
	var lastErr error

	for attempt := 0; attempt < 4; attempt++ {
		if attempt > 0 {
			if err := sleepCtx(ctx, backoff); err != nil {
				return ItemResult{}, err
			}
			if backoff < 10*time.Second {
				backoff *= 2
			}
		}

		itemCtx, cancel := context.WithTimeout(ctx, time.Duration(timeoutMin)*time.Minute)
		res, err := e.processSingleMessage(itemCtx, spec, src, dst, msg, kind, stagingDir, splitBytes)
		cancel()
		if err == nil {
			return res, nil
		}
		lastErr = err

		if d, ok := tgerr.AsFloodWait(err); ok {
			e.hub.Warn("go-cloner", "MTPROTO_FLOOD_WAIT", fmt.Sprintf("FloodWait de %ds na msg %d", int(d.Seconds())+1, msg.ID), map[string]any{"job_id": spec.JobID})
			if serr := sleepCtx(ctx, d+time.Second); serr != nil {
				return ItemResult{}, serr
			}
			continue
		}

		code, _ := tgsvc.TranslateError(err)
		if code == "MTPROTO_CHAT_ADMIN_REQUIRED" || code == "MTPROTO_CHAT_WRITE_FORBIDDEN" {
			return ItemResult{}, err // Permanent permission error: abort retries immediately
		}
	}
	return ItemResult{}, lastErr
}

func (e *Engine) processSingleMessage(
	ctx context.Context,
	spec CloneJobSpec,
	src, dst tgsvc.PeerRef,
	msg *tg.Message,
	kind int,
	stagingDir string,
	splitBytes int64,
) (ItemResult, error) {
	buttons, textLinks := extractLinksFromMessage(msg)
	finalCaption := BuildCaption(msg.Message, buttons, textLinks, spec.Caption)

	// Pure Offline Download
	if spec.Mode == ModeOfflineDownload {
		destDir := spec.DestLocalDir
		if destDir == "" {
			destDir = stagingDir
		}
		if spec.OrganizeByType {
			destDir = filepath.Join(destDir, kindName(kind))
		}
		_ = os.MkdirAll(destDir, 0o755)

		if msg.Media == nil {
			if msg.Message == "" {
				return ItemResult{JobID: spec.JobID, SourceMsgID: int64(msg.ID), MediaKind: "text", State: "skipped"}, nil
			}
			txtName := SafeName(fmt.Sprintf("%06d_msg.txt", msg.ID), "msg.txt")
			p := filepath.Join(destDir, txtName)
			if err := os.WriteFile(p, []byte(finalCaption), 0o644); err != nil {
				return ItemResult{}, err
			}
			return ItemResult{JobID: spec.JobID, SourceMsgID: int64(msg.ID), MediaKind: "text", State: "downloaded", LocalPath: p}, nil
		}

		localPath, sz, err := e.downloadMediaToDir(ctx, src, msg, destDir, spec.RefetchFileRef)
		if err != nil {
			return ItemResult{}, err
		}
		return ItemResult{
			JobID:       spec.JobID,
			SourceMsgID: int64(msg.ID),
			MediaKind:   kindName(kind),
			State:       "downloaded",
			LocalPath:   localPath,
			FileSize:    sz,
			Caption:     finalCaption,
		}, nil
	}

	// Fast Direct Forward / Hybrid Attempt (when not forced reupload)
	canTryDirect := (spec.Mode == ModeDirectForward || spec.Mode == ModeProtectedHybrid || spec.Mode == ModeForumTopic || spec.Mode == ModeCloneToMount) && !spec.ForceReupload
	if canTryDirect && spec.DestChatID != 0 {
		req := &tg.MessagesForwardMessagesRequest{
			FromPeer:   src.ToInputPeer(),
			ToPeer:     dst.ToInputPeer(),
			ID:         []int{msg.ID},
			RandomID:   []int64{e.svc.RandInt64()},
			DropAuthor: true,
		}
		if spec.DestTopicID > 0 {
			req.SetTopMsgID(int(spec.DestTopicID))
		}
		upd, err := e.svc.API().MessagesForwardMessages(ctx, req)
		if err == nil {
			destID := extractForwardedID(upd)
			return ItemResult{
				JobID:       spec.JobID,
				SourceMsgID: int64(msg.ID),
				DestMsgID:   int64(destID),
				MediaKind:   kindName(kind),
				State:       "done",
				Caption:     finalCaption,
			}, nil
		}
		if spec.Mode == ModeDirectForward && !strings.Contains(err.Error(), "CHAT_FORWARDS_RESTRICTED") {
			return ItemResult{}, err
		}
		if !strings.Contains(err.Error(), "CHAT_FORWARDS_RESTRICTED") && !strings.Contains(err.Error(), "FORWARDS") {
			return ItemResult{}, err
		}
		e.hub.Warn("go-cloner", "MTPROTO_FORWARDS_RESTRICTED", fmt.Sprintf("Fallback protegido acionado na msg %d", msg.ID), map[string]any{"job_id": spec.JobID})
	}

	// Protected / Text Fallback
	if msg.Media == nil {
		if strings.TrimSpace(finalCaption) == "" {
			return ItemResult{JobID: spec.JobID, SourceMsgID: int64(msg.ID), MediaKind: "text", State: "skipped"}, nil
		}
		req := &tg.MessagesSendMessageRequest{
			Peer:     dst.ToInputPeer(),
			Message:  finalCaption,
			RandomID: e.svc.RandInt64(),
		}
		if spec.DestTopicID > 0 {
			req.SetReplyTo(&tg.InputReplyToMessage{TopMsgID: int(spec.DestTopicID)})
		}
		upd, err := e.svc.API().MessagesSendMessage(ctx, req)
		if err != nil {
			return ItemResult{}, err
		}
		return ItemResult{
			JobID:       spec.JobID,
			SourceMsgID: int64(msg.ID),
			DestMsgID:   int64(extractForwardedID(upd)),
			MediaKind:   "text",
			State:       "done",
			Caption:     finalCaption,
		}, nil
	}

	localPath, fileSize, err := e.downloadMediaToDir(ctx, src, msg, stagingDir, spec.RefetchFileRef)
	if err != nil {
		return ItemResult{}, err
	}
	defer func() { _ = os.Remove(localPath) }()

	if kind == TypeVideo && spec.ExtractFFmpeg {
		meta := ExtractVideoMetadata(ctx, localPath)
		if meta.ThumbnailPath != "" {
			defer func() { _ = os.Remove(meta.ThumbnailPath) }()
		}
		if meta.UsedFallback {
			e.hub.Warn("ext-media", "FFMPEG_UNAVAILABLE", "ffmpeg/ffprobe ausentes; enviando video sem extracao local", map[string]any{"job_id": spec.JobID})
		}
	}

	parts, err := SplitFileStreaming(localPath, splitBytes)
	if err != nil {
		return ItemResult{}, err
	}
	if len(parts) > 1 {
		defer func() {
			for _, p := range parts {
				_ = os.Remove(p)
			}
		}()
	}

	var firstDestID int
	u := uploader.NewUploader(e.svc.API()).WithPartSize(512 * 1024).WithThreads(4)
	for i, partPath := range parts {
		capPart := ""
		if i == 0 {
			capPart = finalCaption
		}
		upRes, err := u.FromPath(ctx, partPath)
		if err != nil {
			return ItemResult{}, err
		}
		req := &tg.MessagesSendMediaRequest{
			Peer: dst.ToInputPeer(),
			Media: &tg.InputMediaUploadedDocument{
				File:     upRes,
				MimeType: "application/octet-stream",
				Attributes: []tg.DocumentAttributeClass{
					&tg.DocumentAttributeFilename{FileName: filepath.Base(partPath)},
				},
			},
			Message:  capPart,
			RandomID: e.svc.RandInt64(),
		}
		if spec.DestTopicID > 0 {
			req.SetReplyTo(&tg.InputReplyToMessage{TopMsgID: int(spec.DestTopicID)})
		}
		upd, err := e.svc.API().MessagesSendMedia(ctx, req)
		if err != nil {
			return ItemResult{}, err
		}
		if i == 0 {
			firstDestID = extractForwardedID(upd)
		}
	}

	return ItemResult{
		JobID:       spec.JobID,
		SourceMsgID: int64(msg.ID),
		DestMsgID:   int64(firstDestID),
		MediaKind:   kindName(kind),
		State:       "done",
		FileSize:    fileSize,
		Caption:     finalCaption,
	}, nil
}

func (e *Engine) downloadMediaToDir(ctx context.Context, src tgsvc.PeerRef, msg *tg.Message, dir string, refetch bool) (string, int64, error) {
	if refetch {
		res, err := e.svc.API().ChannelsGetMessages(ctx, &tg.ChannelsGetMessagesRequest{
			Channel: &tg.InputChannel{ChannelID: src.ID, AccessHash: src.AccessHash},
			ID:      []tg.InputMessageClass{&tg.InputMessageID{ID: msg.ID}},
		})
		if err == nil {
			switch r := res.(type) {
			case *tg.MessagesChannelMessages:
				if len(r.Messages) > 0 {
					if m, ok := r.Messages[0].(*tg.Message); ok {
						msg = m
					}
				}
			}
		}
	}

	loc, size, err := tgsvc.ExtractMediaLocation(msg)
	if err != nil {
		return "", 0, err
	}
	name := SafeName(extractSuggestedFilename(msg), fmt.Sprintf("msg_%d.bin", msg.ID))
	outPath := filepath.Join(dir, fmt.Sprintf("%d_%s", msg.ID, name))

	d := downloader.NewDownloader().WithPartSize(512 * 1024).WithAllowCDN(true)
	if _, err := d.Download(e.svc.API(), loc).ToPath(ctx, outPath); err != nil {
		return "", 0, err
	}
	if info, serr := os.Stat(outPath); serr == nil {
		size = info.Size()
	}
	return outPath, size, nil
}

const (
	TypeUnknown  = 0
	TypePhoto    = 1
	TypeText     = 2
	TypeDocument = 3
	TypeSticker  = 4
	TypeAnim     = 5
	TypeAudio    = 6
	TypeVoice    = 7
	TypeVideo    = 8
	TypePoll     = 9
)

func ClassifyMessage(m *tg.Message) int {
	if m == nil {
		return TypeUnknown
	}
	if m.Media == nil {
		if strings.TrimSpace(m.Message) != "" {
			return TypeText
		}
		return TypeUnknown
	}
	switch md := m.Media.(type) {
	case *tg.MessageMediaPhoto:
		return TypePhoto
	case *tg.MessageMediaPoll:
		if !md.Poll.GetQuiz() {
			return TypePoll
		}
		return TypeUnknown // Skip quizzes per Picasso RN-02
	case *tg.MessageMediaDocument:
		doc, ok := md.Document.(*tg.Document)
		if !ok {
			return TypeUnknown
		}
		isSticker, isAnim, isVoice, isAudio, isVideo := false, false, false, false, false
		for _, attr := range doc.Attributes {
			switch a := attr.(type) {
			case *tg.DocumentAttributeSticker:
				isSticker = true
			case *tg.DocumentAttributeAnimated:
				isAnim = true
			case *tg.DocumentAttributeAudio:
				if a.GetVoice() {
					isVoice = true
				} else {
					isAudio = true
				}
			case *tg.DocumentAttributeVideo:
				isVideo = true
			}
		}
		switch {
		case isSticker:
			return TypeSticker
		case isAnim:
			return TypeAnim
		case isVoice:
			return TypeVoice
		case isAudio:
			return TypeAudio
		case isVideo:
			return TypeVideo
		default:
			return TypeDocument
		}
	default:
		return TypeUnknown
	}
}

func kindName(k int) string {
	names := map[int]string{
		TypePhoto:    "photo",
		TypeText:     "text",
		TypeDocument: "document",
		TypeSticker:  "sticker",
		TypeAnim:     "animation",
		TypeAudio:    "audio",
		TypeVoice:    "voice",
		TypeVideo:    "video",
		TypePoll:     "poll",
	}
	if s, ok := names[k]; ok {
		return s
	}
	return "unknown"
}

func makeFilterSet(types []int) map[int]bool {
	all := make(map[int]bool)
	if len(types) == 0 {
		for i := 1; i <= 9; i++ {
			all[i] = true
		}
		return all
	}
	for _, t := range types {
		if t == 0 {
			for i := 1; i <= 9; i++ {
				all[i] = true
			}
			return all
		}
		all[t] = true
	}
	return all
}

func extractSuggestedFilename(m *tg.Message) string {
	if docMedia, ok := m.Media.(*tg.MessageMediaDocument); ok {
		if doc, ok := docMedia.Document.(*tg.Document); ok {
			for _, attr := range doc.Attributes {
				if fn, ok := attr.(*tg.DocumentAttributeFilename); ok && fn.FileName != "" {
					return fn.FileName
				}
			}
			return fmt.Sprintf("doc_%d.bin", doc.ID)
		}
	}
	if _, ok := m.Media.(*tg.MessageMediaPhoto); ok {
		return fmt.Sprintf("photo_%d.jpg", m.ID)
	}
	return fmt.Sprintf("media_%d.bin", m.ID)
}

func extractLinksFromMessage(m *tg.Message) ([]InlineButtonLink, []string) {
	var buttons []InlineButtonLink
	if m.ReplyMarkup != nil {
		if inline, ok := m.ReplyMarkup.(*tg.ReplyInlineMarkup); ok {
			for _, row := range inline.Rows {
				for _, b := range row.Buttons {
					if uBtn, ok := b.GetType().(*tg.InlineButtonTypeURL); ok {
						buttons = append(buttons, InlineButtonLink{Text: b.GetText(), URL: uBtn.GetURL()})
					}
				}
			}
		}
	}
	var links []string
	for _, ent := range m.Entities {
		if tl, ok := ent.(*tg.MessageEntityTextURL); ok {
			links = append(links, tl.URL)
		}
	}
	return buttons, links
}

func msgTopicID(m *tg.Message) int {
	if m.ReplyTo == nil {
		return 0
	}
	if hdr, ok := m.ReplyTo.(*tg.MessageReplyHeader); ok {
		if top, ok := hdr.GetReplyToTopID(); ok {
			return top
		}
		if hdr.ForumTopic {
			if rid, ok := hdr.GetReplyToMsgID(); ok {
				return rid
			}
		}
	}
	return 0
}

func extractForwardedID(upd tg.UpdatesClass) int {
	switch u := upd.(type) {
	case *tg.UpdateShortSentMessage:
		return u.ID
	case *tg.Updates:
		for _, up := range u.Updates {
			switch m := up.(type) {
			case *tg.UpdateMessageID:
				return m.ID
			case *tg.UpdateNewChannelMessage:
				if msg, ok := m.Message.(*tg.Message); ok {
					return msg.ID
				}
			case *tg.UpdateNewMessage:
				if msg, ok := m.Message.(*tg.Message); ok {
					return msg.ID
				}
			}
		}
	}
	return 0
}

func writeDumpJSON(path string, msgs []*tg.Message) error {
	var out []DumpEntry
	for _, m := range msgs {
		btns, _ := extractLinksFromMessage(m)
		var btnText []string
		for _, b := range btns {
			btnText = append(btnText, fmt.Sprintf("%s (%s)", b.Text, b.URL))
		}
		out = append(out, DumpEntry{
			ID:       m.ID,
			Date:     m.Date,
			Kind:     kindName(ClassifyMessage(m)),
			FileName: extractSuggestedFilename(m),
			Caption:  m.Message,
			Buttons:  strings.Join(btnText, ", "),
		})
	}
	data, err := json.MarshalIndent(out, "", "  ")
	if err != nil {
		return err
	}
	tmp := path + ".tmp"
	if err := os.WriteFile(tmp, data, 0o600); err != nil {
		return err
	}
	return os.Rename(tmp, path)
}

func sleepCtx(ctx context.Context, d time.Duration) error {
	if d <= 0 {
		return nil
	}
	t := time.NewTimer(d)
	defer t.Stop()
	select {
	case <-ctx.Done():
		return ctx.Err()
	case <-t.C:
		return nil
	}
}
