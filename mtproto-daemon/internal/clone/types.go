package clone

type JobMode string

const (
	ModeDirectForward   JobMode = "direct_forward"
	ModeProtectedHybrid JobMode = "protected_hybrid"
	ModeForumTopic      JobMode = "forum_topic"
	ModeOfflineDownload JobMode = "offline_download"
	ModeCloneToMount    JobMode = "clone_to_mount"
)

type AuthRole string

const (
	RoleUser        AuthRole = "user"
	RoleBot         AuthRole = "bot"
	RoleDualSession AuthRole = "dual_session"
)

type PermErrorPolicy string

const (
	PolicyPauseOnPermError PermErrorPolicy = "pause"
	PolicySkipOnPermError  PermErrorPolicy = "skip"
)

type CadenceConfig struct {
	UserDelaySeconds  int `json:"user_delay_seconds"`
	BotDelaySeconds   int `json:"bot_delay_seconds"`
	SkipDelaySeconds  int `json:"skip_delay_seconds"`
	BatchPauseEveryN  int `json:"batch_pause_every_n"`
	BatchPauseSeconds int `json:"batch_pause_seconds"`
	AutoRestartMin    int `json:"auto_restart_min"`
}

func DefaultCadence() CadenceConfig {
	return CadenceConfig{
		UserDelaySeconds:  10, // Safe anti-ban user delay (fixes inverted 1s in legacy config.ini)
		BotDelaySeconds:   1,
		SkipDelaySeconds:  3,
		BatchPauseEveryN:  1000,
		BatchPauseSeconds: 480,
		AutoRestartMin:    60,
	}
}

type CaptionOptions struct {
	Truncate1024       bool   `json:"truncate_1024"`
	ExtractInlineLinks bool   `json:"extract_inline_links"`
	ExtractTextLinks   bool   `json:"extract_text_links"`
	CustomCaption      string `json:"custom_caption"`
}

type CloneJobSpec struct {
	JobID            string          `json:"job_id"`
	Mode             JobMode         `json:"mode"`
	AuthRole         AuthRole        `json:"auth_role"`
	SourceChatID     int64           `json:"source_chat_id"`
	SourceAccessHash int64           `json:"source_access_hash"`
	SourceTopicID    int64           `json:"source_topic_id"`
	DestKind         string          `json:"dest_kind"` // channel | local_dir | mount
	DestChatID       int64           `json:"dest_chat_id"`
	DestAccessHash   int64           `json:"dest_access_hash"`
	DestTopicID      int64           `json:"dest_topic_id"`
	DestLocalDir     string          `json:"dest_local_dir"`
	DestMountID      string          `json:"dest_mount_id"`
	DestSubpath      string          `json:"dest_subpath"`
	MediaTypes       []int           `json:"media_types"` // [0..9], 0 means all
	MinMsgID         int64           `json:"min_msg_id"`
	MaxMsgID         int64           `json:"max_msg_id"`
	SplitSizeMiB     int64           `json:"split_size_mib"` // 1900 or 2000
	CacheMaxSizeMB   int64           `json:"cache_max_size_mb"`
	ForceReupload    bool            `json:"force_reupload"`
	RefetchFileRef   bool            `json:"refetch_file_ref"`
	ExtractFFmpeg    bool            `json:"extract_ffmpeg"`
	DumpJSONPath     string          `json:"dump_json_path"`
	SequentialRename bool            `json:"sequential_rename"`
	OrganizeByType   bool            `json:"organize_by_type"`
	Caption          CaptionOptions  `json:"caption"`
	Cadence          CadenceConfig   `json:"cadence"`
	PermPolicy       PermErrorPolicy `json:"perm_policy"`
}
