package tg

import (
	"context"
	"fmt"
	"regexp"
	"strconv"
	"strings"

	"github.com/gotd/td/tg"
)

const (
	MainChannelTitle = "MauMauGram TeleDisco"
	MainChannelMark  = "#teledisco-v1"
	FolderChanMark   = "#teledisco-pasta"
)

type DialogSummary struct {
	Key        string `json:"key"` // self | c<id> | g<id>
	ID         int64  `json:"id"`
	AccessHash int64  `json:"access_hash"`
	Title      string `json:"title"`
	Username   string `json:"username,omitempty"`
	Kind       string `json:"kind"` // self | channel | supergroup | forum | group
	Creator    bool   `json:"creator"`
	CanPost    bool   `json:"can_post"`
	CanDelete  bool   `json:"can_delete"`
	Noforwards bool   `json:"noforwards"`
	Forum      bool   `json:"forum"`
}

type ForumTopicSummary struct {
	TopicID    int    `json:"topic_id"`
	Title      string `json:"title"`
	Closed     bool   `json:"closed"`
	Pinned     bool   `json:"pinned"`
	TopMessage int    `json:"top_message"`
}

type ParsedTelegramLink struct {
	IsPrivateID bool
	ChannelID   int64
	Username    string
	TopicID     int64
	MessageID   int64
}

var (
	rxPrivateTopicLink = regexp.MustCompile(`^https?://t\.me/c/(-?\d+)/(\d+)(?:/(\d+))?/?$`)
	rxPublicTopicLink  = regexp.MustCompile(`^https?://t\.me/([A-Za-z0-9_]{3,})/(\d+)(?:/(\d+))?/?$`)
)

// ParseTelegramLink parses both private forum URLs (t.me/c/<id>/<topic_id>[/<msg>])
// and public links (t.me/<username>/<topic_id>[/<msg>]).
func ParseTelegramLink(raw string) (*ParsedTelegramLink, error) {
	u := strings.TrimSpace(raw)
	if m := rxPrivateTopicLink.FindStringSubmatch(u); m != nil {
		idStr := strings.TrimPrefix(m[1], "-100")
		cid, err := strconv.ParseInt(idStr, 10, 64)
		if err != nil {
			return nil, fmt.Errorf("id de canal invalido: %w", err)
		}
		topicID, err := strconv.ParseInt(m[2], 10, 64)
		if err != nil {
			return nil, err
		}
		var msgID int64
		if m[3] != "" {
			msgID, _ = strconv.ParseInt(m[3], 10, 64)
		}
		return &ParsedTelegramLink{
			IsPrivateID: true,
			ChannelID:   cid,
			TopicID:     topicID,
			MessageID:   msgID,
		}, nil
	}
	if m := rxPublicTopicLink.FindStringSubmatch(u); m != nil {
		id2, err := strconv.ParseInt(m[2], 10, 64)
		if err != nil {
			return nil, err
		}
		var msgID int64
		if m[3] != "" {
			msgID, _ = strconv.ParseInt(m[3], 10, 64)
		}
		return &ParsedTelegramLink{
			IsPrivateID: false,
			Username:    m[1],
			TopicID:     id2,
			MessageID:   msgID,
		}, nil
	}
	return nil, fmt.Errorf("URL Telegram invalida: %s", raw)
}

// InspectChannelPermissions computes effective RO vs RW permissions for MultiMountManager.
func InspectChannelPermissions(ch *tg.Channel) (canPost bool, canDelete bool) {
	if ch == nil {
		return false, false
	}
	if ch.GetCreator() {
		return true, true
	}
	if rights, ok := ch.GetAdminRights(); ok {
		canPost = rights.GetPostMessages() || (!ch.GetBroadcast() && !rights.GetBanUsers())
		canDelete = rights.GetDeleteMessages()
	}
	if !ch.GetBroadcast() {
		// In groups/forums check whether SendMessages is banned by default_banned_rights.
		if banned, ok := ch.GetDefaultBannedRights(); ok {
			if !banned.GetSendMessages() {
				canPost = true
			}
		} else {
			canPost = true
		}
	}
	return canPost, canDelete
}

func (s *Service) ListDialogs(ctx context.Context, limit int) ([]DialogSummary, error) {
	if limit <= 0 || limit > 2000 {
		limit = 500
	}
	res := []DialogSummary{
		{
			Key:     "self",
			ID:      0,
			Title:   "Mensagens Salvas",
			Kind:    "self",
			Creator: true,
			CanPost: true,
		},
	}

	raw, err := s.API().MessagesGetDialogs(ctx, &tg.MessagesGetDialogsRequest{
		OffsetPeer: &tg.InputPeerEmpty{},
		Limit:      limit,
	})
	if err != nil {
		return nil, err
	}

	var chats []tg.ChatClass
	switch d := raw.(type) {
	case *tg.MessagesDialogs:
		chats = d.Chats
	case *tg.MessagesDialogsSlice:
		chats = d.Chats
	}

	seen := map[string]bool{"self": true}
	for _, c := range chats {
		switch ch := c.(type) {
		case *tg.Channel:
			if ch.GetLeft() {
				continue
			}
			key := fmt.Sprintf("c%d", ch.GetID())
			if seen[key] {
				continue
			}
			seen[key] = true
			canPost, canDel := InspectChannelPermissions(ch)
			kind := "channel"
			if ch.GetForum() {
				kind = "forum"
			} else if ch.GetMegagroup() {
				kind = "supergroup"
			}
			uname, _ := ch.GetUsername()
			res = append(res, DialogSummary{
				Key:        key,
				ID:         ch.GetID(),
				AccessHash: ch.AccessHash,
				Title:      ch.GetTitle(),
				Username:   uname,
				Kind:       kind,
				Creator:    ch.GetCreator(),
				CanPost:    canPost,
				CanDelete:  canDel,
				Noforwards: ch.GetNoforwards(),
				Forum:      ch.GetForum(),
			})
		case *tg.Chat:
			if ch.GetDeactivated() || ch.GetLeft() {
				continue
			}
			if _, migrated := ch.GetMigratedTo(); migrated {
				continue
			}
			key := fmt.Sprintf("g%d", ch.GetID())
			if seen[key] {
				continue
			}
			seen[key] = true
			res = append(res, DialogSummary{
				Key:     key,
				ID:      ch.GetID(),
				Title:   ch.GetTitle(),
				Kind:    "group",
				Creator: ch.GetCreator(),
				CanPost: true,
			})
		}
	}
	return res, nil
}

func (s *Service) ListForumTopics(ctx context.Context, channelID, accessHash int64) ([]ForumTopicSummary, error) {
	peer := &tg.InputPeerChannel{ChannelID: channelID, AccessHash: accessHash}
	res, err := s.API().MessagesGetForumTopics(ctx, &tg.MessagesGetForumTopicsRequest{
		Peer:  peer,
		Limit: 100,
	})
	if err != nil {
		return nil, err
	}
	var out []ForumTopicSummary
	for _, tc := range res.Topics {
		if ft, ok := tc.(*tg.ForumTopic); ok {
			out = append(out, ForumTopicSummary{
				TopicID:    ft.GetID(),
				Title:      ft.GetTitle(),
				Closed:     ft.GetClosed(),
				Pinned:     ft.GetPinned(),
				TopMessage: ft.GetTopMessage(),
			})
		}
	}
	return out, nil
}
