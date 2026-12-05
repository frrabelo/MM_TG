package tg

import (
	"context"
	"fmt"
	"strings"

	"github.com/gotd/td/tg"
)

type ChannelInfo struct {
	ID         int64  `json:"id"`
	AccessHash int64  `json:"access_hash"`
	Title      string `json:"title"`
	Created    bool   `json:"created"`
}

func (s *Service) EnsureMainChannel(ctx context.Context, savedID, savedHash int64) (ChannelInfo, error) {
	api := s.API()
	if savedID != 0 {
		chRes, err := api.ChannelsGetChannels(ctx, []tg.InputChannelClass{
			&tg.InputChannel{ChannelID: savedID, AccessHash: savedHash},
		})
		if err == nil {
			if chats, ok := chRes.(*tg.MessagesChats); ok && len(chats.Chats) > 0 {
				if ch, ok := chats.Chats[0].(*tg.Channel); ok && !ch.GetLeft() {
					return ChannelInfo{ID: ch.GetID(), AccessHash: ch.AccessHash, Title: ch.GetTitle()}, nil
				}
			}
		}
	}

	// Scan existing dialogs looking for owned channel matching #teledisco-v1
	dialogs, err := s.ListDialogs(ctx, 500)
	if err == nil {
		for _, d := range dialogs {
			if d.Creator && (d.Title == MainChannelTitle || strings.Contains(strings.ToLower(d.Title), "teledisco")) {
				full, ferr := api.ChannelsGetFullChannel(ctx, &tg.InputChannel{
					ChannelID:  d.ID,
					AccessHash: d.AccessHash,
				})
				if ferr == nil {
					if cf, ok := full.FullChat.(*tg.ChannelFull); ok {
						if strings.Contains(cf.About, MainChannelMark) {
							return ChannelInfo{ID: d.ID, AccessHash: d.AccessHash, Title: d.Title}, nil
						}
					}
				}
			}
		}
	}

	upd, err := api.ChannelsCreateChannel(ctx, &tg.ChannelsCreateChannelRequest{
		Broadcast: true,
		Title:     MainChannelTitle,
		About:     "Armazenamento da unidade MauMauGram TeleDisco. Não apague as mensagens daqui. " + MainChannelMark,
	})
	if err != nil {
		return ChannelInfo{}, err
	}
	ch := extractChannelFromUpdates(upd)
	if ch == nil {
		return ChannelInfo{}, fmt.Errorf("canal criado sem metadados retornados")
	}
	return ChannelInfo{
		ID:         ch.GetID(),
		AccessHash: ch.AccessHash,
		Title:      ch.GetTitle(),
		Created:    true,
	}, nil
}

func (s *Service) CreateFolderChannel(ctx context.Context, title string) (ChannelInfo, error) {
	runes := []rune(title)
	if len(runes) > 128 {
		title = string(runes[:128])
	}
	upd, err := s.API().ChannelsCreateChannel(ctx, &tg.ChannelsCreateChannelRequest{
		Broadcast: true,
		Title:     title,
		About:     "Pasta da unidade MauMauGram TeleDisco. O que você enviar aqui aparece na pasta do computador. " + FolderChanMark,
	})
	if err != nil {
		return ChannelInfo{}, err
	}
	ch := extractChannelFromUpdates(upd)
	if ch == nil {
		return ChannelInfo{}, fmt.Errorf("canal pasta criado sem resposta")
	}
	return ChannelInfo{
		ID:         ch.GetID(),
		AccessHash: ch.AccessHash,
		Title:      ch.GetTitle(),
		Created:    true,
	}, nil
}

func (s *Service) RenameChannel(ctx context.Context, channelID, accessHash int64, title string) error {
	runes := []rune(title)
	if len(runes) > 128 {
		title = string(runes[:128])
	}
	_, err := s.API().ChannelsEditTitle(ctx, &tg.ChannelsEditTitleRequest{
		Channel: &tg.InputChannel{ChannelID: channelID, AccessHash: accessHash},
		Title:   title,
	})
	return err
}

// DeleteOwnedChannelMessages strictly enforces safety guard: never deletes messages outside owned channels.
func (s *Service) DeleteOwnedChannelMessages(ctx context.Context, ref PeerRef, ids []int) error {
	if ref.Type != "channel" {
		return fmt.Errorf("bloqueado por trava anti-perda: peer tipo %s nao permite exclusao remota", ref.Type)
	}
	if len(ids) == 0 {
		return nil
	}
	seen := make(map[int]bool, len(ids))
	var dedup []int
	for _, id := range ids {
		if id > 0 && !seen[id] {
			seen[id] = true
			dedup = append(dedup, id)
		}
	}
	for start := 0; start < len(dedup); start += 100 {
		end := start + 100
		if end > len(dedup) {
			end = len(dedup)
		}
		if _, err := s.API().ChannelsDeleteMessages(ctx, &tg.ChannelsDeleteMessagesRequest{
			Channel: &tg.InputChannel{ChannelID: ref.ID, AccessHash: ref.AccessHash},
			ID:      dedup[start:end],
		}); err != nil {
			return err
		}
	}
	return nil
}

func extractChannelFromUpdates(upd tg.UpdatesClass) *tg.Channel {
	var chats []tg.ChatClass
	switch u := upd.(type) {
	case *tg.Updates:
		chats = u.Chats
	case *tg.UpdatesCombined:
		chats = u.Chats
	}
	for _, c := range chats {
		if ch, ok := c.(*tg.Channel); ok {
			return ch
		}
	}
	return nil
}
